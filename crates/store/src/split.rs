//! Split a payment with people (the bill splitter of Pennywise 1).
//!
//! `split.set` writes the payment's lines: my part keeps its category, each
//! person's part is a line with flow `lent` (not my spending). `split.settle`
//! marks a person's part paid back; the payment they sent, when picked, gets
//! flow `repaid` (not income). Every command is undoable.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::money;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

pub(crate) fn clean_name(s: &str) -> R<String> {
    let n = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() || n.chars().count() > 60 {
        return Err(rejected("a name has 1 to 60 letters"));
    }
    if n.eq_ignore_ascii_case("you") || n.eq_ignore_ascii_case("me") {
        return Err(rejected("“You” is you; use another name"));
    }
    Ok(n)
}

/// The id of a person by name, made when new.
fn person_id(tx: &Transaction, name: &str) -> R<String> {
    let n = clean_name(name)?;
    if let Some(id) = crate::person::find(tx, &n)? {
        return Ok(id);
    }
    let id = new_id();
    tx.execute(
        &format!("INSERT INTO person (id, name, created_at, updated_at) VALUES (?1, ?2, {NOW_SQL}, {NOW_SQL})"),
        params![id, n],
    )?;
    Ok(id)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonAdd {
    pub name: String,
}

/// `person.add`: a person to split with (the same name gives the same person).
pub fn person_add(tx: &Transaction, a: &PersonAdd) -> R<Value> {
    Ok(json!({ "id": person_id(tx, &a.name)? }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Share {
    /// A person's name (new names make a new person).
    pub name: String,
    /// What they owe, in paise (positive).
    pub amount_minor: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitSet {
    pub txn_id: String,
    pub shares: Vec<Share>,
    /// The splitter's state, kept for the screen.
    #[serde(default)]
    pub detail: Option<Value>,
}

fn live_split(tx: &Connection, txn_id: &str) -> rusqlite::Result<Option<String>> {
    tx.query_row(
        "SELECT id FROM split WHERE txn_id = ?1 AND deleted_at IS NULL",
        [txn_id],
        |r| r.get(0),
    )
    .optional()
}

fn any_settled(tx: &Transaction, split_id: &str) -> R<bool> {
    Ok(tx.query_row(
        "SELECT count(*) > 0 FROM split_share WHERE split_id = ?1 AND deleted_at IS NULL AND settled_at IS NOT NULL",
        [split_id],
        |r| r.get(0),
    )?)
}

fn drop_split(tx: &Transaction, split_id: &str, txn_id: &str) -> R<()> {
    tx.execute(
        &format!("UPDATE split_share SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE split_id = ?1 AND deleted_at IS NULL"),
        [split_id],
    )?;
    tx.execute(
        &format!("UPDATE split SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1"),
        [split_id],
    )?;
    tx.execute(
        &format!("UPDATE txn_alloc SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE txn_id = ?1 AND deleted_at IS NULL"),
        [txn_id],
    )?;
    Ok(())
}

/// My part of a split payment, one line per category: (category, paise).
fn my_parts(tx: &Transaction, txn_id: &str) -> R<Vec<(Option<String>, i64)>> {
    let mut st = tx.prepare_cached(
        "SELECT category_id, -amount_minor FROM txn_alloc \
         WHERE txn_id = ?1 AND deleted_at IS NULL AND flow IS NULL AND note = 'My part' \
          AND amount_minor < 0 ORDER BY line_no",
    )?;
    Ok(st
        .query_map([txn_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<_, _>>()?)
}

/// `mine` over the same categories in the same proportion; adds up exactly.
fn spread(mine: i64, over: &[(Option<String>, i64)]) -> Vec<(Option<String>, i64)> {
    let total: i128 = over.iter().map(|(_, v)| i128::from(*v)).sum();
    let (mut sum, mut given) = (0i128, 0i64);
    let mut out = Vec::new();
    for (c, v) in over {
        sum += i128::from(*v);
        let upto = (i128::from(mine) * sum / total.max(1)) as i64;
        if upto > given {
            out.push((c.clone(), upto - given));
        }
        given = upto;
    }
    out
}

fn detail_text(d: &Value) -> R<String> {
    let s = d.to_string();
    if s.len() > 20_000 {
        return Err(rejected("the split is too large"));
    }
    Ok(s)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitDetail {
    pub txn_id: String,
    pub detail: Value,
}

/// `split.detail`: who had which item of a payment that is split already. No
/// amount, category or paid-back mark changes.
pub fn set_detail(tx: &Transaction, a: &SplitDetail) -> R<Value> {
    crate::lock::check(tx, &a.txn_id)?;
    let s = live_split(tx, &a.txn_id)?.ok_or_else(|| rejected("this payment is not split"))?;
    if !a.detail.is_object() {
        return Err(rejected("the split's items are not readable"));
    }
    tx.execute(
        &format!("UPDATE split SET detail = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![
            s,
            detail_text(&crate::person::main_names_in(tx, &a.detail)?)?
        ],
    )?;
    Ok(json!({ "id": s }))
}

/// `split.set`: split money out with people; replaces an earlier split.
pub fn set(tx: &Transaction, a: &SplitSet) -> R<Value> {
    crate::lock::check(tx, &a.txn_id)?;
    let amount: i64 = tx
        .query_row(
            "SELECT amount_minor FROM txn WHERE id = ?1 AND deleted_at IS NULL AND merged_into IS NULL",
            [&a.txn_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| rejected("no such payment"))?;
    if amount >= 0 {
        return Err(rejected("only money you paid can be split"));
    }
    if a.shares.is_empty() || a.shares.len() > 40 {
        return Err(rejected("split with 1 to 40 people"));
    }
    let paid = -amount;
    let mut people = Vec::with_capacity(a.shares.len());
    let mut sum = 0i64;
    for s in &a.shares {
        if s.amount_minor <= 0 {
            return Err(rejected(format!("{}: a part must be more than ₹0", s.name)));
        }
        let id = person_id(tx, &s.name)?;
        if people.iter().any(|(p, _)| p == &id) {
            return Err(rejected(format!("{} is in the split twice", s.name)));
        }
        sum += s.amount_minor;
        people.push((id, s.amount_minor));
    }
    let mine = paid - sum;
    if mine < 0 {
        return Err(rejected(format!(
            "the parts add up to {}, more than the {} you paid",
            money::format_inr(sum),
            money::format_inr(paid)
        )));
    }
    let old = live_split(tx, &a.txn_id)?;
    let mut my_lines: Vec<(Option<String>, i64)> = Vec::new();
    if let Some(s) = &old {
        if any_settled(tx, s)? {
            return Err(rejected(
                "someone already paid back; mark them not paid first",
            ));
        }
        my_lines = my_parts(tx, &a.txn_id)?;
        drop_split(tx, s, &a.txn_id)?;
    } else {
        let lines: i64 = tx.query_row(
            "SELECT count(*) FROM txn_alloc WHERE txn_id = ?1 AND deleted_at IS NULL",
            [&a.txn_id],
            |r| r.get(0),
        )?;
        if lines > 0 {
            return Err(rejected(
                "this payment is split into categories; remove that split first",
            ));
        }
    }
    // My part keeps the category the payment has now.
    let cat: Option<String> = tx
        .query_row(
            "SELECT category_id FROM d_txn WHERE txn_id = ?1 ORDER BY line_no LIMIT 1",
            [&a.txn_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let detail = a
        .detail
        .as_ref()
        .map(|d| detail_text(&crate::person::main_names_in(tx, d)?))
        .transpose()?;
    let split_id = new_id();
    tx.execute(
        &format!("INSERT INTO split (id, txn_id, detail, created_at, updated_at) VALUES (?1, ?2, ?3, {NOW_SQL}, {NOW_SQL})"),
        params![split_id, a.txn_id, detail],
    )?;
    let mut line = 1i64;
    let alloc = |line: i64,
                 amt: i64,
                 cat: &Option<String>,
                 flow: Option<&str>,
                 note: Option<String>| {
        tx.execute(
            &format!(
                "INSERT INTO txn_alloc (id, txn_id, line_no, amount_minor, category_id, flow, note, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, {NOW_SQL}, {NOW_SQL})"
            ),
            params![new_id(), a.txn_id, line, amt, cat, flow, note],
        )
    };
    if my_lines.is_empty() {
        my_lines.push((cat, 1));
    }
    for (c, v) in spread(mine, &my_lines) {
        alloc(line, -v, &c, None, Some("My part".into()))?;
        line += 1;
    }
    let mut made = Vec::new();
    for (pid, amt) in &people {
        let name: String =
            tx.query_row("SELECT name FROM person WHERE id = ?1", [pid], |r| r.get(0))?;
        let share_id = new_id();
        made.push(json!({ "id": share_id, "name": name }));
        tx.execute(
            &format!(
                "INSERT INTO split_share (id, split_id, person_id, amount_minor, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, {NOW_SQL}, {NOW_SQL})"
            ),
            params![share_id, split_id, pid, amt],
        )?;
        alloc(
            line,
            -amt,
            &None,
            Some("lent"),
            Some(format!("{name}'s part")),
        )?;
        line += 1;
    }
    // One line only (all of it is one person's): the alloc table needs 2+
    // lines, so the payment itself becomes money lent.
    if line == 2 {
        tx.execute(
            &format!("UPDATE txn_alloc SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE txn_id = ?1 AND deleted_at IS NULL"),
            [&a.txn_id],
        )?;
        crate::ledger::ensure_user(tx, &a.txn_id)?;
        tx.execute(
            &format!("UPDATE txn_user SET flow = 'lent', updated_at = {NOW_SQL} WHERE txn_id = ?1"),
            [&a.txn_id],
        )?;
    }
    Ok(json!({ "id": split_id, "mine_minor": mine, "shares": made }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TxnRef {
    pub txn_id: String,
}

/// `split.remove`: the payment is mine again.
pub fn remove(tx: &Transaction, a: &TxnRef) -> R<Value> {
    crate::lock::check(tx, &a.txn_id)?;
    let s = live_split(tx, &a.txn_id)?.ok_or_else(|| rejected("this payment is not split"))?;
    if any_settled(tx, &s)? {
        return Err(rejected(
            "someone already paid back; mark them not paid first",
        ));
    }
    drop_split(tx, &s, &a.txn_id)?;
    tx.execute(
        &format!("UPDATE txn_user SET flow = NULL, updated_at = {NOW_SQL} WHERE txn_id = ?1 AND flow = 'lent'"),
        [&a.txn_id],
    )?;
    Ok(json!({ "txn_id": a.txn_id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settle {
    /// The share (split_share.id).
    pub id: String,
    /// The payment they sent back (money in), if any.
    #[serde(default)]
    pub txn_id: Option<String>,
}

/// `split.settle`: this person paid their part back.
pub fn settle(tx: &Transaction, a: &Settle) -> R<Value> {
    let state: Option<Option<String>> = tx
        .query_row(
            "SELECT settled_at FROM split_share WHERE id = ?1 AND deleted_at IS NULL",
            [&a.id],
            |r| r.get(0),
        )
        .optional()?;
    match state {
        None => return Err(rejected("no such share")),
        Some(Some(_)) => return Err(rejected("already paid back")),
        Some(None) => {}
    }
    if let Some(t) = &a.txn_id {
        let amt: i64 = tx
            .query_row(
                "SELECT amount_minor FROM txn WHERE id = ?1 AND deleted_at IS NULL AND merged_into IS NULL",
                [t],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| rejected("no such payment"))?;
        if amt <= 0 {
            return Err(rejected("pick money that came in"));
        }
        crate::lock::check(tx, t)?;
        crate::ledger::ensure_user(tx, t)?;
        tx.execute(
            &format!(
                "UPDATE txn_user SET flow = 'repaid', updated_at = {NOW_SQL} WHERE txn_id = ?1"
            ),
            [t],
        )?;
    }
    tx.execute(
        &format!("UPDATE split_share SET settled_at = {NOW_SQL}, settled_txn_id = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![a.id, a.txn_id],
    )?;
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareRef {
    pub id: String,
}

/// `split.unsettle`: not paid back after all.
pub fn unsettle(tx: &Transaction, a: &ShareRef) -> R<Value> {
    let row: Option<(Option<String>, Option<String>)> = tx
        .query_row(
            "SELECT settled_at, settled_txn_id FROM split_share WHERE id = ?1 AND deleted_at IS NULL",
            [&a.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((Some(_), credit)) = row else {
        return Err(rejected("this part is not paid back"));
    };
    if let Some(t) = credit {
        let others: bool = tx.query_row(
            "SELECT count(*) > 0 FROM split_share WHERE settled_txn_id = ?1 AND id <> ?2 AND deleted_at IS NULL",
            params![t, a.id],
            |r| r.get(0),
        )?;
        if !others {
            tx.execute(
                &format!("UPDATE txn_user SET flow = NULL, updated_at = {NOW_SQL} WHERE txn_id = ?1 AND flow = 'repaid'"),
                [&t],
            )?;
        }
    }
    tx.execute(
        &format!("UPDATE split_share SET settled_at = NULL, settled_txn_id = NULL, updated_at = {NOW_SQL} WHERE id = ?1"),
        [&a.id],
    )?;
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Serialize)]
pub struct ShareView {
    pub id: String,
    pub person_id: String,
    pub name: String,
    pub amount_minor: i64,
    pub settled_at: Option<String>,
    pub settled_txn_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SplitView {
    pub id: String,
    pub mine_minor: i64,
    pub shares: Vec<ShareView>,
    pub detail: Option<Value>,
    /// Money that came in from the payment day to 60 days after, not yet
    /// used to settle another share: what a friend's pay-back can be.
    pub credits: Vec<Credit>,
}

#[derive(Debug, Serialize)]
pub struct Credit {
    pub txn_id: String,
    pub booked_on: String,
    pub text: String,
    pub amount_minor: i64,
}

fn credits_after(conn: &Connection, txn_id: &str) -> crate::Result<Vec<Credit>> {
    let mut st = conn.prepare_cached(
        "SELECT c.id, c.booked_on, c.text, c.amount_minor FROM txn p \
         JOIN txn c ON c.amount_minor > 0 AND c.deleted_at IS NULL AND c.merged_into IS NULL \
          AND c.status IN ('settled','pending') AND c.booked_on >= p.booked_on AND c.booked_on <= date(p.booked_on, '+60 days') \
         WHERE p.id = ?1 AND NOT EXISTS (SELECT 1 FROM split_share s WHERE s.settled_txn_id = c.id AND s.deleted_at IS NULL) \
          AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE l.in_txn_id = c.id AND l.deleted_at IS NULL) \
          AND NOT EXISTS (SELECT 1 FROM txn_user u WHERE u.txn_id = c.id AND u.flow IN ('income', 'refund', 'transfer', 'loan_disbursal', 'adjustment')) \
         ORDER BY c.booked_on LIMIT 40",
    )?;
    Ok(st
        .query_map([txn_id], |r| {
            Ok(Credit {
                txn_id: r.get(0)?,
                booked_on: r.get(1)?,
                text: r.get(2)?,
                amount_minor: r.get(3)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?)
}

fn shares_of(conn: &Connection, split_id: &str) -> crate::Result<Vec<ShareView>> {
    let mut st = conn.prepare_cached(
        "SELECT s.id, p.id, p.name, s.amount_minor, s.settled_at, s.settled_txn_id FROM split_share s \
         JOIN person p ON p.id = s.person_id WHERE s.split_id = ?1 AND s.deleted_at IS NULL ORDER BY p.name",
    )?;
    Ok(st
        .query_map([split_id], |r| {
            Ok(ShareView {
                id: r.get(0)?,
                person_id: r.get(1)?,
                name: r.get(2)?,
                amount_minor: r.get(3)?,
                settled_at: r.get(4)?,
                settled_txn_id: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?)
}

pub fn of_txn(conn: &Connection, txn_id: &str, amount: i64) -> crate::Result<Option<SplitView>> {
    let row: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT id, detail FROM split WHERE txn_id = ?1 AND deleted_at IS NULL",
            [txn_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((id, detail)) = row else {
        return Ok(None);
    };
    let shares = shares_of(conn, &id)?;
    let others: i64 = shares.iter().map(|s| s.amount_minor).sum();
    Ok(Some(SplitView {
        id,
        mine_minor: -amount - others,
        shares,
        detail: detail.and_then(|d| serde_json::from_str(&d).ok()),
        credits: credits_after(conn, txn_id)?,
    }))
}

#[derive(Debug, Serialize)]
pub struct OpenShare {
    pub id: String,
    pub txn_id: String,
    pub booked_on: String,
    pub text: String,
    pub paid_minor: i64,
    pub amount_minor: i64,
    pub settled_at: Option<String>,
    /// The money in that paid it, when it came by bank.
    pub settled_txn_id: Option<String>,
    /// The splitter's state of the whole payment: who had which item.
    pub detail: Option<Value>,
}

#[derive(Debug, Serialize)]
pub struct PersonView {
    pub id: String,
    pub name: String,
    /// Their other names, in the bank's text or before a merge.
    pub also: Vec<String>,
    /// What they still owe me.
    pub owes_minor: i64,
    pub shares: Vec<OpenShare>,
}

/// Everyone I split with, who owes the most first; each with their parts (open first).
pub fn people(conn: &Connection) -> crate::Result<Vec<PersonView>> {
    let mut st = conn.prepare(
        "SELECT id, name FROM person WHERE deleted_at IS NULL ORDER BY name COLLATE NOCASE",
    )?;
    let ps: Vec<(String, String)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let mut sh = conn.prepare(
        "SELECT s.id, t.id, t.booked_on, coalesce(p.name, t.text), -t.amount_minor, s.amount_minor, s.settled_at, x.detail, s.settled_txn_id \
         FROM split_share s JOIN split x ON x.id = s.split_id AND x.deleted_at IS NULL \
         JOIN txn t ON t.id = x.txn_id \
         LEFT JOIN d_txn d ON d.txn_id = t.id AND d.line_no = (SELECT min(line_no) FROM d_txn WHERE txn_id = t.id) \
         LEFT JOIN payee p ON p.id = d.payee_id \
         WHERE s.person_id = ?1 AND s.deleted_at IS NULL \
         ORDER BY s.settled_at IS NOT NULL, t.booked_on DESC",
    )?;
    let mut also = conn.prepare(
        "SELECT name FROM person_alias WHERE person_id = ?1 AND deleted_at IS NULL ORDER BY name COLLATE NOCASE",
    )?;
    let mut out = Vec::with_capacity(ps.len());
    for (id, name) in ps {
        let shares: Vec<OpenShare> = sh
            .query_map([&id], |r| {
                Ok(OpenShare {
                    id: r.get(0)?,
                    txn_id: r.get(1)?,
                    booked_on: r.get(2)?,
                    text: r.get(3)?,
                    paid_minor: r.get(4)?,
                    amount_minor: r.get(5)?,
                    settled_at: r.get(6)?,
                    settled_txn_id: r.get(8)?,
                    detail: r
                        .get::<_, Option<String>>(7)?
                        .and_then(|d| serde_json::from_str(&d).ok()),
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        let owes_minor = shares
            .iter()
            .filter(|s| s.settled_at.is_none())
            .map(|s| s.amount_minor)
            .sum();
        let also = also
            .query_map([&id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        out.push(PersonView {
            id,
            also,
            name,
            owes_minor,
            shares,
        });
    }
    out.sort_by(|a, b| {
        b.owes_minor
            .cmp(&a.owes_minor)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MyCategory {
    pub txn_id: String,
    #[serde(default)]
    pub category_id: Option<String>,
    /// By item instead: the bill, and each of its items with the category it counts in.
    #[serde(default)]
    pub bill_id: Option<String>,
    #[serde(default)]
    pub items: Vec<CategoryPick>,
}

/// The category of one bill item on a split payment (`line` counts from 0).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryPick {
    pub line: usize,
    #[serde(default)]
    pub category_id: Option<String>,
    /// What my share of this item cost, in paise: only its size next to the others counts.
    pub mine_minor: i64,
    /// Who else has it, and do I: kept on the bill when it had no pick yet.
    #[serde(default)]
    pub people: Vec<String>,
    #[serde(default = "yes")]
    pub me: bool,
}

fn check_category(tx: &Transaction, id: &Option<String>) -> R<()> {
    let Some(c) = id else { return Ok(()) };
    let ok: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM category WHERE id = ?1 AND archived_at IS NULL)",
        [c],
        |r| r.get(0),
    )?;
    ok.then_some(()).ok_or_else(|| rejected("no such category"))
}

/// `split.category`: the category of my part of a split payment, as one or by
/// bill item. Who owes what never changes, so it also works after a pay back.
pub fn my_category(tx: &Transaction, a: &MyCategory) -> R<Value> {
    crate::lock::check(tx, &a.txn_id)?;
    if let Some(bill) = &a.bill_id {
        return my_item_categories(tx, a, bill);
    }
    check_category(tx, &a.category_id)?;
    let n = tx.execute(
        &format!(
            "UPDATE txn_alloc SET category_id = ?2, updated_at = {NOW_SQL} \
             WHERE txn_id = ?1 AND deleted_at IS NULL AND flow IS NULL AND note = 'My part'"
        ),
        params![a.txn_id, a.category_id],
    )?;
    if n == 0 {
        return Err(rejected("no part of this payment is yours"));
    }
    Ok(json!({ "txn_id": a.txn_id }))
}

fn my_item_categories(tx: &Transaction, a: &MyCategory, bill: &str) -> R<Value> {
    let old = my_parts(tx, &a.txn_id)?;
    if old.is_empty() {
        return Err(rejected("no part of this payment is yours"));
    }
    let details: Option<String> = tx
        .query_row(
            "SELECT details FROM bill WHERE id = ?1 AND txn_id = ?2 AND link_state = 'linked' AND deleted_at IS NULL",
            params![bill, a.txn_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let Some(details) = details.and_then(|d| serde_json::from_str::<Value>(&d).ok()) else {
        return Err(rejected("this bill is not on this payment"));
    };
    let n_items = details["items"].as_array().map_or(0, Vec::len);
    let mut picks: Vec<ItemPick> =
        serde_json::from_value(details["assign"].clone()).unwrap_or_default();
    let mut over: Vec<(Option<String>, i64)> = Vec::new();
    for i in &a.items {
        if i.line >= n_items {
            return Err(rejected(format!("the bill has no item {}", i.line + 1)));
        }
        check_category(tx, &i.category_id)?;
        let c = i.category_id.clone(); // none stays none: nobody picked another item's
        match picks.iter_mut().find(|p| p.line == i.line) {
            Some(p) => p.category_id = c.clone(),
            None => picks.push(ItemPick {
                line: i.line,
                category_id: c.clone(),
                people: i.people.clone(),
                me: i.me,
                mode: ItemMode::Even,
                values: Default::default(),
            }),
        }
        let v = i.mine_minor.clamp(0, 100_000_000_000);
        if v > 0 {
            match over.iter_mut().find(|(k, _)| *k == c) {
                Some((_, x)) => *x += v,
                None => over.push((c, v)),
            }
        }
    }
    if over.is_empty() {
        return Err(rejected("no item on this bill is yours"));
    }
    // The largest first: it is the payment's main category.
    over.sort_by_key(|(_, v)| std::cmp::Reverse(*v));
    let mine: i64 = old.iter().map(|(_, v)| v).sum();
    // The other people's lines stay as they are, after mine.
    type Lent = (i64, Option<String>, Option<String>, Option<String>);
    let rest: Vec<Lent> = tx
        .prepare_cached(
            "SELECT amount_minor, category_id, flow, note FROM txn_alloc \
             WHERE txn_id = ?1 AND deleted_at IS NULL AND NOT (flow IS NULL AND note = 'My part') ORDER BY line_no",
        )?
        .query_map([&a.txn_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<std::result::Result<_, _>>()?;
    tx.execute(
        &format!("UPDATE txn_alloc SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE txn_id = ?1 AND deleted_at IS NULL"),
        [&a.txn_id],
    )?;
    let lines = spread(mine, &over)
        .into_iter()
        .map(|(c, v)| (-v, c, None, Some("My part".to_string())))
        .chain(rest);
    for (n, (amount, category, flow, note)) in lines.enumerate() {
        tx.execute(
            &format!(
                "INSERT INTO txn_alloc (id, txn_id, line_no, amount_minor, category_id, flow, note, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, {NOW_SQL}, {NOW_SQL})"
            ),
            params![new_id(), a.txn_id, n as i64 + 1, amount, category, flow, note],
        )?;
    }
    picks.sort_by_key(|p| p.line);
    let mut details = details;
    details["assign"] = serde_json::to_value(&picks).unwrap_or(Value::Null);
    tx.execute(
        &format!("UPDATE bill SET details = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![bill, details.to_string()],
    )?;
    Ok(json!({ "txn_id": a.txn_id }))
}

fn yes() -> bool {
    true
}

/// One bill item as the payer assigned it (`line` counts from 0 in the bill's items).
#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ItemPick {
    pub line: usize,
    /// The category of my part of this item; none: the payment's.
    #[serde(default)]
    pub category_id: Option<String>,
    /// Who else shares it.
    #[serde(default)]
    pub people: Vec<String>,
    /// Do I share it? (default yes)
    #[serde(default = "yes")]
    pub me: bool,
    /// How they share it.
    #[serde(default, skip_serializing_if = "ItemMode::is_even")]
    pub mode: ItemMode,
    /// Percent, rupees or shares of each one on it, by name ("You" is the payer).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub values: std::collections::BTreeMap<String, f64>,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ItemMode {
    #[default]
    Even,
    Percent,
    Amount,
    Shares,
}

impl ItemMode {
    // serde asks with a reference.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    fn is_even(&self) -> bool {
        *self == ItemMode::Even
    }
}

impl ItemPick {
    /// What each of `on` has of an item that costs `price` paise, as weights; none: evenly.
    /// The same rules as `splitState` in `web/src/lib/split/state.ts`.
    fn weights(&self, on: &[&str], price: i64) -> R<Vec<u64>> {
        if self.mode == ItemMode::Even || on.len() < 2 && self.mode != ItemMode::Amount {
            return Ok(Vec::new());
        }
        let no = |why: &str| rejected(format!("item {}: {why}", self.line + 1));
        let v: Vec<f64> = on
            .iter()
            .map(|n| self.values.get(*n).copied().unwrap_or(0.0))
            .collect();
        if v.iter().any(|x| !x.is_finite() || *x < 0.0 || *x > 1e9) {
            return Err(no("a part must be a number from 0 up"));
        }
        let (n, sum) = (v.len() as f64, v.iter().sum::<f64>());
        let fits = match self.mode {
            // 33 for each of three means the same for everyone.
            ItemMode::Percent => {
                (sum - 100.0).abs() <= 0.05 * n + 1e-6
                    || n > 2.0 && v.iter().all(|x| *x == (100.0 / n).round())
            }
            ItemMode::Amount => ((sum * 100.0).round() as i64 - price).abs() <= 1,
            _ => sum > 0.0,
        };
        if !fits {
            return Err(no("the parts do not add up"));
        }
        Ok(v.iter().map(|x| (x * 100.0).round() as u64).collect())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillAssign {
    /// The bill, linked to the payment.
    pub id: String,
    pub items: Vec<ItemPick>,
    /// The whole bill split at once (by percent, amount, shares or equally);
    /// the picks then only say the categories and who had what.
    #[serde(default)]
    pub whole: Option<Whole>,
    /// How tax and charges on top of the items are shared. Not said: by percent.
    #[serde(default)]
    pub extras: Extras,
}

/// Tax and charges: the same part for everyone who has an item, or by the prices.
#[derive(Debug, Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Extras {
    Equal,
    #[default]
    Percent,
}

impl Extras {
    /// What the bill keeps (`assign_extras`).
    pub(crate) fn of(details: &Value) -> Self {
        serde_json::from_value(details["assign_extras"].clone()).unwrap_or_default()
    }
}

#[derive(Debug, Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WholeMode {
    Equal,
    Percent,
    Amount,
    Shares,
}

/// One split of the whole payment. `values` holds only what was typed, by name
/// ("You" is the payer): percent, rupees or shares. Who has nothing typed
/// shares the rest equally (one share each by shares).
/// `wholeParts` in `web/src/lib/split/state.ts` has the same rules.
#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Whole {
    pub mode: WholeMode,
    pub people: Vec<String>,
    #[serde(default)]
    pub values: std::collections::BTreeMap<String, f64>,
}

const ME: &str = "You";

/// Split `total` by weights to the paisa (largest remainder).
fn apportion(total: i64, weights: &[f64]) -> Vec<i64> {
    let sum: f64 = weights.iter().sum();
    let raw: Vec<f64> = weights.iter().map(|w| total as f64 * w / sum).collect();
    let mut out: Vec<i64> = raw.iter().map(|v| v.floor() as i64).collect();
    let mut left = total - out.iter().sum::<i64>();
    let mut by: Vec<usize> = (0..raw.len()).filter(|i| weights[*i] > 0.0).collect();
    by.sort_by(|a, b| (raw[*b] - raw[*b].floor()).total_cmp(&(raw[*a] - raw[*a].floor())));
    for i in by {
        if left > 0 {
            out[i] += 1;
            left -= 1;
        }
    }
    out
}

impl Whole {
    /// What each one pays of `paid`: my part, then the people in order.
    fn parts(&self, paid: i64) -> R<(i64, Vec<i64>)> {
        if self.people.is_empty() || self.people.len() > 40 {
            return Err(rejected("split with 1 to 40 people"));
        }
        let typed: Vec<Option<f64>> = std::iter::once(ME)
            .chain(self.people.iter().map(String::as_str))
            .map(|n| self.values.get(n).copied())
            .collect();
        if typed
            .iter()
            .flatten()
            .any(|v| !v.is_finite() || *v < 0.0 || *v > 1e9)
        {
            return Err(rejected("a part must be a number from 0 up"));
        }
        let n = typed.len() as f64;
        let free = typed.iter().filter(|v| v.is_none()).count() as f64;
        let sum: f64 = typed.iter().flatten().sum();
        let mut all = match self.mode {
            WholeMode::Equal => apportion(paid, &vec![1.0; typed.len()]),
            WholeMode::Shares => {
                let w: Vec<f64> = typed.iter().map(|v| v.unwrap_or(1.0)).collect();
                if w.iter().sum::<f64>() <= 0.0 {
                    return Err(rejected("nobody has a share"));
                }
                apportion(paid, &w)
            }
            WholeMode::Percent => {
                let gap = 100.0 - sum;
                // 33 for each of three means the same for everyone.
                let even = typed.iter().all(|v| *v == Some((100.0 / n).round()));
                if gap < -(0.05 * n + 1e-6) && !even
                    || free == 0.0 && gap > 0.05 * n + 1e-6 && !even
                {
                    return Err(rejected("the percentages do not add up to 100"));
                }
                let each = if free > 0.0 { gap.max(0.0) / free } else { 0.0 };
                let w: Vec<f64> = typed.iter().map(|v| v.unwrap_or(each)).collect();
                apportion(paid, &w)
            }
            WholeMode::Amount => {
                let mut out: Vec<i64> = typed
                    .iter()
                    .map(|v| (v.unwrap_or(0.0) * 100.0).round() as i64)
                    .collect();
                let rest = paid - out.iter().sum::<i64>();
                if free > 0.0 && rest >= 0 {
                    let w: Vec<f64> = typed
                        .iter()
                        .map(|v| if v.is_none() { 1.0 } else { 0.0 })
                        .collect();
                    for (o, v) in out.iter_mut().zip(apportion(rest, &w)) {
                        *o += v;
                    }
                } else {
                    // The payment is not the bill's total: I take the difference.
                    out[0] += rest;
                }
                if rest < 0 && free > 0.0 || out[0] < 0 {
                    return Err(rejected("the parts are more than the payment"));
                }
                out
            }
        };
        let mine = all.remove(0);
        Ok((mine, all))
    }
}

/// `bill.assign`: category and split by bill item. The payment is the total;
/// tax, fees and discounts spread over the items (`pennywise_core::itemize`).
/// My part becomes one line per category; each person's part a `lent` line,
/// with a split for paying back. The picks stay on the bill for the screen.
pub fn assign(tx: &Transaction, a: &BillAssign) -> R<Value> {
    crate::bill::whole_bill(tx, &a.id)?;
    let items = crate::person::main_picks(tx, &a.items)?;
    let whole = a
        .whole
        .as_ref()
        .map(|w| crate::person::main_whole(tx, w))
        .transpose()?;
    #[allow(clippy::type_complexity)]
    let row: Option<(Option<String>, String, Option<String>, Option<i64>)> = tx
        .query_row(
            "SELECT txn_id, link_state, details, total_minor FROM bill WHERE id = ?1 AND deleted_at IS NULL",
            [&a.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((txn_id, link_state, details, total)) = row else {
        return Err(rejected("that bill no longer exists"));
    };
    let details: Value = details
        .and_then(|d| serde_json::from_str(&d).ok())
        .unwrap_or(Value::Null);
    if matches!(details["kind"].as_str(), Some("salary" | "petrol")) {
        return Err(rejected("this photo has no items to share"));
    }
    let no_items = details["items"].as_array().is_none_or(Vec::is_empty);
    let Some(txn_id) = txn_id.filter(|_| link_state == "linked") else {
        // The screen of a UPI app has no items: only a split of the whole, or none any more.
        if no_items && items.is_empty() && whole.is_none() {
            keep_picks(tx, &a.id, details, &items, None, a.extras, false)?;
            return Ok(json!({ "id": a.id }));
        }
        // No payment yet (the bank has not sent it): check the picks and keep
        // them on the bill; linking the payment later applies them.
        picked(tx, &details, &items, whole.is_some())?;
        if let Some(w) = &whole {
            w.parts(total.unwrap_or(100_000_000_000))?;
        }
        keep_picks(tx, &a.id, details, &items, whole.as_ref(), a.extras, true)?;
        return Ok(json!({ "id": a.id, "pending": true }));
    };
    apply(tx, &a.id, txn_id, details, &items, whole.as_ref(), a.extras)
}

/// Save the picks on the bill; `pending` until a payment takes them.
fn keep_picks(
    tx: &Transaction,
    bill_id: &str,
    details: Value,
    picks: &[ItemPick],
    whole: Option<&Whole>,
    extras: Extras,
    pending: bool,
) -> R<()> {
    let mut details = if details.is_object() {
        details
    } else {
        json!({})
    };
    details["assign"] = serde_json::to_value(picks).unwrap_or(Value::Null);
    if let Some(w) = whole {
        details["assign_whole"] = serde_json::to_value(w).unwrap_or(Value::Null);
    } else if let Some(m) = details.as_object_mut() {
        m.remove("assign_whole");
    }
    if extras == Extras::Equal {
        details["assign_extras"] = json!(extras);
    } else if let Some(m) = details.as_object_mut() {
        m.remove("assign_extras");
    }
    if pending {
        details["assign_pending"] = json!(true);
    } else if let Some(m) = details.as_object_mut() {
        m.remove("assign_pending");
    }
    tx.execute(
        &format!("UPDATE bill SET details = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![bill_id, details.to_string()],
    )?;
    Ok(())
}

/// The splitter's state of a bill split at once: who had what by the picks, how
/// it was split, and the amounts as fixed totals.
fn whole_detail(bill_id: &str, w: &Whole, picks: &[ItemPick], lines: usize, owed: &[i64]) -> Value {
    let items: Vec<Value> = (0..lines)
        .map(|i| {
            let mut who = Vec::new();
            match picks.iter().find(|p| p.line == i) {
                Some(p) => {
                    if p.me {
                        who.push(ME.to_string());
                    }
                    who.extend(w.people.iter().filter(|n| p.people.contains(n)).cloned());
                }
                None => who.push(ME.to_string()),
            }
            json!({ "line": i + 1, "people": who, "mode": "even", "values": {} })
        })
        .collect();
    let totals: serde_json::Map<String, Value> = w
        .people
        .iter()
        .zip(owed)
        .map(|(n, v)| (n.clone(), json!(*v as f64 / 100.0)))
        .collect();
    json!({
        "by_bill": bill_id, "people": w.people, "items": items, "overrides": totals,
        "whole": { "mode": w.mode, "values": w.values },
    })
}

/// The picks as itemize wants them: everyone on the bill (index 0 is me) and
/// one item per bill line. Checks need no payment. A split of the whole needs no items.
fn picked(
    tx: &Transaction,
    details: &Value,
    picks_in: &[ItemPick],
    whole: bool,
) -> R<(Vec<String>, Vec<pennywise_core::itemize::Item<String>>)> {
    use pennywise_core::itemize::Item;
    let lines = details["items"].as_array().cloned().unwrap_or_default();
    if lines.is_empty() && !whole {
        return Err(rejected("this bill has no items"));
    }
    if picks_in.len() > lines.len() {
        return Err(rejected("more picks than items on the bill"));
    }
    // People: index 0 is me.
    let mut names: Vec<String> = vec![String::new()];
    let mut picks: Vec<Option<&ItemPick>> = vec![None; lines.len()];
    for p in picks_in {
        let slot = picks
            .get_mut(p.line)
            .ok_or_else(|| rejected(format!("the bill has no item {}", p.line + 1)))?;
        if slot.is_some() {
            return Err(rejected(format!("item {} is picked twice", p.line + 1)));
        }
        *slot = Some(p);
        if let Some(c) = &p.category_id {
            let ok: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM category WHERE id = ?1 AND archived_at IS NULL",
                    [c],
                    |r| r.get(0),
                )
                .optional()?;
            if ok.is_none() {
                return Err(rejected("no such category"));
            }
        }
        for n in &p.people {
            let n = clean_name(n)?;
            if !names[1..].iter().any(|m| m.eq_ignore_ascii_case(&n)) {
                names.push(n);
            }
        }
    }
    if names.len() > 41 {
        return Err(rejected("split with 1 to 40 people"));
    }
    let mut items = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        let price = line["amount"]
            .as_f64()
            .filter(|r| r.is_finite() && r.abs() < 1e9)
            .map(|r| (r * 100.0).round() as i64)
            .unwrap_or(0);
        let (category, parties, weights) = match picks[i] {
            None => (None, vec![0], Vec::new()),
            Some(p) => {
                let mut parties = Vec::new();
                if p.me {
                    parties.push(0);
                }
                for n in &p.people {
                    let n = clean_name(n)?;
                    let k = names
                        .iter()
                        .position(|m| m.eq_ignore_ascii_case(&n))
                        .unwrap_or(0);
                    if !parties.contains(&k) {
                        parties.push(k);
                    }
                }
                if parties.is_empty() && price > 0 {
                    return Err(rejected(format!("item {} has nobody on it", i + 1)));
                }
                let on: Vec<&str> = parties
                    .iter()
                    .map(|k| if *k == 0 { ME } else { names[*k].as_str() })
                    .collect();
                let weights = if price > 0 {
                    p.weights(&on, price)?
                } else {
                    Vec::new()
                };
                (p.category_id.clone(), parties, weights)
            }
        };
        items.push(Item {
            price_minor: price,
            category,
            parties,
            weights,
        });
    }
    Ok((names, items))
}

/// Split and file the payment by the bill's picks (the bill is linked to it).
pub(crate) fn apply(
    tx: &Transaction,
    bill_id: &str,
    txn_id: String,
    details: Value,
    picks_in: &[ItemPick],
    whole: Option<&Whole>,
    extras: Extras,
) -> R<Value> {
    use pennywise_core::itemize::{ItemizeError, itemize, itemize_equal};
    crate::lock::check(tx, &txn_id)?;
    // Picks that waited can have a name that was joined or changed since.
    let picks_in = &crate::person::main_picks(tx, picks_in)?[..];
    let whole = whole
        .map(|w| crate::person::main_whole(tx, w))
        .transpose()?;
    let amount: i64 = tx.query_row(
        "SELECT amount_minor FROM txn WHERE id = ?1",
        [&txn_id],
        |r| r.get(0),
    )?;
    if amount >= 0 {
        return Err(rejected("only money you paid can be split by item"));
    }
    let (mut names, items) = picked(tx, &details, picks_in, whole.is_some())?;
    let share = if extras == Extras::Equal {
        itemize_equal
    } else {
        itemize
    };
    let mut out = match share(-amount, &items, names.len()) {
        Ok(o) => o,
        // The whole payment is split: no price of an item is needed.
        Err(ItemizeError::NoItems) if whole.is_some() => pennywise_core::itemize::Itemized {
            cost_minor: vec![],
            mine: vec![],
            owed: vec![0],
        },
        Err(ItemizeError::NoItems) => return Err(rejected("no item on this bill has a price")),
        Err(_) => return Err(rejected("these picks do not add up")),
    };
    let mut detail = json!({ "by_bill": bill_id });
    if let Some(w) = &whole {
        let (mine, others) = w.parts(-amount)?;
        // The items still say the categories of my part; with no items, the category set on the bill.
        if out.mine.is_empty() {
            let plan = details["plan"]["category_id"].as_str().map(String::from);
            out.mine.push((plan, 1));
        }
        out.mine = spread(mine, &out.mine);
        names = std::iter::once(String::new())
            .chain(w.people.iter().cloned())
            .collect();
        out.owed = std::iter::once(0).chain(others).collect();
        out.cost_minor = std::iter::once(mine)
            .chain(out.owed[1..].iter().copied())
            .collect();
        detail = whole_detail(bill_id, w, picks_in, items.len(), &out.owed[1..]);
    }

    // What the payment is now: my part without a pick keeps it.
    let current: Option<String> = tx
        .query_row(
            "SELECT category_id FROM d_txn WHERE txn_id = ?1 ORDER BY line_no LIMIT 1",
            [&txn_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    if let Some(s) = live_split(tx, &txn_id)? {
        if any_settled(tx, &s)? {
            return Err(rejected(
                "someone already paid back; mark them not paid first",
            ));
        }
        drop_split(tx, &s, &txn_id)?;
        // A split with one person made the whole payment money lent.
        tx.execute(
            &format!("UPDATE txn_user SET flow = NULL, updated_at = {NOW_SQL} WHERE txn_id = ?1 AND flow = 'lent'"),
            [&txn_id],
        )?;
    } else {
        tx.execute(
            &format!("UPDATE txn_alloc SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE txn_id = ?1 AND deleted_at IS NULL"),
            [&txn_id],
        )?;
    }
    let mut mine: Vec<(Option<String>, i64)> = Vec::new();
    for (c, v) in out.mine {
        let c = c.or_else(|| current.clone());
        match mine.iter_mut().find(|(k, _)| *k == c) {
            Some((_, x)) => *x += v,
            None => mine.push((c, v)),
        }
    }
    let owed: Vec<(usize, i64)> = out
        .owed
        .iter()
        .enumerate()
        .filter(|(_, v)| **v > 0)
        .map(|(i, v)| (i, *v))
        .collect();

    if mine.len() + owed.len() > 50 {
        return Err(rejected("too many lines; use fewer categories or people"));
    }
    let alloc = |line: i64, amt: i64, cat: &Option<String>, flow: Option<&str>, note: String| {
        tx.execute(
            &format!(
                "INSERT INTO txn_alloc (id, txn_id, line_no, amount_minor, category_id, flow, note, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, {NOW_SQL}, {NOW_SQL})"
            ),
            params![new_id(), txn_id, line, amt, cat, flow, note],
        )
    };
    let mut made = Vec::new();
    if owed.is_empty() {
        if mine.len() == 1 {
            crate::ledger::txn_categorise(
                tx,
                &crate::ledger::TxnCategorise {
                    id: txn_id.clone(),
                    category_id: mine[0].0.clone(),
                    flow: None,
                },
            )?;
        } else {
            for (i, (c, v)) in mine.iter().enumerate() {
                alloc(i as i64 + 1, -v, c, None, "From the bill".into())?;
            }
        }
    } else {
        let split_id = new_id();
        tx.execute(
            &format!("INSERT INTO split (id, txn_id, detail, created_at, updated_at) VALUES (?1, ?2, ?3, {NOW_SQL}, {NOW_SQL})"),
            params![split_id, txn_id, detail_text(&detail)?],
        )?;
        let mut line = 1i64;
        for (c, v) in &mine {
            alloc(line, -v, c, None, "My part".into())?;
            line += 1;
        }
        for (k, v) in &owed {
            let pid = person_id(tx, &names[*k])?;
            let name: String =
                tx.query_row("SELECT name FROM person WHERE id = ?1", [&pid], |r| {
                    r.get(0)
                })?;
            let share_id = new_id();
            tx.execute(
                &format!(
                    "INSERT INTO split_share (id, split_id, person_id, amount_minor, created_at, updated_at) \
                     VALUES (?1, ?2, ?3, ?4, {NOW_SQL}, {NOW_SQL})"
                ),
                params![share_id, split_id, pid, v],
            )?;
            alloc(line, -v, &None, Some("lent"), format!("{name}'s part"))?;
            made.push(json!({ "id": share_id, "name": name, "amount_minor": v }));
            line += 1;
        }
        if line == 2 {
            tx.execute(
                &format!("UPDATE txn_alloc SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE txn_id = ?1 AND deleted_at IS NULL"),
                [&txn_id],
            )?;
            crate::ledger::ensure_user(tx, &txn_id)?;
            tx.execute(
                &format!(
                    "UPDATE txn_user SET flow = 'lent', updated_at = {NOW_SQL} WHERE txn_id = ?1"
                ),
                [&txn_id],
            )?;
        }
    }
    // The picks stay on the bill, so the screen shows them as set.
    keep_picks(
        tx,
        bill_id,
        details,
        picks_in,
        whole.as_ref(),
        extras,
        false,
    )?;
    Ok(json!({
        "txn_id": txn_id,
        "mine": mine.iter().map(|(c, v)| json!({ "category_id": c, "amount_minor": v })).collect::<Vec<_>>(),
        "shares": made,
        "cost_minor": out.cost_minor,
    }))
}
