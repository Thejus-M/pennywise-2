//! Payees (build step 8, `docs/FEATURES.md`): every payment is linked to a
//! payee read from its narration, and a payee can carry the user's category
//! rule ("always Groceries for Ramesh Kirana").
//!
//! Which category a payment counts under is decided in `derive.rs`, in this
//! order: the user's category on the payment, a transfer or refund, the
//! user's rule for the payee, then Pennywise's own list
//! (`rules/payees/IN.toml`). `cat_source` says which one won.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::payee;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Scan {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Teach {
    pub txn_id: String,
    pub category_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetCategory {
    pub id: String,
    pub category_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Merge {
    pub from_id: String,
    pub into_id: String,
}

/// `payee.scan` (also run after every import): give every payment's payee
/// key a payee. Keys that have one keep it.
pub fn scan(tx: &Transaction) -> R<Value> {
    let known: HashSet<String> = {
        let mut st = tx.prepare("SELECT key FROM payee_key WHERE deleted_at IS NULL")?;
        st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?
    };
    let texts: Vec<String> = {
        let mut st = tx.prepare("SELECT DISTINCT text FROM txn WHERE deleted_at IS NULL")?;
        st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?
    };
    let mut seen = HashSet::new();
    let mut made = 0;
    for t in texts {
        let Some(p) = payee::parse(&t) else { continue };
        if known.contains(&p.key) || !seen.insert(p.key.clone()) {
            continue;
        }
        let id = new_id();
        tx.execute(
            &format!(
                "INSERT INTO payee (id, name, created_at, updated_at) VALUES (?1, ?2, {NOW_SQL}, {NOW_SQL})"
            ),
            params![id, p.name],
        )?;
        tx.execute(
            &format!(
                "INSERT INTO payee_key (id, payee_id, key, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, {NOW_SQL}, {NOW_SQL})"
            ),
            params![new_id(), id, p.key],
        )?;
        made += 1;
    }
    Ok(json!({ "payees": made }))
}

/// The live payee (after merges) of a payee id.
fn resolve(tx: &Connection, id: &str) -> R<String> {
    let row: Option<(Option<String>, Option<String>)> = tx
        .query_row(
            "SELECT merged_into, deleted_at FROM payee WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    match row {
        Some((None, None)) => Ok(id.to_string()),
        Some((Some(m), _)) => resolve(tx, &m),
        _ => Err(rejected("that payee no longer exists")),
    }
}

fn check_category(tx: &Transaction, c: &Option<String>) -> R<()> {
    if let Some(c) = c {
        let ok: bool = tx.query_row(
            "SELECT count(*) > 0 FROM category WHERE id = ?1 AND deleted_at IS NULL",
            [c],
            |r| r.get(0),
        )?;
        if !ok {
            return Err(rejected("that category does not exist"));
        }
    }
    Ok(())
}

/// The payee of a payment: from its narration's key (made if new).
pub fn of_txn_text(tx: &Transaction, txn_id: &str) -> R<String> {
    let text: String = tx
        .query_row(
            "SELECT text FROM txn WHERE id = ?1 AND deleted_at IS NULL",
            [txn_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| rejected("that payment no longer exists"))?;
    let p = payee::parse(&text)
        .ok_or_else(|| rejected("Pennywise cannot read a payee in this payment"))?;
    let id: Option<String> = tx
        .query_row(
            "SELECT payee_id FROM payee_key WHERE key = ?1 AND deleted_at IS NULL",
            [&p.key],
            |r| r.get(0),
        )
        .optional()?;
    match id {
        Some(id) => resolve(tx, &id),
        None => {
            scan(tx)?;
            let id: String = tx.query_row(
                "SELECT payee_id FROM payee_key WHERE key = ?1 AND deleted_at IS NULL",
                [&p.key],
                |r| r.get(0),
            )?;
            Ok(id)
        }
    }
}

fn set_category_of(tx: &Transaction, id: &str, c: &Option<String>) -> R<()> {
    check_category(tx, c)?;
    tx.execute(
        &format!("UPDATE payee SET category_id = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![id, c],
    )?;
    Ok(())
}

/// `payee.teach`: use this category for every payment to this payment's payee.
///
/// The payment itself gets it for sure: where something beats the payee rule (its bill, a
/// custom rule, an own pick), its own pick becomes the new category. Other payments with an
/// own pick keep it, except when that pick was only the payee's old category: an earlier
/// "all from this payee" left it there, and it is no exception.
/// `payments` says how many payments have the category because of this command.
pub fn teach(tx: &Transaction, a: &Teach) -> R<Value> {
    let id = of_txn_text(tx, &a.txn_id)?;
    let old: Option<String> =
        tx.query_row("SELECT category_id FROM payee WHERE id = ?1", [&id], |r| {
            r.get(0)
        })?;
    set_category_of(tx, &id, &a.category_id)?;
    let source: Option<String> = tx
        .query_row(
            "SELECT cat_source FROM d_txn WHERE txn_id = ?1 AND line_no = 0",
            [&a.txn_id],
            |r| r.get(0),
        )
        .optional()?;
    let follows = |s: &str| matches!(s, "none" | "payee" | "rule" | "guess");
    // No line 0: the payment is split, and its lines keep their own category.
    let pinned = source.as_deref().is_none_or(|s| !follows(s));
    if pinned {
        crate::ledger::txn_categorise(
            tx,
            &crate::ledger::TxnCategorise {
                id: a.txn_id.clone(),
                category_id: a.category_id.clone(),
                flow: None,
            },
        )?;
    } else {
        // A transfer or a refund that only might be one: the pick settles it.
        crate::ledger::follow_pick(tx, &a.txn_id, None, &a.category_id)?;
    }
    let mut moved = 0i64;
    if old.is_some() && old != a.category_id {
        moved = tx.execute(
            &format!(
                "UPDATE txn_user SET category_id = ?1, updated_at = {NOW_SQL} \
                 WHERE deleted_at IS NULL AND category_id = ?2 AND txn_id <> ?3 \
                 AND txn_id IN (SELECT txn_id FROM d_txn WHERE payee_id = ?4)"
            ),
            params![a.category_id, old, a.txn_id, id],
        )? as i64;
    }
    let following: i64 = tx.query_row(
        "SELECT count(DISTINCT txn_id) FROM d_txn WHERE payee_id = ?1 AND txn_id <> ?2 \
         AND line_no = 0 AND cat_source IN ('none', 'payee', 'rule', 'guess')",
        [&id, &a.txn_id],
        |r| r.get(0),
    )?;
    Ok(json!({ "payee_id": id, "payments": following + moved + 1 }))
}

/// `payee.set_category`: the rule for a payee (None: no rule).
pub fn set_category(tx: &Transaction, a: &SetCategory) -> R<Value> {
    let id = resolve(tx, &a.id)?;
    set_category_of(tx, &id, &a.category_id)?;
    Ok(json!({ "id": id }))
}

/// `payee.rename`.
pub fn rename(tx: &Transaction, a: &Rename) -> R<Value> {
    let id = resolve(tx, &a.id)?;
    let name = a.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(rejected("a name has 1 to 80 characters"));
    }
    tx.execute(
        &format!("UPDATE payee SET name = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![id, name],
    )?;
    Ok(json!({ "id": id }))
}

/// `payee.merge`: two names for one payee. `from` points at `into`; its keys
/// move, and `into` keeps its own rule (or takes `from`'s when it has none).
pub fn merge(tx: &Transaction, a: &Merge) -> R<Value> {
    let from = resolve(tx, &a.from_id)?;
    let into = resolve(tx, &a.into_id)?;
    if from == into {
        return Err(rejected("that is the same payee"));
    }
    tx.execute(
        &format!(
            "UPDATE payee SET category_id = (SELECT category_id FROM payee WHERE id = ?2), updated_at = {NOW_SQL} \
             WHERE id = ?1 AND category_id IS NULL"
        ),
        params![into, from],
    )?;
    tx.execute(
        &format!("UPDATE payee SET merged_into = ?2, updated_at = {NOW_SQL} WHERE id = ?1 OR merged_into = ?1"),
        params![from, into],
    )?;
    tx.execute(
        &format!("UPDATE payee_key SET payee_id = ?2, updated_at = {NOW_SQL} WHERE payee_id = ?1 AND deleted_at IS NULL"),
        params![from, into],
    )?;
    Ok(json!({ "id": into }))
}

// ------------------------------------------------------------------ views

#[derive(Debug, Serialize)]
pub struct PayeeView {
    pub id: String,
    pub name: String,
    /// The user's rule, if any.
    pub category_id: Option<String>,
    pub payments: i64,
    pub out_minor: i64,
    pub in_minor: i64,
    pub last_on: Option<String>,
}

pub fn list(conn: &Connection) -> crate::Result<Vec<PayeeView>> {
    let mut st = conn.prepare(
        "SELECT p.id, p.name, p.category_id, count(DISTINCT d.txn_id), \
         coalesce(sum(CASE WHEN d.amount_minor < 0 THEN -d.amount_minor END), 0), \
         coalesce(sum(CASE WHEN d.amount_minor > 0 THEN d.amount_minor END), 0), max(d.booked_on) \
         FROM payee p LEFT JOIN d_txn d ON d.payee_id = p.id \
         WHERE p.deleted_at IS NULL AND p.merged_into IS NULL \
         GROUP BY p.id ORDER BY count(DISTINCT d.txn_id) DESC, p.name",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok(PayeeView {
                id: r.get(0)?,
                name: r.get(1)?,
                category_id: r.get(2)?,
                payments: r.get(3)?,
                out_minor: r.get(4)?,
                in_minor: r.get(5)?,
                last_on: r.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}
