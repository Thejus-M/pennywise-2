//! Invariant checks (`docs/PRINCIPLES.md` 1 and 3).
//!
//! [`refs`] runs inside every command: a live row may not point at a removed
//! (soft-deleted) row, and a row may not be removed while live rows still point at
//! it. Soft delete is only how undo removes an inserted row, so either case means
//! the command would leave a dangling reference.

use crate::command::CmdError;
use crate::history::{columns, ident, is_infra, pk_columns, row_key_match, user_tables};
use rusqlite::{Connection, OptionalExtension, Transaction};

/// A single-column foreign key: `child.from` → `parent.to`.
struct Fk {
    child: String,
    from: String,
    parent: String,
    to: String,
}

fn foreign_keys(conn: &Connection) -> crate::Result<Vec<Fk>> {
    let mut out = Vec::new();
    for child in user_tables(conn)? {
        let mut st =
            conn.prepare("SELECT \"table\", \"from\", \"to\" FROM pragma_foreign_key_list(?1)")?;
        let rows = st
            .query_map([&child], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (parent, from, to) in rows {
            if is_infra(&parent) {
                continue;
            }
            let to = match to {
                Some(t) => t,
                None => match pk_columns(&columns(conn, &parent)?).as_slice() {
                    [one] => one.to_string(),
                    _ => continue,
                },
            };
            out.push(Fk {
                child: child.clone(),
                from,
                parent,
                to,
            });
        }
    }
    Ok(out)
}

/// The table that still uses this row, if any does.
fn used_by(tx: &Transaction, fks: &[Fk], tbl: &str, key: &str) -> Result<Option<String>, CmdError> {
    let m = row_key_match(&columns(tx, tbl)?, 1);
    for fk in fks.iter().filter(|f| f.parent == tbl) {
        let n: i64 = tx.query_row(
            &format!(
                "SELECT count(*) FROM {c} WHERE {from} = (SELECT {to} FROM {p} WHERE {m}) \
                 AND deleted_at IS NULL",
                c = ident(&fk.child),
                from = ident(&fk.from),
                to = ident(&fk.to),
                p = ident(&fk.parent),
            ),
            [key],
            |r| r.get(0),
        )?;
        if n > 0 {
            return Ok(Some(fk.child.clone()));
        }
    }
    Ok(None)
}

/// Does anything still use this row?
pub(crate) fn is_used(tx: &Transaction, tbl: &str, key: &str) -> Result<bool, CmdError> {
    Ok(used_by(tx, &foreign_keys(tx)?, tbl, key)?.is_some())
}

/// Check the rows that the current command changed (history after `before`).
pub fn refs(tx: &Transaction, before: i64) -> Result<(), CmdError> {
    let mut st = tx.prepare("SELECT DISTINCT tbl, row_key FROM history WHERE seq > ?1")?;
    let touched = st
        .query_map([before], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(st);
    if touched.is_empty() {
        return Ok(());
    }
    let fks = foreign_keys(tx)?;
    for (tbl, key) in touched {
        let cols = columns(tx, &tbl)?;
        if !cols.iter().any(|c| c.name == "deleted_at") {
            continue;
        }
        let m = row_key_match(&cols, 1);
        let deleted: Option<Option<String>> = tx
            .query_row(
                &format!("SELECT deleted_at FROM {} WHERE {m}", ident(&tbl)),
                [&key],
                |r| r.get(0),
            )
            .optional()?;
        match deleted {
            None => {} // purged
            Some(None) => {
                if tbl == "vehicle" && crate::vehicle::has_twin(tx, &key)? {
                    return Err(CmdError::Rejected(
                        "another vehicle has this name now: give that one a new name first".into(),
                    ));
                }
                for fk in fks.iter().filter(|f| f.child == tbl) {
                    let gone: Option<i64> = tx
                        .query_row(
                            &format!(
                                "SELECT 1 FROM {p} WHERE {to} = (SELECT {from} FROM {c} WHERE {m}) \
                                 AND deleted_at IS NOT NULL",
                                p = ident(&fk.parent),
                                to = ident(&fk.to),
                                from = ident(&fk.from),
                                c = ident(&fk.child),
                            ),
                            [&key],
                            |r| r.get(0),
                        )
                        .optional()?;
                    if gone.is_some() && fk.parent == "vehicle" {
                        return Err(CmdError::Rejected("that vehicle was removed".into()));
                    }
                    if gone.is_some() {
                        return Err(CmdError::Rejected(format!(
                            "{tbl} refers to a {} row that was removed",
                            fk.parent
                        )));
                    }
                }
            }
            Some(Some(_)) => {
                if let Some(child) = used_by(tx, &fks, &tbl, &key)? {
                    return Err(CmdError::Rejected(in_use(&child)));
                }
            }
        }
    }
    Ok(())
}

/// Ledger invariants (`docs/PRINCIPLES.md` 1 and 3). Messages give counts, never
/// row content. Empty means healthy.
pub fn ledger(conn: &Connection) -> crate::Result<Vec<String>> {
    let checks: &[(&str, &str)] = &[
        (
            "SELECT count(*) FROM txn t JOIN (SELECT txn_id, sum(amount_minor) s FROM txn_alloc \
             WHERE deleted_at IS NULL GROUP BY txn_id) a ON a.txn_id = t.id \
             WHERE t.deleted_at IS NULL AND a.s <> t.amount_minor",
            "payments whose split lines do not add up to the amount",
        ),
        (
            "SELECT count(*) FROM txn t WHERE t.deleted_at IS NULL AND t.merged_into IS NULL \
             AND t.status IN ('settled', 'pending') \
             AND NOT EXISTS (SELECT 1 FROM d_txn d WHERE d.txn_id = t.id)",
            "counted payments missing from d_txn",
        ),
        (
            "SELECT count(DISTINCT d.txn_id) FROM d_txn d LEFT JOIN txn t ON t.id = d.txn_id \
             WHERE t.id IS NULL OR t.deleted_at IS NOT NULL OR t.merged_into IS NOT NULL \
             OR t.status NOT IN ('settled', 'pending')",
            "removed, merged or void payments still counted in d_txn",
        ),
        (
            "SELECT count(*) FROM txn t JOIN (SELECT txn_id, sum(amount_minor) s FROM d_txn \
             GROUP BY txn_id) d ON d.txn_id = t.id WHERE d.s <> t.amount_minor",
            "payments whose derived lines do not add up to the amount",
        ),
        (
            "SELECT count(*) FROM (SELECT month, sum(income_minor) i, sum(expense_minor) e, \
             sum(moved_minor) m FROM d_txn GROUP BY month) x \
             LEFT JOIN d_month y ON y.month = x.month \
             WHERE y.month IS NULL OR y.income_minor <> x.i OR y.expense_minor <> x.e \
             OR y.moved_minor <> x.m",
            "months whose totals differ from their payments",
        ),
        (
            "SELECT count(*) FROM txn_user u JOIN txn t ON t.id = u.txn_id \
             WHERE u.deleted_at IS NULL AND t.deleted_at IS NOT NULL",
            "user data attached to a removed payment",
        ),
        (
            "SELECT count(*) FROM txn_alloc a JOIN txn t ON t.id = a.txn_id \
             WHERE a.deleted_at IS NULL AND t.deleted_at IS NOT NULL",
            "split lines attached to a removed payment",
        ),
        (
            "SELECT count(*) FROM account a WHERE a.deleted_at IS NULL \
             AND NOT EXISTS (SELECT 1 FROM d_balance b WHERE b.account_id = a.id)",
            "accounts without a derived balance",
        ),
    ];
    let mut problems = Vec::new();
    for (sql, what) in checks {
        let n: i64 = conn.query_row(sql, [], |r| r.get(0))?;
        if n > 0 {
            problems.push(format!("{n} {what}"));
        }
    }
    Ok(problems)
}

const DERIVED: &[(&str, &str)] = &[
    ("d_txn", "txn_id, line_no"),
    ("d_month", "month"),
    ("d_month_category", "month, category_id"),
    ("d_balance", "account_id"),
];

fn snapshot(conn: &Connection) -> crate::Result<Vec<Vec<String>>> {
    let mut out = Vec::new();
    for (t, order) in DERIVED {
        let cols = columns(conn, t)?;
        let mut st = conn.prepare(&format!(
            "SELECT {} FROM {t} ORDER BY {order}",
            crate::history::row_json_expr(&cols, "")
        ))?;
        out.push(
            st.query_map([], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?,
        );
    }
    Ok(out)
}

/// Compare the derived tables with a full recompute (`pw vault check --derived`).
/// The recompute is rolled back; nothing changes.
pub fn derived(db: &mut crate::db::Db) -> crate::Result<Vec<String>> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let before = snapshot(&tx)?;
    crate::derive::rebuild_all(&tx)?;
    let after = snapshot(&tx)?;
    drop(tx);
    let mut problems = Vec::new();
    for (((t, _), b), a) in DERIVED.iter().zip(&before).zip(&after) {
        if b != a {
            let differ = b.iter().filter(|r| !a.contains(r)).count()
                + a.iter().filter(|r| !b.contains(r)).count();
            problems.push(format!("{t}: {differ} rows differ from a recompute"));
        }
    }
    for id in crate::items::mismatches(db)? {
        problems.push(format!("bill {id}: item rows differ from the bill's JSON"));
    }
    Ok(problems)
}

/// Why a row cannot go: what still uses it, in the user's words.
fn in_use(child: &str) -> String {
    let what = match child {
        "txn_user" | "txn_alloc" => "a category, a note or a name",
        "split" | "split_share" | "claim" => "a split",
        "bill" | "bill_page" => "a bill",
        "trip_member" | "trip" => "a trip",
        "txn_vehicle" | "vehicle" => "a vehicle",
        "transfer_link" => "a transfer",
        "refund_link" => "a refund",
        "txn" | "observation" => "payments",
        other => return format!("something else still uses this ({other}); remove that first"),
    };
    format!("{what} still uses this; remove that first")
}
