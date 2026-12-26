//! The command bus (`docs/PRINCIPLES.md` 2, Auditability).
//!
//! Every write to a vault is a command with a client-chosen `cmd_id`:
//!
//! 1. If `command_log` already has the `cmd_id`, return the stored outcome
//!    (a replay never runs the handler twice).
//! 2. Otherwise, in one IMMEDIATE transaction: tag `_ctx.cmd_id`, run the handler,
//!    and write `command_log` with the history range the command produced.
//! 3. A rejected or conflicting command is rolled back, then recorded, so a replay
//!    gets the same answer. Storage errors are not recorded (they may be transient).
//!
//! [`undo`] builds the inverse of a command from `history` and runs it as a new
//! command. If a row changed after the target command, it returns a conflict.

use crate::db::Db;
use crate::history::{columns, row_json_expr, row_key_match};
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::{Value, json};

/// A stored `command_log` row: name, outcome, result, error, seq_from, seq_to.
type PriorRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<i64>,
);

pub struct CmdMeta<'a> {
    pub cmd_id: &'a str,
    pub name: &'a str,
    pub args: &'a Value,
    pub client: &'a str,
}

#[derive(Debug, thiserror::Error)]
pub enum CmdError {
    /// The command is not valid in the current state. Recorded.
    #[error("rejected: {0}")]
    Rejected(String),
    /// A row changed since the client last saw it. Recorded.
    #[error("conflict")]
    Conflict(Value),
    /// A storage failure. Not recorded; the client may retry with the same cmd_id.
    #[error(transparent)]
    Store(crate::Error),
}

/// A constraint failure (CHECK, UNIQUE, FOREIGN KEY, NOT NULL, or a guard trigger's
/// `RAISE(ABORT)`) is the command's fault, not storage's: it is rejected and
/// recorded, so a replay gets the same answer. SQLite's message names the table and
/// column, never a row value.
fn constraint(e: &rusqlite::Error) -> Option<CmdError> {
    match e {
        rusqlite::Error::SqliteFailure(f, msg)
            if f.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Some(CmdError::Rejected(
                msg.clone().unwrap_or_else(|| "a constraint failed".into()),
            ))
        }
        _ => None,
    }
}

impl From<rusqlite::Error> for CmdError {
    fn from(e: rusqlite::Error) -> Self {
        constraint(&e).unwrap_or_else(|| CmdError::Store(e.into()))
    }
}

impl From<crate::Error> for CmdError {
    fn from(e: crate::Error) -> Self {
        if let crate::Error::Db(d) = &e
            && let Some(c) = constraint(d)
        {
            return c;
        }
        CmdError::Store(e)
    }
}

impl From<serde_json::Error> for CmdError {
    fn from(e: serde_json::Error) -> Self {
        CmdError::Store(e.into())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub result: Value,
    pub replayed: bool,
    /// The `history.seq` range this command wrote, if it changed anything.
    pub seq: Option<(i64, i64)>,
}

fn max_seq(tx: &Transaction) -> rusqlite::Result<i64> {
    tx.query_row("SELECT coalesce(max(seq), 0) FROM history", [], |r| {
        r.get(0)
    })
}

fn check_meta(meta: &CmdMeta) -> Result<(), CmdError> {
    let ok = |s: &str| !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_graphic());
    if !ok(meta.cmd_id) || !ok(meta.name) {
        return Err(CmdError::Rejected("bad cmd_id or command name".into()));
    }
    Ok(())
}

/// Run one command. See the module docs.
pub fn execute<F>(db: &mut Db, meta: &CmdMeta, handler: F) -> Result<Outcome, CmdError>
where
    F: FnOnce(&Transaction) -> Result<Value, CmdError>,
{
    check_meta(meta)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let prior: Option<PriorRow> = tx
        .query_row(
            "SELECT name, outcome, result, error, seq_from, seq_to FROM command_log WHERE cmd_id = ?1",
            [meta.cmd_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?;
    if let Some((name, outcome, result, error, from, to)) = prior {
        drop(tx);
        if name != meta.name {
            return Err(CmdError::Rejected(format!(
                "cmd_id already used for command {name}"
            )));
        }
        let result: Value = match result {
            Some(s) => serde_json::from_str(&s)?,
            None => Value::Null,
        };
        return match outcome.as_str() {
            "ok" => Ok(Outcome {
                result,
                replayed: true,
                seq: from.zip(to),
            }),
            "conflict" => Err(CmdError::Conflict(result)),
            _ => Err(CmdError::Rejected(error.unwrap_or_default())),
        };
    }

    let before = max_seq(&tx)?;
    tx.execute("UPDATE _ctx SET cmd_id = ?1 WHERE id = 1", [meta.cmd_id])?;
    // Derived tables and reference checks run inside the same transaction, so a
    // rejection from either is rolled back and recorded like the handler's own.
    let r = handler(&tx).and_then(|v| {
        crate::derive::apply(&tx, before)?;
        crate::check::refs(&tx, before)?;
        Ok(v)
    });
    match r {
        Ok(result) => {
            let after = max_seq(&tx)?;
            let seq = (after > before).then_some((before + 1, after));
            tx.execute("UPDATE _ctx SET cmd_id = NULL WHERE id = 1", [])?;
            tx.execute(
                &format!(
                    "INSERT INTO command_log (cmd_id, name, args, client, outcome, result, seq_from, seq_to, at) \
                     VALUES (?1, ?2, ?3, ?4, 'ok', ?5, ?6, ?7, {})",
                    crate::NOW_SQL
                ),
                params![
                    meta.cmd_id,
                    meta.name,
                    meta.args.to_string(),
                    meta.client,
                    result.to_string(),
                    seq.map(|s| s.0),
                    seq.map(|s| s.1)
                ],
            )?;
            tx.commit()?;
            Ok(Outcome {
                result,
                replayed: false,
                seq,
            })
        }
        Err(e) => {
            drop(tx); // rollback
            let (outcome, result, error) = match &e {
                CmdError::Rejected(msg) => ("rejected", None, Some(msg.clone())),
                CmdError::Conflict(v) => ("conflict", Some(v.to_string()), None),
                CmdError::Store(_) => return Err(e),
            };
            db.execute(
                &format!(
                    "INSERT INTO command_log (cmd_id, name, args, client, outcome, result, error, at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, {})",
                    crate::NOW_SQL
                ),
                params![
                    meta.cmd_id,
                    meta.name,
                    meta.args.to_string(),
                    meta.client,
                    outcome,
                    result,
                    error
                ],
            )?;
            Err(e)
        }
    }
}

/// Run a command that may hard-delete rows (only `pw purge` and vault reset).
/// Deletes are allowed only while it runs, and it is recorded like any command.
pub fn purge<F>(db: &mut Db, meta: &CmdMeta, handler: F) -> Result<Outcome, CmdError>
where
    F: FnOnce(&Transaction) -> Result<Value, CmdError>,
{
    let _allowed = db.allow_deletes();
    execute(db, meta, handler)
}

struct RowChange {
    tbl: String,
    row_key: String,
    first_op: String,
    first_old: Option<String>,
    last_op: String,
    last_new: Option<String>,
}

/// Undo command `target` as the new command `meta`.
/// Commands that bring in what a bank or a photo says. The bank is the source
/// of truth: taking such a command back would remove real payments, so nobody
/// can. A copy is hidden with `txn.hide_duplicate` instead.
pub fn is_source(name: &str) -> bool {
    name == "import.commit" || name.starts_with("seed.")
}

/// The same row? A column written by `json_set` is in the history as an object, and in
/// the table as its text: the content counts.
fn same_row(now: &Option<Value>, expected: &Option<Value>) -> bool {
    let (Some(Value::Object(a)), Some(Value::Object(b))) = (now, expected) else {
        return false;
    };
    a.len() == b.len()
        && a.iter().all(|(k, v)| {
            b.get(k).is_some_and(|w| {
                v == w
                    || (w.is_object() || w.is_array())
                        && v.as_str()
                            .and_then(|t| serde_json::from_str::<Value>(t).ok())
                            .is_some_and(|t| t == *w)
            })
        })
}

/// The setting `card.state.<account id>` (`card::State`).
fn is_card_state(tbl: &str, row_key: &str) -> bool {
    tbl == "setting" && row_key.contains("card.state.")
}

/// Nothing changed in this link but the card's own line, which a fetch put to it.
fn only_joined(now: &Option<Value>, expected: &Option<Value>) -> bool {
    let (Some(now), Some(old)) = (now, expected) else {
        return false;
    };
    let mut was = now.clone();
    for n in ["in_txn_id", "updated_at"] {
        was[n] = old[n].clone();
    }
    old["in_txn_id"].is_null() && was == *old
}

/// A link comes back, and the app put one of its payments to another by now: that one goes. An
/// answer of the user stays, and then the old one cannot come back.
fn make_room(tx: &Transaction, old: Option<&str>) -> Result<bool, CmdError> {
    let old: Value = old
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    if !old["deleted_at"].is_null() {
        return Ok(false);
    }
    let of = |n: &str| old[n].as_str();
    let at =
        "deleted_at IS NULL AND id IS NOT ?1 AND (out_txn_id IN (?2, ?3) OR in_txn_id IN (?2, ?3))";
    let ids = params![of("id"), of("out_txn_id"), of("in_txn_id")];
    let answered: Option<String> = tx
        .query_row(
            &format!("SELECT id FROM transfer_link WHERE {at} AND (source <> 'auto' OR state = 'rejected') LIMIT 1"),
            ids,
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = answered {
        return Err(CmdError::Conflict(
            json!({ "table": "transfer_link", "row": [id] }),
        ));
    }
    let gone = tx.execute(
        &format!(
            "UPDATE transfer_link SET deleted_at = {0}, updated_at = {0} WHERE {at}",
            crate::NOW_SQL
        ),
        ids,
    )?;
    Ok(gone > 0)
}

/// Another link is on one of the payments of this one by now.
fn newer_link(tx: &Transaction, row: Option<&Value>) -> Result<bool, CmdError> {
    let of = |n: &str| row.and_then(|r| r[n].as_str());
    Ok(tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM transfer_link WHERE deleted_at IS NULL AND id IS NOT ?1 \
         AND (out_txn_id IN (?2, ?3) OR in_txn_id IN (?2, ?3)))",
        params![of("id"), of("out_txn_id"), of("in_txn_id")],
        |r| r.get(0),
    )?)
}

pub fn undo(db: &mut Db, meta: &CmdMeta, target: &str) -> Result<Outcome, CmdError> {
    execute(db, meta, |tx| {
        let status: Option<(String, String)> = tx
            .query_row(
                "SELECT outcome, name FROM command_log WHERE cmd_id = ?1",
                [target],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((_, name)) = &status
            && is_source(name)
        {
            return Err(CmdError::Rejected(
                "payments from the bank stay as they are; hide a copy instead".into(),
            ));
        }
        match status.as_ref().map(|s| s.0.as_str()) {
            Some("ok") => {}
            Some(_) => {
                return Err(CmdError::Rejected(
                    "that command did not change anything".into(),
                ));
            }
            None => return Err(CmdError::Rejected("unknown command".into())),
        }

        let mut st = tx.prepare(
            "SELECT tbl, row_key, op, old, new FROM history WHERE cmd_id = ?1 ORDER BY seq",
        )?;
        let rows = st
            .query_map([target], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(st);
        if rows.is_empty() {
            return Err(CmdError::Rejected(
                "that command did not change anything".into(),
            ));
        }

        // Collapse to one change per row: the state before the command and after it.
        let mut changes: Vec<RowChange> = Vec::new();
        for (tbl, row_key, op, old, new) in rows {
            match changes
                .iter_mut()
                .find(|c| c.tbl == tbl && c.row_key == row_key)
            {
                Some(c) => {
                    c.last_op = op;
                    c.last_new = new;
                }
                None => changes.push(RowChange {
                    tbl,
                    row_key,
                    first_op: op.clone(),
                    first_old: old,
                    last_op: op,
                    last_new: new,
                }),
            }
        }

        let mut undone = 0;
        let mut found_again = false;
        for c in changes.iter().rev() {
            if c.last_op == "delete" {
                return Err(CmdError::Rejected("a purge cannot be undone".into()));
            }
            let cols = columns(tx, &c.tbl)?;
            let q = format!("\"{}\"", c.tbl.replace('"', "\"\""));
            let current: Option<String> = tx
                .query_row(
                    &format!(
                        "SELECT {} FROM {q} WHERE {}",
                        row_json_expr(&cols, ""),
                        row_key_match(&cols, 1)
                    ),
                    [&c.row_key],
                    |r| r.get(0),
                )
                .optional()?;
            let expected: Option<Value> = c
                .last_new
                .as_deref()
                .map(serde_json::from_str)
                .transpose()?;
            let now: Option<Value> = current.as_deref().map(serde_json::from_str).transpose()?;
            // A transfer that the app found by itself is no choice of the user, and a later fetch
            // may have found it anew: that one stays, and the scan below looks at it again.
            if c.tbl == "transfer_link"
                && expected.as_ref().is_some_and(|r| r["source"] == "auto")
                && (now != expected || newer_link(tx, expected.as_ref())?)
            {
                found_again = true;
                continue;
            }
            // The fetch put the card's own line to the user's answer: the answer is still the same.
            let joined = c.tbl == "transfer_link" && only_joined(&now, &expected);
            found_again |= joined;
            if now != expected && !same_row(&now, &expected) && !joined {
                // What a card's page said last is written again by each fetch. It is no
                // choice of the user, so it cannot stand in the way of an undo.
                if is_card_state(&c.tbl, &c.row_key) {
                    let value = |row: &Value| row["value"].as_str().map(str::to_string);
                    if let Some(v) = now.as_ref().and_then(value) {
                        let old: Option<Value> = c
                            .first_old
                            .as_deref()
                            .map(serde_json::from_str)
                            .transpose()?;
                        let back = crate::card::undo_state(
                            &v,
                            old.as_ref().and_then(value).as_deref(),
                            expected.as_ref().and_then(value).as_deref(),
                        )?;
                        tx.execute(
                            &format!(
                                "UPDATE setting SET value = ?1, updated_at = {} WHERE {}",
                                crate::NOW_SQL,
                                row_key_match(&cols, 2)
                            ),
                            params![back, c.row_key],
                        )?;
                    }
                    continue;
                }
                // A fetch wrote the limit: the bill days that the user set can still go back.
                let same = |n: &str| {
                    let of = |r: &Option<Value>| r.as_ref().map(|r| r[n].clone());
                    now.is_some() && of(&now) == of(&expected)
                };
                // The other way round: the user set the limit, and a fetch wrote the days since.
                let old: Option<Value> = c
                    .first_old
                    .as_deref()
                    .map(serde_json::from_str)
                    .transpose()?;
                let old = old.filter(|o| o["deleted_at"].is_null());
                let was = old
                    .as_ref()
                    .map_or(Value::Null, |o| o["limit_minor"].clone());
                if c.tbl == "card_terms"
                    && expected.as_ref().is_some_and(|e| e["limit_minor"] != was)
                    && ["limit_minor", "deleted_at"].into_iter().all(same)
                {
                    tx.execute(
                        &format!(
                            "UPDATE card_terms SET limit_minor = ?1, updated_at = {} WHERE {}",
                            crate::NOW_SQL,
                            row_key_match(&cols, 2)
                        ),
                        params![was.as_i64(), c.row_key],
                    )?;
                    undone += 1;
                    continue;
                }
                if c.tbl == "card_terms"
                    && ["statement_day", "due_day", "deleted_at"]
                        .into_iter()
                        .all(same)
                {
                    tx.execute(
                        &format!(
                            "UPDATE card_terms SET statement_day = json_extract(?1, '$.statement_day'), \
                             due_day = json_extract(?1, '$.due_day'), updated_at = {} WHERE {}",
                            crate::NOW_SQL,
                            row_key_match(&cols, 2)
                        ),
                        params![
                            c.first_old
                                .as_deref()
                                .filter(|o| serde_json::from_str::<Value>(o).is_ok_and(|o| o["deleted_at"].is_null()))
                                .unwrap_or("{}"),
                            c.row_key
                        ],
                    )?;
                    undone += 1;
                    continue;
                }
                return Err(CmdError::Conflict(json!({
                    "table": c.tbl,
                    "row": serde_json::from_str::<Value>(&c.row_key)?,
                    "expected": expected,
                    "current": now,
                })));
            }
            if c.tbl == "transfer_link" && c.first_op != "insert" {
                found_again |= make_room(tx, c.first_old.as_deref())?;
            }
            if c.first_op == "insert" {
                if !cols.iter().any(|col| col.name == "deleted_at") {
                    return Err(CmdError::Rejected(format!(
                        "rows in {} cannot be removed",
                        c.tbl
                    )));
                }
                // A name made along the way (a new person in a split) can have more
                // uses by now: it stays, the rest goes back.
                if matches!(c.tbl.as_str(), "person" | "payee")
                    && crate::check::is_used(tx, &c.tbl, &c.row_key)?
                {
                    continue;
                }
                tx.execute(
                    &format!(
                        "UPDATE {q} SET deleted_at = {} WHERE {}",
                        crate::NOW_SQL,
                        row_key_match(&cols, 1)
                    ),
                    [&c.row_key],
                )?;
            } else {
                let pk = crate::history::pk_columns(&cols);
                let sets: Vec<String> = cols
                    .iter()
                    .filter(|col| !pk.contains(&col.name.as_str()))
                    .map(|col| {
                        let n = col.name.replace('"', "\"\"");
                        format!("\"{n}\" = json_extract(?1, '$.\"{n}\"')")
                    })
                    .collect();
                let old = c.first_old.as_deref().unwrap_or("{}");
                tx.execute(
                    &format!(
                        "UPDATE {q} SET {} WHERE {}",
                        sets.join(", "),
                        row_key_match(&cols, 2)
                    ),
                    params![old, c.row_key],
                )?;
                // Back to before a reading, not into the queue to be read once more.
                if c.tbl == "bill"
                    && let Ok(key) = serde_json::from_str::<Vec<String>>(&c.row_key)
                    && let [id] = &key[..]
                    && crate::bill::has_reading(tx, id)?
                {
                    tx.execute(
                        "UPDATE bill SET state = 'read' WHERE id = ?1 AND state = 'reading'",
                        [id],
                    )?;
                }
            }
            undone += 1;
        }
        if undone == 0 {
            return Err(CmdError::Rejected("it is in use, so it stays".into()));
        }
        if found_again {
            crate::transfer::scan(tx)?;
        }
        if changes
            .iter()
            .any(|c| matches!(c.tbl.as_str(), "person" | "person_alias"))
        {
            crate::person::one_owner(tx)?;
        }
        Ok(json!({ "undone": target, "rows": undone }))
    })
}
