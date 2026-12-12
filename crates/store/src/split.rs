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

fn clean_name(s: &str) -> R<String> {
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
    if let Some(id) = tx
        .query_row(
            "SELECT id FROM person WHERE lower(name) = lower(?1) AND deleted_at IS NULL",
            [&n],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    {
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
pub struct PersonRename {
    pub id: String,
    pub name: String,
}

/// `person.rename`.
pub fn person_rename(tx: &Transaction, a: &PersonRename) -> R<Value> {
    let n = clean_name(&a.name)?;
    let n2 = tx.execute(
        &format!("UPDATE person SET name = ?2, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        params![a.id, n],
    );
    match n2 {
        Ok(0) => Err(rejected("no such person")),
        Ok(_) => Ok(json!({ "id": a.id })),
        Err(rusqlite::Error::SqliteFailure(e, _))
            if e.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Err(rejected("someone already has that name"))
        }
        Err(e) => Err(e.into()),
    }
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
    if let Some(s) = &old {
        if any_settled(tx, s)? {
            return Err(rejected(
                "someone already paid back; mark them not paid first",
            ));
        }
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
    let detail = a.detail.as_ref().map(|d| d.to_string());
    if detail.as_ref().is_some_and(|d| d.len() > 20_000) {
        return Err(rejected("the split is too large"));
    }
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
    if mine > 0 {
        alloc(line, -mine, &cat, None, Some("My part".into()))?;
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
}

#[derive(Debug, Serialize)]
pub struct PersonView {
    pub id: String,
    pub name: String,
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
        "SELECT s.id, t.id, t.booked_on, coalesce(p.name, t.text), -t.amount_minor, s.amount_minor, s.settled_at \
         FROM split_share s JOIN split x ON x.id = s.split_id AND x.deleted_at IS NULL \
         JOIN txn t ON t.id = x.txn_id \
         LEFT JOIN d_txn d ON d.txn_id = t.id AND d.line_no = (SELECT min(line_no) FROM d_txn WHERE txn_id = t.id) \
         LEFT JOIN payee p ON p.id = d.payee_id \
         WHERE s.person_id = ?1 AND s.deleted_at IS NULL \
         ORDER BY s.settled_at IS NOT NULL, t.booked_on DESC LIMIT 200",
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
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        let owes_minor = shares
            .iter()
            .filter(|s| s.settled_at.is_none())
            .map(|s| s.amount_minor)
            .sum();
        out.push(PersonView {
            id,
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
}

/// `split.category`: the category of my part of a split payment.
pub fn my_category(tx: &Transaction, a: &MyCategory) -> R<Value> {
    crate::lock::check(tx, &a.txn_id)?;
    if let Some(c) = &a.category_id {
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
