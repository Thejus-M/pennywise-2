//! The `setting` table: the user's own preferences inside their vault.
//! Writes go through the command bus, so they have history and undo.

use crate::command::{self, CmdError, CmdMeta, Outcome};
use crate::db::Db;
use crate::{NOW_SQL, Result};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};

const MAX_VALUE_BYTES: usize = 8 * 1024;

fn check_key(key: &str) -> std::result::Result<(), CmdError> {
    let ok = (1..=64).contains(&key.len())
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(CmdError::Rejected(
            "setting key: 1-64 characters, a-z 0-9 . _".into(),
        ))
    }
}

/// `setting.set`: create or replace a setting.
pub fn set(
    db: &mut Db,
    meta: &CmdMeta,
    key: &str,
    value: &Value,
) -> std::result::Result<Outcome, CmdError> {
    check_key(key)?;
    let text = value.to_string();
    if text.len() > MAX_VALUE_BYTES {
        return Err(CmdError::Rejected("setting value is too large".into()));
    }
    command::execute(db, meta, |tx| {
        tx.execute(
            &format!(
                "INSERT INTO setting (key, value, updated_at) VALUES (?1, ?2, {NOW_SQL}) \
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value, \
                 updated_at = excluded.updated_at, deleted_at = NULL"
            ),
            rusqlite::params![key, text],
        )?;
        Ok(json!({ "key": key }))
    })
}

/// `setting.remove`: soft-delete a setting.
pub fn remove(db: &mut Db, meta: &CmdMeta, key: &str) -> std::result::Result<Outcome, CmdError> {
    check_key(key)?;
    command::execute(db, meta, |tx| {
        let n = tx.execute(
            &format!(
                "UPDATE setting SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
                 WHERE key = ?1 AND deleted_at IS NULL"
            ),
            [key],
        )?;
        if n == 0 {
            return Err(CmdError::Rejected("no such setting".into()));
        }
        Ok(json!({ "key": key }))
    })
}

pub fn get(db: &Db, key: &str) -> Result<Option<Value>> {
    let v: Option<String> = db
        .query_row(
            "SELECT value FROM setting WHERE key = ?1 AND deleted_at IS NULL",
            [key],
            |r| r.get(0),
        )
        .optional()?;
    Ok(v.map(|s| serde_json::from_str(&s)).transpose()?)
}

pub fn all(db: &Db) -> Result<Vec<(String, Value)>> {
    let mut st =
        db.prepare("SELECT key, value FROM setting WHERE deleted_at IS NULL ORDER BY key")?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    rows.into_iter()
        .map(|(k, v)| Ok((k, serde_json::from_str(&v)?)))
        .collect()
}

/// The newest history sequence number (0 for an empty vault). Clients use it to
/// know when to refetch.
pub fn last_seq(db: &Db) -> Result<i64> {
    Ok(
        db.query_row("SELECT coalesce(max(seq), 0) FROM history", [], |r| {
            r.get(0)
        })?,
    )
}
