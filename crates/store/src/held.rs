//! Bank lines the import could not place, and the health of each fetched
//! account (build step 4, `docs/FEATURES.md`).
//!
//! A held line is an `observation` with no payment: the matcher found more
//! than one payment it could be (`held_ids`). The user decides with
//! `import.resolve` (it is that payment) or `import.resolve_new` (it is a new
//! payment). Both are commands, so both have history and undo.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resolve {
    pub observation_id: String,
    pub txn_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationId {
    pub observation_id: String,
}

struct Held {
    account_id: String,
    posted_on: String,
    amount_minor: i64,
    text: String,
    candidates: Vec<String>,
}

fn held_line(tx: &Transaction, id: &str) -> R<Held> {
    let row: Option<(String, String, i64, String, Option<String>)> = tx
        .query_row(
            "SELECT account_id, posted_on, amount_minor, text, held_ids FROM observation \
             WHERE id = ?1 AND txn_id IS NULL AND deleted_at IS NULL",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    let Some((account_id, posted_on, amount_minor, text, ids)) = row else {
        return Err(rejected("this bank line is not waiting for you"));
    };
    let candidates = ids
        .as_deref()
        .map(serde_json::from_str::<Vec<String>>)
        .transpose()?
        .unwrap_or_default();
    Ok(Held {
        account_id,
        posted_on,
        amount_minor,
        text,
        candidates,
    })
}

/// The held line is this payment, one of the matcher's candidates.
pub fn resolve(tx: &Transaction, a: &Resolve) -> R<Value> {
    let h = held_line(tx, &a.observation_id)?;
    if !h.candidates.contains(&a.txn_id) {
        return Err(rejected("that payment is not one of the choices"));
    }
    let live: bool = tx.query_row(
        "SELECT count(*) > 0 FROM txn WHERE id = ?1 AND deleted_at IS NULL",
        [&a.txn_id],
        |r| r.get(0),
    )?;
    if !live {
        return Err(rejected("that payment no longer exists"));
    }
    tx.execute(
        &format!("UPDATE observation SET txn_id = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![a.observation_id, a.txn_id],
    )?;
    Ok(json!({ "observation_id": a.observation_id, "txn_id": a.txn_id }))
}

/// The held line is a payment the ledger does not have: add it, as a fetch would.
pub fn resolve_new(tx: &Transaction, a: &ObservationId) -> R<Value> {
    let h = held_line(tx, &a.observation_id)?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO txn (id, account_id, booked_on, amount_minor, status, text, origin, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, 'settled', ?5, 'import', {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, h.account_id, h.posted_on, h.amount_minor, h.text],
    )?;
    tx.execute(
        &format!("UPDATE observation SET txn_id = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![a.observation_id, id],
    )?;
    crate::opening::hold(
        tx,
        &h.account_id,
        &[crate::opening::Moved {
            txn_id: id.clone(),
            booked_on: h.posted_on,
            amount_minor: h.amount_minor,
        }],
        true,
    )?;
    Ok(json!({ "observation_id": a.observation_id, "txn_id": id }))
}

// ------------------------------------------------------------------ views

#[derive(Debug, Serialize)]
pub struct Candidate {
    pub id: String,
    pub booked_on: String,
    pub amount_minor: i64,
    pub text: String,
    pub category_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct HeldView {
    pub observation_id: String,
    pub account_id: String,
    pub posted_on: String,
    pub amount_minor: i64,
    pub text: String,
    pub balance_minor: Option<i64>,
    pub candidates: Vec<Candidate>,
}

/// An observation row: id, account, day, amount, text, balance, held ids.
type HeldRow = (
    String,
    String,
    String,
    i64,
    String,
    Option<i64>,
    Option<String>,
);

/// Every held line, newest first, with the payments it could be.
pub fn held(conn: &Connection) -> crate::Result<Vec<HeldView>> {
    let mut st = conn.prepare(
        "SELECT id, account_id, posted_on, amount_minor, text, balance_minor, held_ids FROM observation \
         WHERE txn_id IS NULL AND deleted_at IS NULL ORDER BY posted_on DESC, ordinal",
    )?;
    let rows: Vec<HeldRow> = st
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    let mut cand = conn.prepare(
        "SELECT t.id, t.booked_on, t.amount_minor, t.text, u.category_id FROM txn t \
         LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
         WHERE t.id = ?1 AND t.deleted_at IS NULL",
    )?;
    let mut out = Vec::new();
    for (id, account_id, posted_on, amount_minor, text, balance_minor, ids) in rows {
        let ids: Vec<String> = ids
            .as_deref()
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default();
        let mut candidates = Vec::new();
        for c in ids {
            if let Some(v) = cand
                .query_row([&c], |r| {
                    Ok(Candidate {
                        id: r.get(0)?,
                        booked_on: r.get(1)?,
                        amount_minor: r.get(2)?,
                        text: r.get(3)?,
                        category_id: r.get(4)?,
                    })
                })
                .optional()?
            {
                candidates.push(v);
            }
        }
        out.push(HeldView {
            observation_id: id,
            account_id,
            posted_on,
            amount_minor,
            text,
            balance_minor,
            candidates,
        });
    }
    Ok(out)
}

#[derive(Debug, Serialize)]
pub struct AccountHealth {
    pub account_id: String,
    /// When a fetch last read this account (UTC timestamp).
    pub fetched_at: Option<String>,
    /// The first day the bank's running balance does not follow from the lines
    /// read with it: a line is missing or doubled around that day.
    pub chain_break_on: Option<String>,
    pub held: i64,
}

/// One line read by a fetch: (posted_on, amount, balance after it).
type Obs = (String, i64, Option<i64>);

/// Does `b` follow `a` in the bank's running balance? Banks list lines oldest
/// first or newest first, so both directions count.
fn follows(a: &Obs, b: &Obs) -> bool {
    match (a.2, b.2) {
        (Some(ba), Some(bb)) => ba + b.1 == bb || bb + a.1 == ba,
        _ => true,
    }
}

/// The first break in a run's lines, in the fetcher's order.
pub fn chain_break(lines: &[Obs]) -> Option<String> {
    lines
        .windows(2)
        .find(|w| !follows(&w[0], &w[1]))
        .map(|w| std::cmp::min(w[0].0.clone(), w[1].0.clone()))
}

/// Freshness and balance health for every account a bank feeds.
pub fn health(conn: &Connection) -> crate::Result<Vec<AccountHealth>> {
    let mut st = conn.prepare(
        "SELECT DISTINCT ca.account_id FROM connector_account ca WHERE ca.deleted_at IS NULL ORDER BY 1",
    )?;
    let accounts: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    for account_id in accounts {
        let fetched_at: Option<String> = conn.query_row(
            "SELECT max(r.started_at) FROM observation o JOIN import_run r ON r.id = o.run_id \
             WHERE o.account_id = ?1 AND r.deleted_at IS NULL",
            [&account_id],
            |r| r.get(0),
        )?;
        let fetched_at = match fetched_at {
            Some(f) => Some(f),
            None => conn
                .query_row(
                    "SELECT max(r.started_at) FROM import_run r JOIN connector_account ca \
                     ON ca.connector_id = r.connector_id WHERE ca.account_id = ?1 AND r.deleted_at IS NULL",
                    [&account_id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten(),
        };
        let mut runs = conn.prepare(
            "SELECT DISTINCT run_id FROM observation WHERE account_id = ?1 AND deleted_at IS NULL",
        )?;
        let run_ids: Vec<String> = runs
            .query_map([&account_id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut lines = conn.prepare(
            "SELECT posted_on, amount_minor, balance_minor FROM observation \
             WHERE run_id = ?1 AND account_id = ?2 AND deleted_at IS NULL ORDER BY ordinal",
        )?;
        let mut chain_break_on: Option<String> = None;
        for run in run_ids {
            let obs: Vec<Obs> = lines
                .query_map(params![run, account_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?
                .collect::<Result<_, _>>()?;
            if let Some(d) = chain_break(&obs)
                && chain_break_on.as_ref().is_none_or(|c| d < *c)
            {
                chain_break_on = Some(d);
            }
        }
        let held: i64 = conn.query_row(
            "SELECT count(*) FROM observation WHERE account_id = ?1 AND txn_id IS NULL AND deleted_at IS NULL",
            [&account_id],
            |r| r.get(0),
        )?;
        out.push(AccountHealth {
            account_id,
            fetched_at,
            chain_break_on,
            held,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o(d: &str, amt: i64, bal: i64) -> Obs {
        (d.into(), amt, Some(bal))
    }

    #[test]
    fn chain_holds_both_directions() {
        let up = [
            o("2026-12-01", -100, 900),
            o("2026-12-02", 50, 950),
            o("2026-12-03", -50, 900),
        ];
        assert_eq!(chain_break(&up), None);
        let mut down = up.to_vec();
        down.reverse();
        assert_eq!(chain_break(&down), None);
    }

    #[test]
    fn chain_break_names_the_day() {
        // A -200 line on the 2nd is missing.
        let lines = [o("2026-12-01", -100, 900), o("2026-12-03", -50, 650)];
        assert_eq!(chain_break(&lines).as_deref(), Some("2026-12-01"));
    }
}
