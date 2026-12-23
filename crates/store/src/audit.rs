//! The balance audit of one account: the ledger against the bank, day by day.
//! Read only. The rule itself is in `pennywise_core::balance`.

use pennywise_core::balance;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

pub fn account_audit(conn: &Connection, account_id: &str) -> crate::Result<Option<Value>> {
    let acc: Option<(String, String, String, i64, String, Option<String>)> = conn
        .query_row(
            "SELECT name, kind, tracking, opening_minor, opening_date, last4 FROM account \
             WHERE id = ?1 AND deleted_at IS NULL",
            [account_id],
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
        .optional()?;
    let Some((name, kind, _tracking, opening, opening_date, last4)) = acc else {
        return Ok(None);
    };
    let mut st = conn.prepare(
        "SELECT booked_on, sum(amount_minor) FROM d_txn WHERE account_id = ?1 AND booked_on > ?2 \
         GROUP BY booked_on ORDER BY booked_on",
    )?;
    let daily: Vec<(String, i64)> = st
        .query_map(params![account_id, opening_date], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<Result<_, _>>()?;
    // The bank's balance after the last line of each day, from the newest read that has the day.
    let mut st = conn.prepare(
        "SELECT o.posted_on, o.balance_minor FROM observation o JOIN import_run r ON r.id = o.run_id \
         WHERE o.account_id = ?1 AND o.balance_minor IS NOT NULL AND o.deleted_at IS NULL \
         ORDER BY o.posted_on, r.started_at, o.ordinal",
    )?;
    let mut bank: Vec<(String, i64)> = Vec::new();
    for row in st.query_map([account_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })? {
        let (d, b) = row?;
        match bank.last_mut() {
            Some(last) if last.0 == d => last.1 = b,
            _ => bank.push((d, b)),
        }
    }
    let diffs = balance::day_diffs(opening, &opening_date, &daily, &bank);
    let changes = balance::change_points(&diffs);
    let mut moves = Vec::new();
    for (d, change) in changes.iter().take(40) {
        let mut st = conn.prepare(
            "SELECT t.amount_minor, t.text, t.status, t.origin, \
             EXISTS (SELECT 1 FROM d_txn x WHERE x.txn_id = t.id) \
             FROM txn t WHERE t.account_id = ?1 AND t.booked_on = ?2 AND t.deleted_at IS NULL ORDER BY t.created_at",
        )?;
        let payments: Vec<Value> = st
            .query_map(params![account_id, d.day], |r| {
                Ok(
                    json!({ "amount_minor": r.get::<_, i64>(0)?, "text": r.get::<_, String>(1)?,
                           "status": r.get::<_, String>(2)?, "origin": r.get::<_, String>(3)?,
                           "in_ledger": r.get::<_, i64>(4)? == 1 }),
                )
            })?
            .collect::<Result<_, _>>()?;
        let mut st = conn.prepare(
            "SELECT amount_minor, text, balance_minor, txn_id IS NULL FROM observation \
             WHERE account_id = ?1 AND posted_on = ?2 AND deleted_at IS NULL ORDER BY run_id, ordinal",
        )?;
        let lines: Vec<Value> = st
            .query_map(params![account_id, d.day], |r| {
                Ok(json!({ "amount_minor": r.get::<_, i64>(0)?, "text": r.get::<_, String>(1)?,
                           "balance_minor": r.get::<_, Option<i64>>(2)?, "held": r.get::<_, i64>(3)? == 1 }))
            })?
            .collect::<Result<_, _>>()?;
        moves.push(
            json!({ "day": d.day, "change_minor": change, "diff_minor": d.diff_minor,
                           "payments": payments, "bank_lines": lines }),
        );
    }
    let (ledger, reading, reading_on, gap): (Option<i64>, Option<i64>, Option<String>, Option<i64>) = conn
        .query_row(
            "SELECT ledger_minor, reading_minor, reading_on, gap_minor FROM d_balance WHERE account_id = ?1",
            [account_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .unwrap_or((None, None, None, None));
    let (n_txn, n_held, n_obs): (i64, i64, i64) = conn.query_row(
        "SELECT (SELECT count(*) FROM txn WHERE account_id = ?1 AND deleted_at IS NULL AND status <> 'void'), \
                (SELECT count(*) FROM observation WHERE account_id = ?1 AND txn_id IS NULL AND deleted_at IS NULL), \
                (SELECT count(*) FROM observation WHERE account_id = ?1 AND deleted_at IS NULL)",
        [account_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(Some(json!({
        "account_id": account_id, "name": name, "kind": kind, "last4": last4,
        "opening_minor": opening, "opening_date": opening_date,
        "ledger_minor": ledger.unwrap_or(opening), "reading_minor": reading, "reading_on": reading_on, "gap_minor": gap,
        "bank_days": bank.len(), "last_bank_day": bank.last().map(|b| b.0.clone()),
        "last_bank_balance_minor": bank.last().map(|b| b.1),
        "ok": diffs.last().is_none_or(|d| d.diff_minor == 0) && gap.is_none_or(|g| g == 0),
        "payments": n_txn, "held_lines": n_held, "observations": n_obs,
        "moves": moves,
    })))
}

/// Split payments where the user picked a category for the payment but their
/// own part still has another one (a pick made before it reached the parts).
pub fn split_picks(conn: &Connection) -> crate::Result<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT t.id, t.booked_on, t.amount_minor, t.text, u.category_id, \
                (SELECT name FROM category WHERE id = u.category_id), \
                (SELECT name FROM category WHERE id = a.category_id) \
         FROM txn t JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
         JOIN txn_alloc a ON a.txn_id = t.id AND a.deleted_at IS NULL AND a.flow IS NULL AND a.note = 'My part' \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' \
           AND u.category_id IS NOT NULL AND a.category_id IS NOT u.category_id \
         GROUP BY t.id ORDER BY t.booked_on DESC",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok(json!({ "id": r.get::<_, String>(0)?, "day": r.get::<_, String>(1)?, "amount_minor": r.get::<_, i64>(2)?,
                       "text": r.get::<_, String>(3)?, "category_id": r.get::<_, String>(4)?,
                       "picked": r.get::<_, Option<String>>(5)?, "part": r.get::<_, Option<String>>(6)? }))
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}
