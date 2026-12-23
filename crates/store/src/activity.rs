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
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};

type Hist = (String, String, Option<String>, Option<String>, String);
type Row = Map<String, Value>;
type PayRow = (String, i64, String, String, Option<String>, Option<String>);
type AllocLine = (Option<String>, i64, Option<String>);

/// Most payments an entry lists; the rest are counted in `more`.
const SHOWN: usize = 4;

#[derive(Debug, Serialize, Clone)]
pub struct Change {
    /// What kind of change ("Category", "Note", "Split").
    pub label: String,
    /// Before and after, when the change has both.
    pub from: Option<String>,
    pub to: Option<String>,
    /// A whole sentence, when there is no before and after.
    pub text: Option<String>,
}

impl Change {
    fn pair(label: &str, from: String, to: String) -> Self {
        Self {
            label: label.into(),
            from: Some(from),
            to: Some(to),
            text: None,
        }
    }
    fn text(label: &str, text: String) -> Self {
        Self {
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
    /// The payment it is about, when one.
    pub txn_id: Option<String>,
    /// A later undo took this back.
    pub undone: bool,
    /// This entry is an undo.
    pub is_undo: bool,
    /// Made by the person (web app or CLI), not by a fetch, an import or a scan.
    pub manual: bool,
}

fn obj(s: Option<String>) -> Row {
    s.and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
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

fn title_of(name: &str) -> String {
    match name {
        "txn.categorise" => "Changed a category".into(),
        "txn.categorise_many" => "Changed categories".into(),
        "guess.accept" => "Approved the AI's categories".into(),
        "txn.note" => "Edited a note".into(),
        "txn.review" | "txn.review_many" => "Marked as reviewed".into(),
        "txn.update" => "Edited a payment".into(),
        "txn.void" => "Removed a payment".into(),
        "txn.restore" => "Brought back a payment".into(),
        "split.set" | "split.detail" => "Split with people".into(),
        "split.remove" => "Removed a split".into(),
        "split.settle" => "Marked a share as paid back".into(),
        "split.unsettle" => "Marked a share as not paid back".into(),
        "split.category" => "Changed the category of a split".into(),
        "bill.assign" => "Split a bill by item".into(),
        "bill.edit" => "Edited a bill".into(),
        "bill.categories" => "Found the categories of a bill".into(),
        "bill.link" | "bill.confirm" => "Linked a bill".into(),
        "bill.kind" => "Said what a photo is".into(),
        "bill.unlink" => "Unlinked a bill".into(),
        "bill.remove" => "Removed a bill".into(),
        "bill.join" => "Joined two photos of one bill".into(),
        "bill.separate" => "Made a photo a bill of its own".into(),
        "bill.not_same" => "Said two bills are not one order".into(),
        "delivery.set" => "Answered \u{201c}Received it?\u{201d}".into(),
        "bill.guess_scan" => "Checked receipts against payments".into(),
        "transfer.scan" => "Looked for transfers between your accounts".into(),
        "transfer.link" | "transfer.confirm" => "Matched a transfer".into(),
        "transfer.reject" => "Said a payment is not a transfer".into(),
        "import.commit" => "Checked the bank".into(),
        "undo" => "Undid an earlier change".into(),
        other => {
            let t = other.replace(['.', '_'], " ");
            let mut c = t.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        }
    }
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
            if !v
                .iter()
                .any(|x| x.label == c.label && x.text == c.text && x.to == c.to)
            {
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

/// Newest first. `before`: only entries older than this sequence number. `txn`: only
/// entries about this payment. `kind`: `"manual"`, `"auto"` or anything else for all.
pub fn list(
    conn: &Connection,
    before: Option<i64>,
    limit: usize,
    txn: Option<&str>,
    kind: &str,
) -> crate::Result<Vec<Entry>> {
    let limit = limit.clamp(1, 200);
    let undone: BTreeSet<String> = conn
        .prepare("SELECT json_extract(args, '$.target') FROM command_log WHERE name = 'undo' AND outcome = 'ok'")?
        .query_map([], |r| r.get::<_, Option<String>>(0))?
        .filter_map(|r| r.ok().flatten())
        .collect();
    let mut lk = Lookup::new(conn);
    let mut out: Vec<Entry> = Vec::new();
    let mut cursor = before.unwrap_or(i64::MAX);
    let mut cmds = conn.prepare_cached(
        "SELECT cmd_id, name, client, at, seq_from, seq_to FROM command_log \
         WHERE outcome = 'ok' AND seq_from IS NOT NULL AND seq_to < ?1 ORDER BY seq_to DESC LIMIT 200",
    )?;
    let mut rows = conn.prepare_cached(
        "SELECT tbl, op, old, new, row_key FROM history WHERE seq BETWEEN ?1 AND ?2 ORDER BY seq",
    )?;
    loop {
        let batch: Vec<(String, String, String, String, i64, i64)> = cmds
            .query_map([cursor], |r| {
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
            let manual = matches!(client.as_str(), "web" | "cli");
            if (kind == "manual" && !manual) || (kind == "auto" && manual) {
                continue;
            }
            let hist: Vec<Hist> = rows
                .query_map(params![from, to], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })?
                .collect::<Result<_, _>>()?;
            let mut t = Touched::default();
            let mut fetched = 0usize;
            let mut fetch_account = String::new();
            // alloc rows: last state of each line, by payment
            let mut lines: HashMap<String, HashMap<String, AllocLine>> = HashMap::new();
            let mut line_order: Vec<String> = Vec::new();
            for (tbl, op, old, new, _) in hist {
                let (o, n) = (obj(old), obj(new));
                let changed = |k: &str| o.get(k) != n.get(k);
                let gone = n.get("deleted_at").is_some_and(|v| !v.is_null())
                    && o.get("deleted_at").is_none_or(Value::is_null);
                match tbl.as_str() {
                    "txn" if op == "insert" => {
                        if let Some(id) = text_of(&n, "id") {
                            fetched += 1;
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
                            let c = match text_of(&n, "note").filter(|s| !s.is_empty()) {
                                Some(s) => Change::text("Note", format!("“{}”", short(&s))),
                                None => Change::text("Note", "Removed".into()),
                            };
                            t.add(&id, Some(c));
                        }
                        if changed("flow") {
                            t.add(
                                &id,
                                Some(Change::pair(
                                    "Kind",
                                    text_of(&o, "flow").unwrap_or_else(|| "automatic".into()),
                                    text_of(&n, "flow").unwrap_or_else(|| "automatic".into()),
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
                        if gone {
                            t.add(&id, Some(Change::text("Your edits", "Cleared".into())));
                        }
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
                        let Some(id) = id else { continue };
                        // Imports once saved each waiting bill again as it was.
                        if op == "update"
                            && n.iter()
                                .filter(|(k, _)| k.as_str() != "updated_at")
                                .all(|(k, v)| o.get(k) == Some(v))
                        {
                            continue;
                        }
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
                                s.push_str(&format!(", {d}"));
                            }
                            s
                        };
                        if changed("link_state") || changed("txn_id") {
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
                        } else if changed("details") {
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
                v.sort_by_key(|x| std::cmp::Reverse(x.1.abs()));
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
            let total = t.order.len();
            let mut title = title_of(name);
            if fetched > 0 {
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
                .take(SHOWN)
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
            out.push(Entry {
                cmd_id: cmd_id.clone(),
                seq: *to,
                at: at.clone(),
                client: client.clone(),
                name: name.clone(),
                title,
                items,
                more: total.saturating_sub(SHOWN),
                txn_id: (total == 1).then(|| t.order[0].clone()),
                undone: undone.contains(cmd_id),
                is_undo: name == "undo",
                manual,
            });
            if out.len() >= limit {
                return Ok(out);
            }
        }
    }
    Ok(out)
}
