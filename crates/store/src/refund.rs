//! Refunds and duplicate flags (build step 6, `docs/FEATURES.md`).
//!
//! **Refunds.** A linked refund counts as a refund of its purchase's category,
//! so the purchase counts only what was not refunded; it is never income.
//! [`scan`] records suggestions only (there are no payee keys yet); the user
//! confirms or rejects them. The user can also mark a purchase as waiting for
//! a refund (`pending`).
//!
//! **Duplicates.** A payment is a likely copy of another when both are in the
//! same account with the same amount and text, at most 2 days apart, and the
//! bank showed the same balance after both: a real second payment changes the
//! balance. The user says "not a duplicate" or hides the copy (status void);
//! a bank line is never deleted.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::Date;
use pennywise_core::{fuel, refund as core};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

/// How far back a scan looks for purchases, in days before the newest payment.
const SCAN_DAYS: i64 = 120;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub refund_txn_id: String,
    pub purchase_txn_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkId {
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Purchase {
    pub purchase_txn_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TxnId {
    pub id: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Scan {}

fn load(tx: &Transaction, sql: &str, since: &str) -> R<Vec<core::Tx>> {
    let mut st = tx.prepare(sql)?;
    let rows = st
        .query_map([since], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, day, amount_minor, text, refunded_minor)| {
            Date::parse(&day).map(|day| core::Tx {
                id,
                day,
                amount_minor,
                text,
                refunded_minor,
            })
        })
        .collect())
}

/// The petrol returns of the card that have a petrol payment and are not matched
/// with it yet (see `core::fuel`). An import looks at the last months and at money
/// that the user has not sorted; `all` looks at everything, for the user's button.
pub fn fuel_returns(conn: &Connection, since: &str, all: bool) -> crate::Result<Vec<fuel::Found>> {
    let sql = "SELECT t.id, t.account_id, t.booked_on, t.amount_minor, t.text FROM txn t \
         LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status IN ('settled', 'pending') \
         AND LOCKFREE AND t.amount_minor > 0 AND t.booked_on >= ?1 AND u.flow IS NULL \
         AND (?2 OR u.category_id IS NULL) \
         AND NOT EXISTS (SELECT 1 FROM txn_alloc x WHERE x.txn_id = t.id AND x.deleted_at IS NULL) \
         AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE l.deleted_at IS NULL AND l.state <> 'rejected' \
              AND (l.out_txn_id = t.id OR l.in_txn_id = t.id)) \
         AND NOT EXISTS (SELECT 1 FROM refund_link f WHERE f.refund_txn_id = t.id \
              AND ((f.deleted_at IS NULL AND NOT (?2 AND f.state = 'suggested')) \
                   OR (NOT ?2 AND f.deleted_at IS NOT NULL AND f.state = 'linked')))"
        .replace("LOCKFREE", crate::lock::NOT_LOCKED);
    let backs: Vec<fuel::Back> = conn
        .prepare_cached(&sql)?
        .query_map(params![since, all], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|r| fuel::says_return(&r.4))
        .filter_map(|(id, account, day, amount_minor, _)| {
            Date::parse(&day).map(|day| fuel::Back {
                id,
                account,
                day,
                amount_minor,
            })
        })
        .collect();
    let Some(first) = backs
        .iter()
        .map(|b| b.day)
        .min()
        .and_then(|d| d.add_days(-fuel::RETURN_DAYS))
    else {
        return Ok(Vec::new());
    };
    let sql = format!(
        "SELECT t.id, t.account_id, t.booked_on, t.amount_minor, \
         t.text || ' ' || coalesce((SELECT p.name FROM payee p WHERE p.id = d.payee_id), ''), \
         coalesce(c.key = 'transport.fuel' OR lower(c.name) LIKE '%petrol%' OR lower(c.name) LIKE '%fuel%', 0) \
          OR EXISTS (SELECT 1 FROM bill b WHERE b.txn_id = t.id AND b.link_state = 'linked' AND b.deleted_at IS NULL \
              AND (json_extract(b.details, '$.kind') = 'petrol' OR json_type(b.details, '$.fuel') = 'object')), \
         (SELECT b.total_minor FROM bill b WHERE b.txn_id = t.id AND b.link_state = 'linked' AND b.deleted_at IS NULL \
              AND json_type(b.details, '$.fuel') = 'object' AND b.total_minor > 0 ORDER BY b.created_at, b.id LIMIT 1), \
         {}, \
         EXISTS (SELECT 1 FROM refund_link f WHERE f.deleted_at IS NULL AND f.purchase_txn_id = t.id \
              AND f.refund_txn_id IS NOT NULL AND f.state = 'suggested' AND NOT ?2) \
         FROM txn t LEFT JOIN d_txn d ON d.txn_id = t.id \
          AND d.line_no = (SELECT min(x.line_no) FROM d_txn x WHERE x.txn_id = t.id) \
         LEFT JOIN category c ON c.id = d.category_id \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status IN ('settled', 'pending') \
         AND {} AND t.amount_minor < 0 AND t.booked_on >= ?1 \
         AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE l.deleted_at IS NULL AND l.state = 'linked' \
              AND l.out_txn_id = t.id) \
         AND NOT EXISTS (SELECT 1 FROM refund_link f WHERE f.deleted_at IS NULL AND f.purchase_txn_id = t.id \
              AND f.refund_txn_id IS NOT NULL AND f.state = 'linked')",
        crate::vehicle::OF_TXN,
        crate::lock::NOT_LOCKED
    );
    let paid: Vec<fuel::Paid> = conn
        .prepare_cached(&sql)?
        .query_map(params![first.to_string(), all], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, bool>(5)?,
                r.get::<_, Option<i64>>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, bool>(8)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|p| !fuel::says_surcharge(&p.4))
        .filter_map(
            |(id, account, day, amount, words, known, bill_minor, vehicle, asked)| {
                Some(fuel::Paid {
                    id,
                    account,
                    day: Date::parse(&day)?,
                    paid_minor: -amount,
                    bill_minor,
                    fuel: known || fuel::sells(&words),
                    vehicle,
                    asked,
                })
            },
        )
        .collect();
    Ok(fuel::returns(&backs, &paid))
}

fn put_fuel(tx: &Transaction, f: &fuel::Found, state: &str, source: &str) -> R<()> {
    tx.execute(
        &format!(
            "INSERT INTO refund_link (id, purchase_txn_id, refund_txn_id, certainty, state, source, \
             created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, {NOW_SQL}, {NOW_SQL})"
        ),
        params![new_id(), f.paid_id, f.back_id, if f.sure { 3 } else { 1 }, state, source],
    )?;
    Ok(())
}

/// `refund.fuel`: the user wants every petrol return in its petrol payment, old
/// ones and ones with a category of their own too. That category goes, since the
/// money counts with the petrol now. Only sure matches; one undo takes all back.
pub fn match_fuel(tx: &Transaction, _: &Scan) -> R<Value> {
    let found = fuel_returns(tx, "", true)?;
    let mut linked = 0;
    for f in found.iter().filter(|f| f.sure) {
        tx.execute(
            &format!(
                "UPDATE refund_link SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
                 WHERE refund_txn_id = ?1 AND deleted_at IS NULL"
            ),
            [&f.back_id],
        )?;
        tx.execute(
            &format!(
                "UPDATE txn_user SET category_id = NULL, updated_at = {NOW_SQL} \
                 WHERE txn_id = ?1 AND category_id IS NOT NULL"
            ),
            [&f.back_id],
        )?;
        put_fuel(tx, f, "linked", "user")?;
        linked += 1;
    }
    if linked == 0 {
        return Err(rejected("every petrol return is in its payment already"));
    }
    Ok(json!({ "linked": linked }))
}

/// `refund.scan` (also run after every import): put petrol returns in their
/// payment, and suggest other refunds.
pub fn scan(tx: &Transaction) -> R<Value> {
    let newest: Option<String> = tx.query_row(
        "SELECT max(booked_on) FROM txn WHERE deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let Some(since) = newest
        .as_deref()
        .and_then(Date::parse)
        .and_then(|d| d.add_days(-SCAN_DAYS))
    else {
        return Ok(json!({ "suggested": 0 }));
    };
    let since = since.to_string();
    for f in fuel_returns(tx, &since, false)? {
        put_fuel(tx, &f, if f.sure { "linked" } else { "suggested" }, "auto")?;
    }
    // Money in nobody decided about: no category or flow from the user, not a
    // transfer, not already a refund.
    let refunds = load(
        tx,
        "SELECT t.id, t.booked_on, t.amount_minor, t.text, 0 FROM txn t \
         LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status IN ('settled', 'pending') \
         AND LOCKFREE AND t.amount_minor > 0 AND t.booked_on >= ?1 AND u.category_id IS NULL AND u.flow IS NULL \
         AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE l.deleted_at IS NULL AND l.state <> 'rejected' \
              AND (l.out_txn_id = t.id OR l.in_txn_id = t.id)) \
         AND NOT EXISTS (SELECT 1 FROM refund_link f WHERE f.deleted_at IS NULL AND f.refund_txn_id = t.id) \
         ORDER BY t.booked_on, t.id".replace("LOCKFREE", crate::lock::NOT_LOCKED).as_str(),
        &since,
    )?;
    if refunds.is_empty() {
        return Ok(json!({ "suggested": 0 }));
    }
    // Purchases: money out that is not a transfer, with what was refunded so far.
    let purchases = load(
        tx,
        "SELECT t.id, t.booked_on, t.amount_minor, t.text, \
         coalesce((SELECT sum(r.amount_minor) FROM refund_link f JOIN txn r ON r.id = f.refund_txn_id \
                   WHERE f.purchase_txn_id = t.id AND f.deleted_at IS NULL AND f.state IN ('linked', 'suggested')), 0) \
         FROM txn t \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status IN ('settled', 'pending') \
         AND LOCKFREE AND t.amount_minor < 0 AND t.booked_on >= date(?1, '-60 days') \
         AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE l.deleted_at IS NULL AND l.state = 'linked' \
              AND l.out_txn_id = t.id) \
         ORDER BY t.booked_on, t.id".replace("LOCKFREE", crate::lock::NOT_LOCKED).as_str(),
        &since,
    )?;
    let mut suggested = 0;
    for f in core::detect(&refunds, &purchases) {
        suggested += 1;
        tx.execute(
            &format!(
                "INSERT INTO refund_link (id, purchase_txn_id, refund_txn_id, certainty, state, source, \
                 created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 'suggested', 'auto', {NOW_SQL}, {NOW_SQL})"
            ),
            params![new_id(), f.purchase_id, f.refund_id, f.certainty],
        )?;
    }
    Ok(json!({ "suggested": suggested }))
}

fn amount_of(tx: &Transaction, id: &str) -> R<i64> {
    tx.query_row(
        "SELECT amount_minor FROM txn WHERE id = ?1 AND deleted_at IS NULL \
         AND merged_into IS NULL AND status <> 'void'",
        [id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| rejected("that payment no longer exists"))
}

/// What linked refunds already gave back for a purchase, leaving out `skip`.
fn refunded(tx: &Transaction, purchase: &str, skip: Option<&str>) -> R<i64> {
    Ok(tx.query_row(
        "SELECT coalesce(sum(r.amount_minor), 0) FROM refund_link f JOIN txn r ON r.id = f.refund_txn_id \
         WHERE f.purchase_txn_id = ?1 AND f.deleted_at IS NULL AND f.state = 'linked' AND f.id IS NOT ?2",
        params![purchase, skip],
        |r| r.get(0),
    )?)
}

/// Linked refunds must not give back more than the purchase cost.
fn check_fits(tx: &Transaction, purchase: &str, refund: &str, skip: Option<&str>) -> R<()> {
    let p = amount_of(tx, purchase)?;
    let r = amount_of(tx, refund)?;
    if p >= 0 {
        return Err(rejected("a refund is for a payment that went out"));
    }
    if r <= 0 {
        return Err(rejected("a refund is money that came back in"));
    }
    if refunded(tx, purchase, skip)? + r > -p {
        return Err(rejected("refunds cannot be more than the purchase"));
    }
    Ok(())
}

/// The refund is settled: a waiting mark on the purchase is done.
fn close_pending(tx: &Transaction, purchase: &str) -> R<()> {
    tx.execute(
        &format!(
            "UPDATE refund_link SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
             WHERE purchase_txn_id = ?1 AND state = 'pending' AND deleted_at IS NULL"
        ),
        [purchase],
    )?;
    Ok(())
}

/// A refund is not a transfer: drop the money in's live transfer link.
fn clear_transfer(tx: &Transaction, refund: &str) -> R<()> {
    tx.execute(
        &format!(
            "UPDATE transfer_link SET state = 'rejected', source = 'user', updated_at = {NOW_SQL} \
             WHERE deleted_at IS NULL AND state <> 'rejected' AND (out_txn_id = ?1 OR in_txn_id = ?1)"
        ),
        [refund],
    )?;
    Ok(())
}

/// `refund.link`: the user says this money in refunds that purchase.
pub fn link(tx: &Transaction, a: &Link) -> R<Value> {
    crate::lock::check(tx, &a.purchase_txn_id)?;
    crate::lock::check(tx, &a.refund_txn_id)?;
    check_fits(tx, &a.purchase_txn_id, &a.refund_txn_id, None)?;
    tx.execute(
        &format!(
            "UPDATE refund_link SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
             WHERE refund_txn_id = ?1 AND deleted_at IS NULL"
        ),
        [&a.refund_txn_id],
    )?;
    clear_transfer(tx, &a.refund_txn_id)?;
    close_pending(tx, &a.purchase_txn_id)?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO refund_link (id, purchase_txn_id, refund_txn_id, certainty, state, source, \
             created_at, updated_at) VALUES (?1, ?2, ?3, 3, 'linked', 'user', {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, a.purchase_txn_id, a.refund_txn_id],
    )?;
    Ok(json!({ "id": id }))
}

fn live(tx: &Transaction, id: &str) -> R<(String, Option<String>, String)> {
    tx.query_row(
        "SELECT purchase_txn_id, refund_txn_id, state FROM refund_link WHERE id = ?1 AND deleted_at IS NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()?
    .ok_or_else(|| rejected("that refund no longer exists"))
}

/// `refund.confirm`: a suggestion is right.
pub fn confirm(tx: &Transaction, a: &LinkId) -> R<Value> {
    let (purchase, refund, state) = live(tx, &a.id)?;
    let Some(refund) = refund else {
        return Err(rejected("no refund has come for this purchase yet"));
    };
    if state != "linked" {
        check_fits(tx, &purchase, &refund, Some(&a.id))?;
        one_petrol_return(tx, &purchase, &refund)?;
        clear_transfer(tx, &refund)?;
        close_pending(tx, &purchase)?;
        tx.execute(
            &format!(
                "UPDATE refund_link SET state = 'linked', source = 'user', certainty = 3, updated_at = {NOW_SQL} \
                 WHERE id = ?1"
            ),
            [&a.id],
        )?;
    }
    Ok(json!({ "id": a.id }))
}

/// A petrol payment gets its 1% back once.
fn one_petrol_return(tx: &Transaction, purchase: &str, refund: &str) -> R<()> {
    let text = |id: &str| -> R<String> {
        Ok(tx.query_row("SELECT text FROM txn WHERE id = ?1", [id], |r| r.get(0))?)
    };
    if !fuel::says_return(&text(refund)?) {
        return Ok(());
    }
    let there: Vec<String> = tx
        .prepare(
            "SELECT t.text FROM refund_link f JOIN txn t ON t.id = f.refund_txn_id \
             WHERE f.purchase_txn_id = ?1 AND f.deleted_at IS NULL AND f.state = 'linked'",
        )?
        .query_map([purchase], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if there.iter().any(|t| fuel::says_return(t)) {
        return Err(rejected("this petrol payment has its return already"));
    }
    Ok(())
}

/// `refund.reject`: not a refund of that purchase (or, for a waiting mark, no
/// refund is expected any more). A rejected suggestion is not made again.
pub fn reject(tx: &Transaction, a: &LinkId) -> R<Value> {
    let (_, refund, _) = live(tx, &a.id)?;
    let sql = if refund.is_some() {
        format!(
            "UPDATE refund_link SET state = 'rejected', source = 'user', updated_at = {NOW_SQL} WHERE id = ?1"
        )
    } else {
        format!(
            "UPDATE refund_link SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1"
        )
    };
    tx.execute(&sql, [&a.id])?;
    Ok(json!({ "id": a.id }))
}

/// `refund.restore`: forget the user's "not a refund" on this money in, so the
/// next scan may suggest a purchase for it again.
pub fn restore(tx: &Transaction, a: &TxnId) -> R<Value> {
    let n = tx.execute(
        &format!(
            "UPDATE refund_link SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
             WHERE refund_txn_id = ?1 AND state = 'rejected' AND deleted_at IS NULL"
        ),
        [&a.id],
    )?;
    if n == 0 {
        return Err(rejected("this payment is not marked as not a refund"));
    }
    Ok(json!({ "id": a.id }))
}

/// `refund.expect`: the user waits for money back for this purchase.
pub fn expect(tx: &Transaction, a: &Purchase) -> R<Value> {
    let p = amount_of(tx, &a.purchase_txn_id)?;
    if p >= 0 {
        return Err(rejected("a refund is for a payment that went out"));
    }
    if refunded(tx, &a.purchase_txn_id, None)? >= -p {
        return Err(rejected("this purchase was already refunded in full"));
    }
    let open: bool = tx.query_row(
        "SELECT count(*) > 0 FROM refund_link WHERE purchase_txn_id = ?1 AND state = 'pending' AND deleted_at IS NULL",
        [&a.purchase_txn_id],
        |r| r.get(0),
    )?;
    if open {
        return Err(rejected("this purchase already waits for a refund"));
    }
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO refund_link (id, purchase_txn_id, refund_txn_id, certainty, state, source, \
             created_at, updated_at) VALUES (?1, ?2, NULL, 3, 'pending', 'user', {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, a.purchase_txn_id],
    )?;
    Ok(json!({ "id": id }))
}

// ------------------------------------------------------------------ duplicates

/// The live payments `id` is likely a copy of (or that are copies of it).
const COPIES_SQL: &str = "SELECT t2.id FROM txn t1 \
     JOIN txn t2 ON t2.account_id = t1.account_id AND t2.amount_minor = t1.amount_minor \
          AND t2.text = t1.text AND t2.id <> t1.id \
          AND abs(julianday(t2.booked_on) - julianday(t1.booked_on)) <= 2 \
     WHERE t1.id = ?1 AND t2.deleted_at IS NULL AND t2.merged_into IS NULL AND t2.status <> 'void' \
     AND (EXISTS (SELECT 1 FROM observation o1 JOIN observation o2 ON o2.balance_minor = o1.balance_minor \
          WHERE o1.txn_id = t1.id AND o2.txn_id = t2.id AND o1.balance_minor IS NOT NULL \
          AND o1.deleted_at IS NULL AND o2.deleted_at IS NULL) \
      OR (t2.booked_on = t1.booked_on AND t1.origin = 'import' AND t2.origin = 'import' \
          AND EXISTS (SELECT 1 FROM connector_account c WHERE c.account_id = t1.account_id AND c.deleted_at IS NULL AND c.ext_ref LIKE 'icici:card:%') \
          AND EXISTS (SELECT 1 FROM observation o1 JOIN observation o2 ON o2.run_id = o1.run_id \
          WHERE o1.txn_id = t1.id AND o2.txn_id = t2.id AND o1.deleted_at IS NULL AND o2.deleted_at IS NULL)))";

/// What one read listed for an ICICI card: how often each day, amount and text.
pub type Listed = std::collections::BTreeMap<(String, i64, String), usize>;

/// An older reader took one ICICI card payment from two places on the page and
/// saved it twice. A read that lists it less often than it is saved is the
/// proof: the rest is hidden (void, can be restored). Left alone: the first day
/// of the read (it may be cut), a day of which the read misses another payment,
/// payments the user called real, and copies that both have the user's work.
pub fn hide_unlisted(tx: &Transaction, account_id: &str, listed: &Listed) -> R<i64> {
    let Some(first) = listed.keys().map(|k| k.0.clone()).min() else {
        return Ok(0);
    };
    let mut saved: std::collections::BTreeMap<(String, i64, String), Vec<(String, bool)>> =
        Default::default();
    {
        let mut st = tx.prepare(
            "SELECT t.booked_on, t.amount_minor, t.text, t.id, coalesce(u.dup_ok, 0) FROM txn t \
             LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
             WHERE t.account_id = ?1 AND t.origin = 'import' AND t.status <> 'void' \
             AND t.deleted_at IS NULL AND t.merged_into IS NULL AND t.booked_on > ?2 ORDER BY t.id",
        )?;
        let mut q = st.query(params![account_id, first])?;
        while let Some(r) = q.next()? {
            saved
                .entry((r.get(0)?, r.get(1)?, r.get(2)?))
                .or_default()
                .push((r.get(3)?, r.get(4)?));
        }
    }
    let mut hidden = 0;
    for (key, rows) in &saved {
        let Some(&n) = listed.get(key) else { continue };
        let whole_day = saved.keys().all(|k| k.0 != key.0 || listed.contains_key(k));
        if rows.len() <= n || !whole_day || rows.iter().any(|r| r.1) {
            continue;
        }
        let mut spare = Vec::new();
        for (id, _) in rows.iter().rev() {
            // Newest first: the older one stays when neither has work.
            if !has_work(tx, id)? && !is_move(tx, id)? && !copies(tx, id)?.is_empty() {
                spare.push(id);
            }
        }
        for id in spare.into_iter().take(rows.len() - n) {
            hide(tx, id)?;
            hidden += 1;
        }
    }
    Ok(hidden)
}

/// `COPIES_SQL` for the row `t` of an outer query.
pub fn copies_of_t_sql() -> String {
    COPIES_SQL.replace("t1.id = ?1", "t1.id = t.id")
}

pub fn copies(conn: &Connection, id: &str) -> crate::Result<Vec<String>> {
    let mut st = conn.prepare_cached(COPIES_SQL)?;
    Ok(st
        .query_map([id], |r| r.get(0))?
        .collect::<Result<Vec<String>, _>>()?)
}

/// `txn.not_duplicate`: the payment and its look-alikes are all real.
pub fn not_duplicate(tx: &Transaction, a: &TxnId) -> R<Value> {
    let others = copies(tx, &a.id)?;
    if others.is_empty() {
        return Err(rejected("this payment is not marked as a possible copy"));
    }
    for id in std::iter::once(&a.id).chain(others.iter()) {
        crate::ledger::ensure_user(tx, id)?;
        tx.execute(
            &format!("UPDATE txn_user SET dup_ok = 1, updated_at = {NOW_SQL} WHERE txn_id = ?1"),
            [id],
        )?;
    }
    Ok(json!({ "id": a.id }))
}

/// `txn.hide_duplicate`: hide this copy (status void). Only a flagged copy.
pub fn hide_duplicate(tx: &Transaction, a: &TxnId) -> R<Value> {
    if copies(tx, &a.id)?.is_empty() {
        return Err(rejected("only a possible copy can be hidden"));
    }
    hide(tx, &a.id)?;
    Ok(json!({ "id": a.id }))
}

/// Hide a copy. An old one is in the opening balance too, so that moves with it.
fn hide(tx: &Transaction, id: &str) -> R<()> {
    tx.execute(
        &format!("UPDATE txn SET status = 'void', updated_at = {NOW_SQL} WHERE id = ?1"),
        [id],
    )?;
    let (account, moved) = tx.query_row(
        "SELECT account_id, booked_on, amount_minor FROM txn WHERE id = ?1",
        [id],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                crate::opening::Moved {
                    txn_id: id.into(),
                    booked_on: r.get(1)?,
                    amount_minor: r.get(2)?,
                },
            ))
        },
    )?;
    crate::opening::hold(tx, &account, &[moved], false)
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct MergeCopies {
    /// With `drop`: the user's pick for one pair (keep this copy, hide that one).
    #[serde(default)]
    pub keep: Option<String>,
    #[serde(default)]
    pub drop: Option<String>,
}

/// The user's own work on a payment: a category or note set by hand, a
/// split, a bill, a refund link, a trip, a vehicle. The copy with it is the one kept.
fn has_work(tx: &Transaction, id: &str) -> R<bool> {
    Ok(tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM txn_user WHERE txn_id = ?1 \
            AND (category_id IS NOT NULL OR coalesce(note, '') <> '')) \
         OR EXISTS (SELECT 1 FROM split WHERE txn_id = ?1 AND deleted_at IS NULL) \
         OR EXISTS (SELECT 1 FROM bill WHERE txn_id = ?1 AND deleted_at IS NULL) \
         OR EXISTS (SELECT 1 FROM refund_link WHERE (purchase_txn_id = ?1 OR refund_txn_id = ?1) \
            AND deleted_at IS NULL) \
         OR EXISTS (SELECT 1 FROM trip_member WHERE txn_id = ?1 AND deleted_at IS NULL) \
         OR EXISTS (SELECT 1 FROM txn_vehicle WHERE txn_id = ?1 AND deleted_at IS NULL)",
        [id],
        |r| r.get(0),
    )?)
}

/// A linked transfer with both sides here.
fn is_move(tx: &Transaction, id: &str) -> R<bool> {
    Ok(tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM transfer_link WHERE deleted_at IS NULL AND state = 'linked' \
         AND in_txn_id IS NOT NULL AND (out_txn_id = ?1 OR in_txn_id = ?1))",
        [id],
        |r| r.get(0),
    )?)
}

/// A note, split, bill or refund link: work that hiding the payment would lose.
fn has_more_than_category(tx: &Transaction, id: &str) -> R<bool> {
    Ok(tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM txn_user WHERE txn_id = ?1 AND coalesce(note, '') <> '') \
         OR EXISTS (SELECT 1 FROM split WHERE txn_id = ?1 AND deleted_at IS NULL) \
         OR EXISTS (SELECT 1 FROM bill WHERE txn_id = ?1 AND deleted_at IS NULL) \
         OR EXISTS (SELECT 1 FROM refund_link WHERE (purchase_txn_id = ?1 OR refund_txn_id = ?1) \
            AND deleted_at IS NULL) \
         OR EXISTS (SELECT 1 FROM txn_vehicle WHERE txn_id = ?1 AND deleted_at IS NULL)",
        [id],
        |r| r.get(0),
    )?)
}

/// After a fetch: hides only copies the bank's own running balance proves.
pub fn merge_proven(tx: &Transaction) -> R<i64> {
    let r = merge(tx, &MergeCopies::default(), Opts::PROVEN)?;
    // The same payment from an old copy and a later read, worded differently.
    let t = merge(tx, &MergeCopies::default(), Opts::TWINS)?;
    Ok(r["hidden"].as_i64().unwrap_or(0) + t["hidden"].as_i64().unwrap_or(0))
}

/// The pairs `merge_proven` would hide now, written nowhere.
pub fn twin_plan(tx: &Transaction) -> R<Value> {
    merge(
        tx,
        &MergeCopies::default(),
        Opts {
            proven: false,
            twins_only: true,
            dry: true,
            same_read: true,
        },
    )
}

#[derive(Clone, Copy)]
struct Opts {
    /// Only pairs the bank's running balance proves.
    proven: bool,
    /// Similar wording, the same day, and only one of the two has the user's work.
    twins_only: bool,
    /// Plan only: hide nothing.
    dry: bool,
    /// Two lines of one read may be one payment worded twice (the user decides).
    same_read: bool,
}

impl Opts {
    const PROVEN: Opts = Opts {
        proven: true,
        twins_only: false,
        dry: false,
        same_read: false,
    };
    const TWINS: Opts = Opts {
        proven: false,
        twins_only: true,
        dry: false,
        same_read: false,
    };
    const MANUAL: Opts = Opts {
        proven: false,
        twins_only: false,
        dry: false,
        same_read: false,
    };
}

/// `txn.merge_copies`: one bank payment saved twice with two wordings (a
/// later read worded it differently).
pub fn merge_copies(tx: &Transaction, a: &MergeCopies) -> R<Value> {
    merge(tx, a, Opts::MANUAL)
}

/// Pairs: same account and amount, days within 3, and either the same running
/// balance after it (any text) or, when a balance is not known (not `proven`),
/// a similar but not equal text. Each has exactly one such twin. Never a pair
/// the bank listed in one and the same read (both are real), nor two UPI
/// references. A copy that is a sure transfer stays; then the copy with the
/// user's work; else the older one. The other is hidden (void, undoable).
/// Pairs where both have work are left.
fn merge(tx: &Transaction, a: &MergeCopies, mut o: Opts) -> R<Value> {
    let proven = o.proven;
    if a.keep.is_some() {
        o.same_read = true; // the user's own pick
    }
    type Row = (String, String, String, i64, String);
    let rows: Vec<Row> = tx
        .prepare(
            "SELECT id, account_id, booked_on, amount_minor, text FROM txn \
             WHERE deleted_at IS NULL AND merged_into IS NULL AND status <> 'void' AND origin = 'import' \
             ORDER BY account_id, amount_minor, booked_on, id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let day = |s: &str| pennywise_core::calendar::Date::parse(s);
    // Each payment's reads, and the balances they showed after it.
    let mut seen: std::collections::HashMap<String, Vec<(String, Option<i64>)>> =
        Default::default();
    {
        let mut st = tx.prepare(
            "SELECT txn_id, run_id, balance_minor FROM observation \
             WHERE txn_id IS NOT NULL AND deleted_at IS NULL",
        )?;
        let mut q = st.query([])?;
        while let Some(r) = q.next()? {
            seen.entry(r.get(0)?)
                .or_default()
                .push((r.get(1)?, r.get(2)?));
        }
    }
    let both_real: std::collections::HashSet<String> = tx
        .prepare("SELECT txn_id FROM txn_user WHERE dup_ok = 1 AND deleted_at IS NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let one_line = |a: &Row, b: &Row| -> bool {
        let (oa, ob) = (seen.get(&a.0), seen.get(&b.0));
        let pairs = || {
            oa.into_iter()
                .flatten()
                .flat_map(|x| ob.into_iter().flatten().map(move |y| (x, y)))
        };
        if (!o.same_read && pairs().any(|(x, y)| x.0 == y.0))
            || pennywise_core::matcher::other_ref(&a.4, &b.4)
            || (both_real.contains(&a.0) && both_real.contains(&b.0))
        {
            return false;
        }
        let mut known = pairs()
            .filter(|(x, y)| x.1.is_some() && y.1.is_some())
            .peekable();
        if known.peek().is_some() {
            return known.any(|(x, y)| x.1 == y.1);
        }
        !proven
            && pennywise_core::matcher::text_key(&b.4) != pennywise_core::matcher::text_key(&a.4)
            && pennywise_core::matcher::similar_text(&a.4, &b.4)
    };
    let twins = |i: usize| -> Vec<usize> {
        let a = &rows[i];
        rows.iter()
            .enumerate()
            .filter(|(j, b)| {
                *j != i
                    && b.1 == a.1
                    && b.3 == a.3
                    && match (day(&a.2), day(&b.2)) {
                        (Some(x), Some(y)) => x.days_until(y).abs() <= 3,
                        _ => false,
                    }
                    && one_line(a, b)
            })
            .map(|(j, _)| j)
            .collect()
    };
    let void = |id: &str| -> R<()> {
        if o.dry {
            return Ok(());
        }
        hide(tx, id)
    };
    // The user's pick for one pair.
    if let (Some(keep), Some(drop)) = (&a.keep, &a.drop) {
        let i = rows.iter().position(|r| &r.0 == keep);
        let j = rows.iter().position(|r| &r.0 == drop);
        match (i, j) {
            (Some(i), Some(j)) if twins(i).contains(&j) => {
                void(drop)?;
                return Ok(json!({ "hidden": 1, "left": [] }));
            }
            _ => return Err(rejected("these two payments are not copies of one payment")),
        }
    }
    let one = |r: &Row| -> R<Value> {
        let (cat, note, split, bill, acct): (Option<String>, Option<String>, bool, bool, Option<String>) = tx.query_row(
            "SELECT (SELECT c.name FROM txn_user u JOIN category c ON c.id = u.category_id WHERE u.txn_id = ?1), \
                    (SELECT note FROM txn_user WHERE txn_id = ?1), \
                    EXISTS (SELECT 1 FROM split WHERE txn_id = ?1 AND deleted_at IS NULL), \
                    EXISTS (SELECT 1 FROM bill WHERE txn_id = ?1 AND deleted_at IS NULL), \
                    (SELECT name FROM account WHERE id = ?2)",
            params![&r.0, &r.1],
            |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?, x.get(4)?)),
        )?;
        Ok(
            json!({ "id": r.0, "account_id": r.1, "day": r.2, "amount_minor": r.3, "text": r.4,
                   "category": cat, "account": acct, "note": note.filter(|n| !n.is_empty()), "split": split, "bill": bill }),
        )
    };
    let mut hidden = 0;
    let mut why_not: Vec<Value> = Vec::new();
    if o.dry {
        for i in 0..rows.len() {
            for j in i + 1..rows.len() {
                let (a, b) = (&rows[i], &rows[j]);
                let near = match (day(&a.2), day(&b.2)) {
                    (Some(x), Some(y)) => x.days_until(y).abs() <= 3,
                    _ => false,
                };
                if a.1 == b.1
                    && a.3 == b.3
                    && near
                    && pennywise_core::matcher::similar_text(&a.4, &b.4)
                    && pennywise_core::matcher::text_key(&a.4)
                        != pennywise_core::matcher::text_key(&b.4)
                    && !one_line(&rows[i], &rows[j])
                {
                    let runs = |r: &Row| {
                        seen.get(&r.0)
                            .map(|v| v.iter().map(|x| (x.0.clone(), x.1)).collect::<Vec<_>>())
                    };
                    why_not.push(
                        json!({ "a": one(a)?, "b": one(b)?, "runs_a": runs(a), "runs_b": runs(b) }),
                    );
                }
            }
        }
    }
    let mut left: Vec<Value> = Vec::new();
    let mut plan: Vec<Value> = Vec::new();
    let mut unsure: Vec<Value> = Vec::new();
    let mut done = std::collections::BTreeSet::new();
    for i in 0..rows.len() {
        if done.contains(&i) {
            continue;
        }
        let t = twins(i);
        if o.dry && !t.is_empty() && (t.len() > 1 || twins(t[0]) != vec![i]) {
            unsure.push(json!({ "why": "more than one twin", "row": one(&rows[i])?,
                "twins": t.iter().map(|k| one(&rows[*k])).collect::<R<Vec<_>>>()? }));
        }
        let [j] = t.as_slice() else { continue };
        if twins(*j) != vec![i] {
            continue;
        }
        done.insert(i);
        done.insert(*j);
        let (a, b) = (&rows[i].0, &rows[*j].0);
        let (wa, wb) = (has_work(tx, a)?, has_work(tx, b)?);
        // Automatic: only a note, split, bill or refund link counts as work. A
        // category alone may come from a rule or a bulk fill.
        let (wa, wb) = if o.twins_only {
            (
                has_more_than_category(tx, a)?,
                has_more_than_category(tx, b)?,
            )
        } else {
            (wa, wb)
        };
        if o.twins_only && (wa == wb || rows[i].2 != rows[*j].2) {
            if o.dry {
                unsure.push(json!({ "why": if wa == wb { "both or neither have work" } else { "days differ" },
                    "row": one(&rows[i])?, "twins": [one(&rows[*j])?] }));
            }
            continue;
        }
        // A category alone does not outweigh a sure transfer ("Electricity" on
        // a card bill): the payment is one, and it only moved money.
        let (ma, mb) = (is_move(tx, a)?, is_move(tx, b)?);
        if ma != mb && !has_more_than_category(tx, if ma { b } else { a })? {
            void(if ma { b } else { a })?;
            hidden += 1;
            continue;
        }
        let drop = match (wa, wb) {
            (true, true) => {
                left.push(json!({ "a": one(&rows[i])?, "b": one(&rows[*j])? }));
                continue;
            }
            (true, false) => b,
            (false, true) => a,
            (false, false) => std::cmp::max(a, b), // ids are time-ordered: keep the older
        };
        let (ka, kb) = if drop == a { (*j, i) } else { (i, *j) };
        let same_read = seen.get(&rows[ka].0).is_some_and(|x| {
            seen.get(&rows[kb].0)
                .is_some_and(|y| x.iter().any(|p| y.iter().any(|q| p.0 == q.0)))
        });
        plan.push(
            json!({ "keep": one(&rows[ka])?, "drop": one(&rows[kb])?, "same_read": same_read }),
        );
        void(drop)?;
        hidden += 1;
    }
    Ok(
        json!({ "hidden": hidden, "left": left, "plan": plan, "unsure": unsure, "why_not": why_not }),
    )
}

// ------------------------------------------------------------------ views

#[derive(Debug, Serialize)]
pub struct RefundLine {
    pub id: String,
    pub state: String,
    pub certainty: i64,
    /// The other payment: the purchase (on a refund) or the refund (on a purchase).
    pub txn_id: Option<String>,
    pub booked_on: Option<String>,
    pub amount_minor: Option<i64>,
    pub text: Option<String>,
}

/// A payment's refund side, for the payment sheet.
#[derive(Debug, Serialize)]
pub struct RefundView {
    /// On money in: the purchase it refunds (linked or suggested).
    pub refund_of: Option<RefundLine>,
    /// On a purchase: its refunds (linked and suggested) and a waiting mark.
    pub refunds: Vec<RefundLine>,
    pub refunded_minor: i64,
    /// none, partial or full.
    pub refunded: String,
    /// Payments this one is likely a copy of.
    pub copies: Vec<String>,
}

pub fn of_txn(conn: &Connection, id: &str, amount: i64, dup_ok: bool) -> crate::Result<RefundView> {
    let line = |r: &rusqlite::Row| -> rusqlite::Result<RefundLine> {
        Ok(RefundLine {
            id: r.get(0)?,
            state: r.get(1)?,
            certainty: r.get(2)?,
            txn_id: r.get(3)?,
            booked_on: r.get(4)?,
            amount_minor: r.get(5)?,
            text: r.get(6)?,
        })
    };
    let refund_of = conn
        .query_row(
            "SELECT f.id, f.state, f.certainty, p.id, p.booked_on, p.amount_minor, p.text \
             FROM refund_link f JOIN txn p ON p.id = f.purchase_txn_id \
             WHERE f.refund_txn_id = ?1 AND f.deleted_at IS NULL AND f.state IN ('linked', 'suggested')",
            [id],
            line,
        )
        .optional()?;
    let mut st = conn.prepare_cached(
        "SELECT f.id, f.state, f.certainty, r.id, r.booked_on, r.amount_minor, r.text \
         FROM refund_link f LEFT JOIN txn r ON r.id = f.refund_txn_id \
         WHERE f.purchase_txn_id = ?1 AND f.deleted_at IS NULL AND f.state IN ('linked', 'suggested', 'pending') \
         ORDER BY f.state = 'pending', r.booked_on",
    )?;
    let refunds = st.query_map([id], line)?.collect::<Result<Vec<_>, _>>()?;
    let refunded_minor: i64 = refunds
        .iter()
        .filter(|r| r.state == "linked")
        .filter_map(|r| r.amount_minor)
        .sum();
    let refunded = if refunded_minor == 0 {
        "none"
    } else if amount < 0 && refunded_minor >= -amount {
        "full"
    } else {
        "partial"
    }
    .to_string();
    Ok(RefundView {
        refund_of,
        refunds,
        refunded_minor,
        refunded,
        copies: if dup_ok {
            Vec::new()
        } else {
            copies(conn, id)?
        },
    })
}

/// Refund suggestions and possible copies that wait for the user.
pub fn open_counts(conn: &Connection) -> crate::Result<(i64, i64)> {
    let refunds: i64 = conn.query_row(
        "SELECT count(*) FROM refund_link WHERE deleted_at IS NULL AND state = 'suggested'",
        [],
        |r| r.get(0),
    )?;
    let dups: i64 = conn.query_row(
        &format!(
            "SELECT count(*) FROM txn t LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
             WHERE t.deleted_at IS NULL AND t.status <> 'void' AND coalesce(u.dup_ok, 0) = 0 \
             AND EXISTS ({})",
            copies_of_t_sql()
        ),
        [],
        |r| r.get(0),
    )?;
    Ok((refunds, dups))
}
