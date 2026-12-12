//! Reconcile and lock an account (build step 11).
//!
//! `account.reconcile` records that the account matched the bank up to a
//! day: the ledger's balance at the end of that day must equal the balance
//! the user read from the bank. Payments on or before that day are then
//! locked: commands that change them are refused until `account.unlock`.
//! A bank line that arrives later inside the locked period breaks the match;
//! the account view shows it.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::Date;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

/// SQL: the payment `t` is not in a locked period.
pub const NOT_LOCKED: &str = "NOT EXISTS (SELECT 1 FROM account_lock k WHERE k.account_id = t.account_id \
     AND k.deleted_at IS NULL AND t.booked_on <= k.up_to)";

/// Refuse a change to a payment in a locked period.
pub(crate) fn check(tx: &Transaction, txn_id: &str) -> R<()> {
    let up_to: Option<String> = tx
        .query_row(
            "SELECT k.up_to FROM txn t JOIN account_lock k ON k.account_id = t.account_id \
             AND k.deleted_at IS NULL AND t.booked_on <= k.up_to WHERE t.id = ?1",
            [txn_id],
            |r| r.get(0),
        )
        .optional()?;
    match up_to {
        Some(d) => Err(rejected(format!(
            "this payment is in a checked and locked period (up to {d}); unlock the account first"
        ))),
        None => Ok(()),
    }
}

/// The ledger balance of an account at the end of a day: the same lines and
/// opening rule as the Accounts balance (derive.rs, d_balance).
pub fn balance_at(conn: &Connection, account_id: &str, day: &str) -> crate::Result<i64> {
    Ok(conn.query_row(
        "SELECT coalesce(a.opening_minor, 0) + coalesce((SELECT sum(t.amount_minor) FROM txn t \
           WHERE t.account_id = a.id AND t.deleted_at IS NULL AND t.merged_into IS NULL \
           AND t.status IN ('settled', 'pending') AND t.booked_on > a.opening_date \
           AND t.booked_on <= ?2), 0) FROM account a WHERE a.id = ?1",
        params![account_id, day],
        |r| r.get(0),
    )?)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reconcile {
    pub account_id: String,
    pub up_to: String,
    /// The balance the bank shows at the end of `up_to`.
    pub balance_minor: i64,
}

/// `account.reconcile`.
pub fn reconcile(tx: &Transaction, a: &Reconcile) -> R<Value> {
    let day = Date::parse(&a.up_to).ok_or_else(|| rejected("up_to: use YYYY-MM-DD"))?;
    let live: bool = tx.query_row(
        "SELECT count(*) > 0 FROM account WHERE id = ?1 AND deleted_at IS NULL",
        [&a.account_id],
        |r| r.get(0),
    )?;
    if !live {
        return Err(rejected("no such account"));
    }
    let ours = balance_at(tx, &a.account_id, &day.to_string())?;
    if ours != a.balance_minor {
        let gap = a.balance_minor - ours;
        return Err(rejected(format!(
            "Pennywise has {} at the end of {day}, {} {} than the bank; find the difference first",
            pennywise_core::money::format_inr(ours),
            pennywise_core::money::format_inr(gap.abs()),
            if gap > 0 { "less" } else { "more" }
        )));
    }
    tx.execute(
        &format!("UPDATE account_lock SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE account_id = ?1 AND deleted_at IS NULL"),
        [&a.account_id],
    )?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO account_lock (id, account_id, up_to, balance_minor, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, a.account_id, day.to_string(), a.balance_minor],
    )?;
    Ok(json!({ "id": id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unlock {
    pub account_id: String,
}

/// `account.unlock`.
pub fn unlock(tx: &Transaction, a: &Unlock) -> R<Value> {
    let n = tx.execute(
        &format!("UPDATE account_lock SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE account_id = ?1 AND deleted_at IS NULL"),
        [&a.account_id],
    )?;
    if n == 0 {
        return Err(rejected("this account is not locked"));
    }
    Ok(json!({ "account_id": a.account_id }))
}

#[derive(Debug, Serialize)]
pub struct LockView {
    pub up_to: String,
    pub balance_minor: i64,
    /// The ledger's balance at `up_to` now (differs when a bank line arrived
    /// later inside the locked period).
    pub now_minor: i64,
    pub at: String,
}

pub fn of_account(conn: &Connection, account_id: &str) -> crate::Result<Option<LockView>> {
    let row: Option<(String, i64, String)> = conn
        .query_row(
            "SELECT up_to, balance_minor, created_at FROM account_lock WHERE account_id = ?1 AND deleted_at IS NULL",
            [account_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((up_to, balance_minor, at)) = row else {
        return Ok(None);
    };
    let now_minor = balance_at(conn, account_id, &up_to)?;
    Ok(Some(LockView {
        up_to,
        balance_minor,
        now_minor,
        at,
    }))
}
