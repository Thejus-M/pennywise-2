//! The activity log: every saved change to payments, in words.
//!
//! Nothing new is stored. `command_log` (what was asked) and `history` (every row
//! change, old and new) are written for each command and never deleted; this reads
//! them. Each entry names the payments it touched (name, amount, date, account) and says
//! what changed, with before and after values. An undo is a new entry, and the entry it
//! undid is marked.

use pennywise_core::money::format_inr;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Map, Value, value::RawValue};
use std::collections::HashMap;

type Hist = (String, String, Option<String>, Option<String>, String);
type Row = Map<String, Value>;
type PayRow = (String, i64, String, String, Option<String>, Option<String>);
type AllocLine = (Option<String>, i64, Option<String>);

/// Commands from the newest back. `command_log_done` holds every column of it, so that no arguments
/// are read.
const CMDS: &str = "SELECT cmd_id, name, client, at, seq_from, seq_to FROM command_log \
     WHERE outcome = 'ok' AND seq_from IS NOT NULL AND seq_to < ?1 \
     AND (?2 IS NULL OR cmd_id = ?2) ORDER BY seq_to DESC LIMIT 200";
/// The rows of one command. Only the tables that [`collect`] tells about: a fetch or a bill writes many
/// others. The plus: SQLite must walk the rows of the command, not every row of these tables. A bill that
/// was saved again as it was is in `history_same_bill`: it is passed over unread.
const ROWS: &str = "SELECT tbl, op, old, new, row_key FROM history h WHERE seq BETWEEN ?1 AND ?2 \
     AND NOT EXISTS (SELECT 1 FROM history s INDEXED BY history_same_bill WHERE s.seq = h.seq \
       AND s.tbl = 'bill' AND s.op = 'update' \
       AND json_remove(s.new, '$.updated_at') = json_remove(s.old, '$.updated_at')) \
     AND +tbl IN ('txn', 'txn_user', 'trip_member', 'txn_vehicle', 'txn_alloc', 'split', \
     'split_share', 'bill', 'transfer_link', 'refund_link') ORDER BY seq";

/// Most payments an entry lists; the rest are counted in `more`.
const SHOWN: usize = 4;
/// The same for one entry that is opened.
const SHOWN_OPEN: usize = 1000;

#[derive(Debug, Serialize, Clone)]
pub struct Change {
    /// The item of a bill it is about.
    pub item: Option<String>,
    /// What kind of change ("Category", "Note", "Split").
    pub label: String,
    /// Before and after, when the change has both.
    pub from: Option<String>,
    pub to: Option<String>,
    /// A whole sentence, when there is no before and after.
    pub text: Option<String>,
}

impl Change {
    pub(crate) fn pair(label: &str, from: String, to: String) -> Self {
        Self {
            item: None,
            label: label.into(),
            from: Some(from),
            to: Some(to),
            text: None,
        }
    }
    pub(crate) fn text(label: &str, text: String) -> Self {
        Self {
            item: None,
            label: label.into(),
            from: None,
            to: None,
            text: Some(text),
        }
    }
}

/// One payment an entry touched.
#[derive(Debug, Serialize)]
pub struct Item {
    pub txn_id: String,
    pub name: String,
    /// "₹725.00", signed as the bank shows it.
    pub amount: String,
    pub date: String,
    /// "SBI ••4999".
    pub account: String,
    pub changes: Vec<Change>,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub cmd_id: String,
    pub seq: i64,
    pub at: String,
    pub client: String,
    pub name: String,
    /// One line for the whole change ("Changed a category").
    pub title: String,
    pub items: Vec<Item>,
    /// Payments touched beyond the ones listed.
    pub more: usize,
    /// Payments it touched in all, also when only one is asked for.
    pub total: usize,
    /// The payment it is about, when one.
    pub txn_id: Option<String>,
    /// A later undo took this back (and was not taken back itself).
    pub undone: bool,
    /// When, if so.
    pub undone_at: Option<String>,
    /// This entry is an undo.
    pub is_undo: bool,
    /// An undo is possible at all: nobody takes back what the bank or a photo
    /// said (`command::is_source`).
    pub can_undo: bool,
    /// Something it touched changed again later, so that comes first.
    pub changed_later: bool,
    /// Made by the person, not by a fetch, an import, the bill reader or a scan.
    pub manual: bool,
    /// Who did it, in a word.
    pub source: &'static str,
}

fn obj(s: Option<String>) -> Row {
    s.and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// The row before and after a change. The insides of a bill can be a megabyte of JSON: when they are
/// the same in both and only the short list asks (`deep` is false), they are not built, only marked.
fn both(old: Option<String>, new: Option<String>, deep: bool) -> (Row, Row) {
    fn raw(s: &str) -> Option<HashMap<&str, &RawValue>> {
        serde_json::from_str(s).ok()
    }
    if !deep
        && let (Some(o), Some(n)) = (&old, &new)
        && o.len() > 4_000
        && let (Some(o), Some(n)) = (raw(o), raw(n))
        && let (Some(a), Some(b)) = (o.get("details"), n.get("details"))
        && a.get() == b.get()
    {
        let row = |r: &HashMap<&str, &RawValue>| -> Row {
            r.iter()
                .map(|(k, v)| {
                    let v = if *k == "details" && v.get() != "null" {
                        Value::Bool(true)
                    } else {
                        serde_json::from_str(v.get()).unwrap_or(Value::Null)
                    };
                    (k.to_string(), v)
                })
                .collect()
        };
        return (row(&o), row(&n));
    }
    (obj(old), obj(new))
}

fn text_of(r: &Row, k: &str) -> Option<String> {
    r.get(k).and_then(Value::as_str).map(str::to_string)
}

fn money(r: &Row, k: &str) -> String {
    format_inr(r.get(k).and_then(Value::as_i64).unwrap_or(0))
}

fn short(s: &str) -> String {
    let t: String = s.chars().take(80).collect();
    if s.chars().count() > 80 {
        format!("{t}…")
    } else {
        t
    }
}

/// A command in words. `None`: it has none yet (a test keeps that from shipping).
fn words(name: &str) -> Option<&'static str> {
    Some(match name {
        "setting.set" => "Changed a setting",
        "setting.remove" => "Reset a setting",
        "account.create" => "Added an account",
        "account.update" => "Edited an account",
        "account.archive" => "Archived an account",
        "txn.create" => "Added a payment",
        "txn.categorise" => "Changed a category",
        "txn.categorise_many" => "Changed categories",
        "guess.accept" => "Approved the AI's categories",
        "txn.note" => "Edited a note",
        "txn.review" | "txn.review_many" => "Marked as reviewed",
        "txn.update" => "Edited a payment",
        "txn.void" => "Removed a payment",
        "txn.restore" => "Brought back a payment",
        "txn.merge_copies" => "Hid copies of payments",
        "txn.hide_duplicate" => "Hid a copy of a payment",
        "txn.not_duplicate" => "Said two payments are both real",
        "alloc.set" => "Split into categories",
        "split.set" | "split.detail" => "Split with people",
        "split.remove" => "Removed a split",
        "split.settle" => "Marked a share as paid back",
        "split.unsettle" => "Marked a share as not paid back",
        "split.category" => "Changed the category of a split",
        "bill.add" => "Added a bill photo",
        "bill.read" => "Read a bill photo",
        "bill.assign" => "Split a bill by item",
        "bill.edit" => "Edited a bill",
        "bill.categories" => "Found the categories of a bill",
        "bill.link" | "bill.confirm" => "Linked a bill",
        "bill.kind" => "Said what a photo is",
        "bill.unlink" => "Unlinked a bill",
        "bill.drop_copies" => "Removed photos that were here twice",
        "bill.remove" => "Removed a bill",
        "bill.keep_one" => "Kept one photo of a bill",
        "bill.join" => "Joined two photos of one bill",
        "bill.separate" => "Made a photo a bill of its own",
        "bill.not_same" => "Said two bills are not one order",
        "bill.plan" => "Kept a split for a bill",
        "bill.drop_totals" => "Cleaned up the items of a bill",
        "bill.repair_items" => "Repaired the items of a bill",
        "bill.relink" => "Linked bills to their payments again",
        "transfer.card_scan" => "Looked again for paid card bills",
        "bill.link_scan" => "Looked again for the payments of bills",
        "bill.guess_scan" => "Checked receipts against payments",
        "delivery.set" => "Answered \u{201c}Received it?\u{201d}",
        "transfer.scan" => "Looked for transfers between your accounts",
        "transfer.link" | "transfer.confirm" => "Matched a transfer",
        "transfer.reject" => "Said a payment is not a transfer",
        "transfer.unlink" => "Took a transfer apart",
        "refund.link" | "refund.confirm" => "Matched a refund",
        "refund.unlink" => "Took a refund apart",
        "refund.reject" => "Said it is not a refund",
        "refund.expect" => "Waiting for a refund",
        "payee.rename" => "Changed a name",
        "payee.teach" => "Set the category of a payee",
        "payee.merge" => "Joined two names",
        "category.create" => "Added a category",
        "category.archive" => "Archived a category",
        "category.remove" => "Deleted a category",
        "category.update" => "Edited a category",
        "rule.add" => "Added a rule",
        "rule.update" => "Edited a rule",
        "rule.remove" => "Removed a rule",
        "vehicle.add" => "Added a vehicle",
        "vehicle.update" => "Edited a vehicle",
        "vehicle.remove" => "Removed a vehicle",
        "vehicle.tag" => "Set the vehicle",
        "vehicle.picture" => "Changed the picture of a vehicle",
        "trip.add" => "Added a trip",
        "trip.member" => "Changed the payments of a trip",
        "bank.add" => "Added a bank",
        "bank.remove" => "Removed a bank",
        "card.statement_set" => "Saved a card bill",
        "card.mark_paid" => "Marked a card bill as paid",
        "card.set_days" => "Set the bill days of a card",
        "card.set_limit" => "Set the limit of a card",
        "card.accept_bank" => "Took the bank's figure",
        "envelope.seed" => "Set up budgets",
        "import.commit" => "Checked the bank",
        "undo" => "Took back a change",
        "import.resolve" => "Matched a waiting bank line",
        "import.resolve_new" => "Kept a waiting bank line",
        "transfer.set_kind" => "Changed the kind of a transfer",
        "account.reconcile" => "Checked a balance",
        "account.unlock" => "Unlocked an account",
        "card.statement_remove" => "Removed a card bill",
        "goal.add" => "Added a goal",
        "goal.update" => "Edited a goal",
        "goal.remove" => "Removed a goal",
        "holding.add" => "Added a holding",
        "holding.update" => "Edited a holding",
        "holding.remove" => "Removed a holding",
        "recurring.add" => "Added a recurring payment",
        "recurring.update" => "Edited a recurring payment",
        "recurring.end" => "Ended a recurring payment",
        "recurring.remove" => "Removed a recurring payment",
        "recurring.dismiss" => "Said a payment is not recurring",
        "person.add" => "Added a person",
        "person.rename" => "Renamed a person",
        "person.merge" => "Joined two names of a person",
        "person.name_add" => "Gave a person another name",
        "person.name_remove" => "Took a name from a person",
        "split.settle_many" => "Marked shares as paid back",
        "bill.reading" => "Reading a bill photo again",
        "bill.failed" => "Could not read a bill photo",
        "bill.item_photos" => "Cut out the photos of items",
        "bill.file" => "Put a bill away",
        "payee.scan" => "Looked for names",
        "payee.set_category" => "Set the category of a name",
        "refund.scan" => "Looked for refunds",
        "refund.fuel" => "Put petrol returns in their payments",
        "refund.restore" => "Brought back a refund match",
        "envelope.set" => "Changed a budget",
        "envelope.remove" => "Removed a budget",
        "envelope.assign" => "Put money in a budget",
        "envelope.move" => "Moved money between budgets",
        "trip.update" => "Edited a trip",
        "trip.remove" => "Removed a trip",
        "trip.never" => "Changed what never counts in trips",
        "rule.enable" => "Turned a rule on or off",
        "rule.move" => "Changed the order of rules",
        _ => return None,
    })
}

fn title_of(name: &str) -> String {
    words(name).unwrap_or("Changed something").into()
}

/// Who did it, in a word.
fn source_of(name: &str, client: &str) -> &'static str {
    match (name, client) {
        ("bill.read" | "bill.categories", _) => "Bill reader",
        ("transfer.scan" | "bill.guess_scan", _) => "Automatic",
        (_, "fetcher") => "Fetch",
        (_, "legacy") => "Pennywise 1",
        (_, "web" | "cli") => "You",
        _ => "Automatic",
    }
}

/// A value to compare: a missing field, `null` and empty text are one thing.
fn value<'v>(r: &'v Row, k: &str) -> Option<&'v Value> {
    r.get(k).filter(|v| !v.is_null() && v.as_str() != Some(""))
}

/// "2026-11-09" as "09-Nov-26", the way the other pages write a day.
fn day_text(iso: &str) -> String {
    const M: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut p = iso.split('-');
    match (
        p.next(),
        p.next().and_then(|m| m.parse::<usize>().ok()),
        p.next(),
    ) {
        (Some(y), Some(m), Some(d)) if (1..=12).contains(&m) => {
            format!("{d}-{}-{}", M[m - 1], y.get(2..).unwrap_or(y))
        }
        _ => iso.into(),
    }
}

fn flow_text(f: Option<String>) -> String {
    match f.as_deref() {
        None => "automatic",
        Some("spend" | "expense") => "spending",
        Some("transfer") => "own transfer",
        Some("lent") => "money lent",
        Some(other) => return other.replace('_', " "),
    }
    .into()
}

/// What each undo took back, leaving out an undo that was taken back itself:
/// target -> when.
fn taken_back(conn: &Connection) -> crate::Result<HashMap<String, String>> {
    let mut out = HashMap::new();
    let mut st = conn.prepare(
        "SELECT cmd_id, json_extract(args, '$.target'), at FROM command_log \
         WHERE name = 'undo' AND outcome = 'ok' ORDER BY seq_to DESC, rowid DESC",
    )?;
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (id, target, at) = row?;
        // Newest first: whatever took this undo back was seen already.
        if let Some(t) = target.filter(|_| !out.contains_key(&id)) {
            out.insert(t, at);
        }
    }
    Ok(out)
}

/// The title of an undo: what it took back, or brought back.
fn undo_title(conn: &Connection, cmd_id: &str) -> crate::Result<String> {
    let mut st = conn.prepare_cached(
        "SELECT t.cmd_id, t.name FROM command_log u JOIN command_log t \
         ON t.cmd_id = json_extract(u.args, '$.target') WHERE u.cmd_id = ?1",
    )?;
    let mut id = cmd_id.to_string();
    let mut back = false;
    loop {
        let row: Option<(String, String)> = st
            .query_row([&id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        back = !back;
        match row {
            Some((next, name)) if name == "undo" => id = next,
            Some((_, name)) => {
                let what = title_of(&name);
                return Ok(format!(
                    "{}: {}",
                    if back { "Took back" } else { "Put again" },
                    what
                ));
            }
            None => return Ok(title_of("undo")),
        }
    }
}

/// Did anything this command wrote change again after it? Then an undo is refused.
/// Rows can be large (a bill with pictures), so they are read only when a later change names them.
fn changed_later(conn: &Connection, cmd_id: &str) -> crate::Result<bool> {
    let last: Vec<(i64, i64)> = conn
        .prepare_cached(
            "SELECT m.seq, (SELECT max(x.seq) FROM history x WHERE x.tbl = m.tbl AND x.row_key = m.row_key) \
             FROM (SELECT tbl, row_key, max(seq) AS seq FROM history WHERE cmd_id = ?1 GROUP BY tbl, row_key) m",
        )?
        .query_map([cmd_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut st = conn.prepare_cached("SELECT new FROM history WHERE seq = ?1")?;
    let mut new = |seq: i64| st.query_row([seq], |r| r.get::<_, Option<String>>(0));
    for (mine, now) in last {
        if mine != now {
            let (o, n) = both(new(mine)?, new(now)?, false);
            if o != n {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Names and payment facts, looked up once per call.
struct Lookup<'a> {
    conn: &'a Connection,
    cats: HashMap<String, String>,
    people: HashMap<String, String>,
    accounts: HashMap<String, String>,
    pays: HashMap<String, (String, String, String, String)>,
}

impl<'a> Lookup<'a> {
    fn new(conn: &'a Connection) -> Self {
        Self {
            conn,
            cats: HashMap::new(),
            people: HashMap::new(),
            accounts: HashMap::new(),
            pays: HashMap::new(),
        }
    }
    fn cat(&mut self, id: Option<&str>) -> String {
        let Some(id) = id else {
            return "No category".into();
        };
        if let Some(n) = self.cats.get(id) {
            return n.clone();
        }
        let n: String = self
            .conn
            .query_row(
                "SELECT CASE WHEN p.name IS NULL THEN c.name ELSE p.name || ' › ' || c.name END \
                 FROM category c LEFT JOIN category p ON p.id = c.parent_id WHERE c.id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| "a category".into());
        self.cats.insert(id.into(), n.clone());
        n
    }
    fn person(&mut self, id: &str) -> String {
        if let Some(n) = self.people.get(id) {
            return n.clone();
        }
        let n: String = self
            .conn
            .query_row("SELECT name FROM person WHERE id = ?1", [id], |r| r.get(0))
            .unwrap_or_else(|_| "Someone".into());
        self.people.insert(id.into(), n.clone());
        n
    }
    fn account(&mut self, id: &str) -> String {
        if let Some(n) = self.accounts.get(id) {
            return n.clone();
        }
        let n: String = self
            .conn
            .query_row(
                "SELECT coalesce(institution, name), last4 FROM account WHERE id = ?1",
                [id],
                |r| {
                    let (n, l): (String, Option<String>) = (r.get(0)?, r.get(1)?);
                    Ok(match l {
                        Some(l) => format!("{n} ••{l}"),
                        None => n,
                    })
                },
            )
            .unwrap_or_default();
        self.accounts.insert(id.into(), n.clone());
        n
    }
    /// (name, amount, date, account) of a payment, as the list shows it.
    fn pay(&mut self, id: &str) -> (String, String, String, String) {
        if let Some(p) = self.pays.get(id) {
            return p.clone();
        }
        let got: Option<PayRow> = self
            .conn
            .query_row(
                "SELECT t.text, t.amount_minor, t.booked_on, t.account_id, \
                 (SELECT p.name FROM txn_user u JOIN payee p ON p.id = u.payee_id \
                  WHERE u.txn_id = t.id AND u.deleted_at IS NULL), a.institution \
                 FROM txn t LEFT JOIN account a ON a.id = t.account_id WHERE t.id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .optional()
            .ok()
            .flatten();
        let p = match got {
            Some((text, amt, on, acc, payee, inst)) => {
                let bank = pennywise_core::display::bank_code(inst.as_deref().unwrap_or(""));
                let (name, _) = crate::views::shown_name(bank, &text, payee.as_deref());
                let name = name
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| short(&text));
                (name, format_inr(amt), on, self.account(&acc))
            }
            None => (
                "A payment".into(),
                String::new(),
                String::new(),
                String::new(),
            ),
        };
        self.pays.insert(id.into(), p.clone());
        p
    }
}

/// Payments of one command, in the order they first appear.
#[derive(Default)]
struct Touched {
    order: Vec<String>,
    changes: HashMap<String, Vec<Change>>,
}

impl Touched {
    fn add(&mut self, txn: &str, c: Option<Change>) {
        if !self.changes.contains_key(txn) {
            self.order.push(txn.to_string());
            self.changes.insert(txn.to_string(), Vec::new());
        }
        if let Some(c) = c {
            let v = self.changes.get_mut(txn).expect("just added");
            if !v.iter().any(|x| {
                x.item.is_none()
                    && c.item.is_none()
                    && x.label == c.label
                    && x.text == c.text
                    && x.to == c.to
            }) {
                v.push(c);
            }
        }
    }
}

fn txn_of_split(conn: &Connection, split_id: &str) -> Option<String> {
    conn.query_row("SELECT txn_id FROM split WHERE id = ?1", [split_id], |r| {
        r.get(0)
    })
    .ok()
}

/// Newest first. `find`: only entries with a payment whose name holds this text. `before`: only entries older than this sequence number. `txn`: only
/// entries about this payment. `kind`: `"manual"`, `"auto"` or anything else for all.
pub fn list(
    conn: &Connection,
    before: Option<i64>,
    limit: usize,
    txn: Option<&str>,
    kind: &str,
    find: Option<&str>,
) -> crate::Result<Vec<Entry>> {
    collect(conn, before, limit, txn, kind, find, None)
}

/// One entry with all its payments and every element that changed.
pub fn one(conn: &Connection, cmd_id: &str) -> crate::Result<Option<Entry>> {
    Ok(collect(conn, None, 1, None, "all", None, Some(cmd_id))?.pop())
}

/// Where in the history this payment is named: itself, its splits and its bills. Commands
/// without such a row need no look, so one payment's history does not read every row. Bills can be a
/// megabyte each, so indexes name theirs; the rows of the other tables are short.
const PLACES: &str = "WITH k (id) AS (SELECT ?1 UNION SELECT id FROM split WHERE txn_id = ?1) \
     SELECT seq FROM history h WHERE h.tbl IN ('txn', 'txn_user', 'trip_member', 'txn_vehicle', \
       'txn_alloc', 'split', 'split_share', 'transfer_link', 'refund_link') \
       AND EXISTS (SELECT 1 FROM k WHERE instr(h.row_key, k.id) \
         OR instr(coalesce(h.new, ''), k.id) OR instr(coalesce(h.old, ''), k.id)) \
     UNION SELECT seq FROM history INDEXED BY history_bill_new \
       WHERE tbl = 'bill' AND json_extract(new, '$.txn_id') = ?1 \
     UNION SELECT seq FROM history INDEXED BY history_bill_old \
       WHERE tbl = 'bill' AND json_extract(old, '$.txn_id') = ?1 \
     UNION SELECT h.seq FROM bill b JOIN history h ON h.tbl = 'bill' AND h.row_key = json_array(b.id) \
       WHERE b.txn_id = ?1 \
     ORDER BY 1";

fn places(conn: &Connection, txn: &str) -> crate::Result<Vec<i64>> {
    Ok(conn
        .prepare_cached(PLACES)?
        .query_map([txn], |r| r.get(0))?
        .collect::<Result<_, _>>()?)
}

fn collect(
    conn: &Connection,
    before: Option<i64>,
    limit: usize,
    txn: Option<&str>,
    kind: &str,
    find: Option<&str>,
    cmd: Option<&str>,
) -> crate::Result<Vec<Entry>> {
    // Each element is only for one payment or one opened entry: the list says it short.
    let deep = txn.is_some() || cmd.is_some();
    let places = txn.map(|t| places(conn, t)).transpose()?;
    let find = find
        .map(|f| f.trim().to_lowercase())
        .filter(|f| !f.is_empty());
    let limit = limit.clamp(1, 200);
    let undone = taken_back(conn)?;
    let mut lk = Lookup::new(conn);
    let mut out: Vec<Entry> = Vec::new();
    let mut cursor = before.unwrap_or(i64::MAX);
    let mut cmds = conn.prepare_cached(CMDS)?;
    let mut rows = conn.prepare_cached(ROWS)?;
    loop {
        let batch: Vec<(String, String, String, String, i64, i64)> = cmds
            .query_map(params![cursor, cmd], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })?
            .collect::<Result<_, _>>()?;
        if batch.is_empty() {
            break;
        }
        for (cmd_id, name, client, at, from, to) in &batch {
            cursor = *to;
            let source = source_of(name, client);
            let manual = source == "You";
            if (kind == "manual" && !manual) || (kind == "auto" && manual) {
                continue;
            }
            if let Some(p) = &places {
                let i = p.partition_point(|s| s < from);
                if p.get(i).is_none_or(|s| s > to) {
                    continue;
                }
            }
            let hist: Vec<Hist> = rows
                .query_map(params![from, to], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })?
                .collect::<Result<_, _>>()?;
            let mut t = Touched::default();
            let mut fetched = 0usize;
            let mut came = false;
            let mut fetch_account = String::new();
            // alloc rows: last state of each line, by payment
            let mut lines: HashMap<String, HashMap<String, AllocLine>> = HashMap::new();
            let mut line_order: Vec<String> = Vec::new();
            for (tbl, op, old, new, _) in hist {
                let (o, n) = both(old, new, deep);
                let changed = |k: &str| value(&o, k) != value(&n, k);
                let gone = n.get("deleted_at").is_some_and(|v| !v.is_null())
                    && o.get("deleted_at").is_none_or(Value::is_null);
                match tbl.as_str() {
                    "txn" if op == "insert" => {
                        if let Some(id) = text_of(&n, "id") {
                            fetched += 1;
                            came |= txn == Some(id.as_str());
                            if fetch_account.is_empty() {
                                fetch_account = text_of(&n, "account_id")
                                    .map(|a| lk.account(&a))
                                    .unwrap_or_default();
                            }
                            t.add(&id, None);
                        }
                    }
                    "txn_user" => {
                        let Some(id) = text_of(&n, "txn_id").or_else(|| text_of(&o, "txn_id"))
                        else {
                            continue;
                        };
                        // A removed row says nothing any more: its edits are gone.
                        let live = |r: &Row| {
                            if value(r, "deleted_at").is_some() {
                                Row::new()
                            } else {
                                r.clone()
                            }
                        };
                        let (o, n) = (live(&o), live(&n));
                        let changed = |k: &str| value(&o, k) != value(&n, k);
                        if changed("category_id") {
                            let (a, b) = (
                                lk.cat(o.get("category_id").and_then(Value::as_str)),
                                lk.cat(n.get("category_id").and_then(Value::as_str)),
                            );
                            t.add(&id, Some(Change::pair("Category", a, b)));
                        }
                        if changed("payee_id") {
                            let pid = n.get("payee_id").and_then(Value::as_str);
                            let nm: Option<String> = pid.and_then(|p| {
                                conn.query_row("SELECT name FROM payee WHERE id = ?1", [p], |r| {
                                    r.get(0)
                                })
                                .ok()
                            });
                            t.add(
                                &id,
                                Some(Change::text(
                                    "Name",
                                    nm.map(|s| format!("Shown as {s}"))
                                        .unwrap_or_else(|| "Name reset".into()),
                                )),
                            );
                        }
                        if changed("note") {
                            let said = |r: &Row| {
                                value(r, "note").and_then(Value::as_str).map(|s| {
                                    format!("“{}”", if deep { s.into() } else { short(s) })
                                })
                            };
                            let c = match (said(&o), said(&n)) {
                                (Some(a), Some(b)) => Change::pair("Note", a, b),
                                (_, Some(b)) => Change::text("Note", b),
                                (Some(a), None) => Change::text("Note", format!("Removed {a}")),
                                (None, None) => continue,
                            };
                            t.add(&id, Some(c));
                        }
                        if changed("flow") {
                            t.add(
                                &id,
                                Some(Change::pair(
                                    "Counts as",
                                    flow_text(text_of(&o, "flow")),
                                    flow_text(text_of(&n, "flow")),
                                )),
                            );
                        }
                        if changed("reviewed_at")
                            && n.get("reviewed_at").is_some_and(|v| !v.is_null())
                        {
                            t.add(
                                &id,
                                Some(Change::text("Review", "Marked as reviewed".into())),
                            );
                        }
                        t.add(&id, None);
                    }
                    "txn" => {
                        let Some(id) = text_of(&n, "id") else {
                            continue;
                        };
                        let shown = |r: &Row| {
                            value(r, "deleted_at").is_none()
                                && text_of(r, "status").as_deref() != Some("void")
                        };
                        let c = match (shown(&o), shown(&n)) {
                            (true, false) => Change::text("Payment", "Hidden".into()),
                            (false, true) => Change::text("Payment", "Shown again".into()),
                            _ => continue,
                        };
                        t.add(&id, Some(c));
                    }
                    "trip_member" => {
                        let Some(id) = text_of(&n, "txn_id").or_else(|| text_of(&o, "txn_id"))
                        else {
                            continue;
                        };
                        let trip = text_of(&n, "trip_id").or_else(|| text_of(&o, "trip_id"));
                        let trip: String = trip
                            .and_then(|t| {
                                conn.query_row("SELECT name FROM trip WHERE id = ?1", [t], |r| {
                                    r.get(0)
                                })
                                .ok()
                            })
                            .unwrap_or_else(|| "a trip".into());
                        let out = gone
                            || op == "delete"
                            || text_of(&n, "mode").as_deref() == Some("remove");
                        let c = if out {
                            format!("Taken out of {trip}")
                        } else {
                            format!("Added to {trip}")
                        };
                        t.add(&id, Some(Change::text("Trip", c)));
                    }
                    "txn_vehicle" => {
                        let Some(id) = text_of(&n, "txn_id").or_else(|| text_of(&o, "txn_id"))
                        else {
                            continue;
                        };
                        let name = |r: &Row| {
                            text_of(r, "vehicle_id")
                                .filter(|_| value(r, "deleted_at").is_none())
                                .and_then(|v| {
                                    conn.query_row(
                                        "SELECT name FROM vehicle WHERE id = ?1",
                                        [v],
                                        |r| r.get::<_, String>(0),
                                    )
                                    .ok()
                                })
                        };
                        let to = if gone { None } else { name(&n) };
                        t.add(
                            &id,
                            Some(Change::text(
                                "Vehicle",
                                to.unwrap_or_else(|| "No vehicle".into()),
                            )),
                        );
                    }
                    "txn_alloc" => {
                        let Some(id) = text_of(&n, "txn_id").or_else(|| text_of(&o, "txn_id"))
                        else {
                            continue;
                        };
                        let aid = text_of(&n, "id")
                            .or_else(|| text_of(&o, "id"))
                            .unwrap_or_default();
                        if !line_order.contains(&id) {
                            line_order.push(id.clone());
                        }
                        let live = n.get("deleted_at").is_none_or(Value::is_null) && op != "delete";
                        let e = lines.entry(id).or_default();
                        if live {
                            e.insert(
                                aid,
                                (
                                    text_of(&n, "category_id"),
                                    n.get("amount_minor").and_then(Value::as_i64).unwrap_or(0),
                                    text_of(&n, "flow"),
                                ),
                            );
                        } else {
                            e.remove(&aid);
                        }
                    }
                    "split" => {
                        let Some(id) = text_of(&n, "txn_id").or_else(|| text_of(&o, "txn_id"))
                        else {
                            continue;
                        };
                        t.add(
                            &id,
                            if gone {
                                Some(Change::text("Split", "Removed".into()))
                            } else {
                                None
                            },
                        );
                    }
                    "split_share" => {
                        let Some(sid) = text_of(&n, "split_id").or_else(|| text_of(&o, "split_id"))
                        else {
                            continue;
                        };
                        let Some(id) = txn_of_split(conn, &sid) else {
                            continue;
                        };
                        let who = lk.person(
                            &text_of(&n, "person_id")
                                .or_else(|| text_of(&o, "person_id"))
                                .unwrap_or_default(),
                        );
                        let (a, b) = (money(&o, "amount_minor"), money(&n, "amount_minor"));
                        let c = if op == "insert" {
                            Change::text("Split", format!("Added {who} {b}"))
                        } else if gone || op == "delete" {
                            Change::text("Split", format!("Removed {who}"))
                        } else if changed("settled_at")
                            && n.get("settled_at").is_some_and(|v| !v.is_null())
                        {
                            Change::text("Paid back", format!("{who} paid back {b}"))
                        } else if changed("settled_at") {
                            Change::text("Paid back", format!("{who} marked as not paid back"))
                        } else if changed("amount_minor") {
                            Change::pair(&format!("{who}'s share"), a, b)
                        } else {
                            continue;
                        };
                        t.add(&id, Some(c));
                    }
                    "bill" => {
                        let id = text_of(&n, "txn_id").or_else(|| text_of(&o, "txn_id"));
                        // Set before the bill had its payment: it belongs to that history too.
                        let id = id.or_else(|| {
                            txn?;
                            conn.query_row(
                                "SELECT txn_id FROM bill WHERE id = ?1",
                                [text_of(&n, "id").or_else(|| text_of(&o, "id"))?],
                                |r| r.get(0),
                            )
                            .ok()
                            .flatten()
                        });
                        let Some(id) = id else { continue };
                        let what = {
                            let m = text_of(&n, "merchant")
                                .or_else(|| text_of(&o, "merchant"))
                                .unwrap_or_else(|| "Bill".into());
                            let tot = n
                                .get("total_minor")
                                .and_then(Value::as_i64)
                                .or_else(|| o.get("total_minor").and_then(Value::as_i64));
                            let on = text_of(&n, "bill_on").or_else(|| text_of(&o, "bill_on"));
                            let mut s = m;
                            if let Some(t) = tot {
                                s.push_str(&format!(" {}", format_inr(t)));
                            }
                            if let Some(d) = on {
                                s.push_str(&format!(", {}", day_text(&d)));
                            }
                            s
                        };
                        let mut each = Vec::new();
                        if deep && !gone {
                            each = crate::bill_diff::changes(&o, &n, day_text, &mut |c| {
                                lk.cat(Some(c))
                            });
                        }
                        if gone {
                            t.add(&id, Some(Change::text("Bill", format!("Removed: {what}"))));
                        } else if (changed("link_state") || changed("txn_id"))
                            && (op != "insert" || text_of(&n, "txn_id").is_some())
                        {
                            let c = match text_of(&n, "link_state").as_deref() {
                                Some("linked") => Change::text("Bill", format!("Linked: {what}")),
                                Some("suggested") => {
                                    let sure = match n.get("certainty").and_then(Value::as_i64) {
                                        Some(3) => "very sure",
                                        Some(2) => "fairly sure",
                                        _ => "not sure",
                                    };
                                    Change::text("Bill", format!("Suggested: {what} ({sure})"))
                                }
                                _ => Change::text("Bill", format!("Unlinked: {what}")),
                            };
                            t.add(&id, Some(c));
                        } else if changed("details") && each.is_empty() {
                            t.add(
                                &id,
                                Some(Change::text(
                                    "Bill",
                                    format!("Items or split edited: {what}"),
                                )),
                            );
                        } else {
                            t.add(&id, None);
                        }
                        for c in each {
                            t.add(&id, Some(c));
                        }
                    }
                    "transfer_link" | "refund_link" => {
                        let (a, b) = if tbl == "transfer_link" {
                            ("out_txn_id", "in_txn_id")
                        } else {
                            ("purchase_txn_id", "refund_txn_id")
                        };
                        let (x, y) = (
                            text_of(&n, a).or_else(|| text_of(&o, a)),
                            text_of(&n, b).or_else(|| text_of(&o, b)),
                        );
                        let state = text_of(&n, "state").unwrap_or_default();
                        let label = if tbl == "transfer_link" {
                            "Transfer"
                        } else {
                            "Refund"
                        };
                        let verb = match state.as_str() {
                            _ if gone => "No longer matched with",
                            "linked" => "Matched with",
                            "suggested" => "Might match",
                            _ => "Not a match with",
                        };
                        for (me, other) in [(&x, &y), (&y, &x)] {
                            if let (Some(me), Some(other)) = (me, other) {
                                let (nm, amt, _, acc) = lk.pay(other);
                                t.add(
                                    me,
                                    Some(Change::text(label, format!("{verb} {nm} {amt} ({acc})"))),
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
            for id in line_order {
                let Some(ls) = lines.remove(&id) else {
                    continue;
                };
                let mut parts: Vec<String> = Vec::new();
                let mut v: Vec<_> = ls.into_values().collect();
                // Equal amounts by their category: a map gives them in another order each time.
                v.sort_by(|a, b| (b.1.abs(), &a.0, &a.2).cmp(&(a.1.abs(), &b.0, &b.2)));
                for (cat, amt, flow) in v {
                    let nm = if flow.as_deref() == Some("lent") {
                        "Lent".to_string()
                    } else {
                        lk.cat(cat.as_deref())
                    };
                    parts.push(format!("{nm} {}", format_inr(amt.abs())));
                }
                t.add(
                    &id,
                    Some(Change::text(
                        "Lines",
                        if parts.is_empty() {
                            "Split removed".into()
                        } else {
                            parts.join(" · ")
                        },
                    )),
                );
            }
            if t.order.is_empty() {
                continue;
            }
            if let Some(x) = txn
                && !t.order.iter().any(|i| i == x)
            {
                continue;
            }
            if let Some(f) = &find
                && !t
                    .order
                    .iter()
                    .any(|i| lk.pay(i).0.to_lowercase().contains(f))
            {
                continue;
            }
            let total = t.order.len();
            let is_undo = name == "undo";
            let mut title = if is_undo {
                undo_title(conn, cmd_id)?
            } else {
                title_of(name)
            };
            if txn.is_some() {
                if came && name != "txn.create" && !is_undo {
                    title = "Came from the bank".into();
                }
            } else if fetched > 0 && !is_undo {
                title = format!(
                    "{fetched} new payment{} from {}",
                    if fetched == 1 { "" } else { "s" },
                    if fetch_account.is_empty() {
                        "the bank"
                    } else {
                        &fetch_account
                    }
                );
            }
            let items: Vec<Item> = t
                .order
                .iter()
                .filter(|i| txn.is_none_or(|x| x == i.as_str()))
                .take(if deep { SHOWN_OPEN } else { SHOWN })
                .map(|id| {
                    let (nm, amt, on, acc) = lk.pay(id);
                    Item {
                        txn_id: id.clone(),
                        name: nm,
                        amount: amt,
                        date: on,
                        account: acc,
                        changes: t.changes.get(id).cloned().unwrap_or_default(),
                    }
                })
                .collect();
            let can_undo = !undone.contains_key(cmd_id)
                && !crate::command::is_source(name)
                && !matches!(name.as_str(), "bill.add" | "bill.reading" | "bill.read");
            out.push(Entry {
                cmd_id: cmd_id.clone(),
                seq: *to,
                at: at.clone(),
                client: client.clone(),
                name: name.clone(),
                title,
                more: if txn.is_some() {
                    0
                } else {
                    total - items.len()
                },
                total,
                items,
                txn_id: (total == 1).then(|| t.order[0].clone()),
                undone: undone.contains_key(cmd_id),
                undone_at: undone.get(cmd_id).cloned(),
                is_undo,
                can_undo,
                changed_later: can_undo && changed_later(conn, cmd_id)?,
                manual,
                source,
            });
            if out.len() >= limit {
                return Ok(out);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every command a client can send has words, so no raw name can reach the page.
    #[test]
    fn every_command_has_words() {
        let missing: Vec<&str> = include_str!("cmd.rs")
            .split("#[serde(rename = \"")
            .skip(1)
            .filter_map(|s| s.split('"').next())
            .filter(|n| words(n).is_none())
            .collect();
        assert_eq!(missing, Vec::<&str>::new());
    }

    /// With years of history each entry must cost the same: no scan of a table and no sorting.
    #[test]
    fn an_entry_reads_only_its_own_rows() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = crate::db::Db::open_plain(&dir.path().join("m.db")).unwrap();
        crate::migrate::migrate(&mut db, crate::migrate::Kind::Main).unwrap();
        let plan = |sql: &str| -> String {
            let mut st = db.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let none = vec![rusqlite::types::Null; st.parameter_count()];
            st.query_map(rusqlite::params_from_iter(none), |r| r.get::<_, String>(3))
                .unwrap()
                .map(|r| r.unwrap() + "\n")
                .collect()
        };
        let (cmds, rows) = (plan(CMDS), plan(ROWS));
        assert!(
            cmds.contains("COVERING INDEX command_log_done (seq_to<?)"),
            "{cmds}"
        );
        assert!(
            rows.contains("INTEGER PRIMARY KEY (rowid>? AND rowid<?)"),
            "{rows}"
        );
        assert!(rows.contains("INDEX history_same_bill (seq=?"), "{rows}");
        assert!(
            !format!("{cmds}{rows}").contains("TEMP B-TREE"),
            "{cmds}{rows}"
        );
    }

    #[test]
    fn who_did_it() {
        assert_eq!(source_of("txn.note", "web"), "You");
        assert_eq!(source_of("import.commit", "fetcher"), "Fetch");
        assert_eq!(source_of("bill.read", "web"), "Bill reader");
        assert_eq!(source_of("transfer.scan", "web"), "Automatic");
    }

    #[test]
    fn days_read_like_the_other_pages() {
        assert_eq!(day_text("2026-11-09"), "09-Nov-26");
        assert_eq!(day_text("soon"), "soon");
    }
}
