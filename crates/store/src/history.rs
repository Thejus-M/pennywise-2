//! History and delete-guard triggers, generated from the live schema
//! (`docs/PRINCIPLES.md` 2, Auditability).
//!
//! After every migration, each user table gets:
//! - `_h_<t>_ins`, `_h_<t>_upd`, `_h_<t>_del`: write the old and new row (as JSON)
//!   to `history`, tagged with the current command's `cmd_id`;
//! - `_g_<t>_del`: refuse a hard delete unless `pw_purge_allowed()` is on.
//!
//! Infra tables (name starts with `_`, or listed in [`INFRA`]) get no history.
//! Derived tables (name starts with `d_`) get no history and no delete guard: they
//! are rebuilt from user tables, so undo never touches them and a recompute may
//! delete their rows.
//! Every user table must have a `deleted_at` column (undo of an insert sets it).
//! A user table may not have BLOB columns: `json_object` cannot hold blobs, and
//! bytes belong in `blobs.db`.

use crate::{Error, Result};
use rusqlite::Connection;

/// Tables that never get history triggers.
/// Tables with no history: the log itself, `category_guess` (a cache of the
/// local model's suggestions, replaced freely, never counted) and `model_time`
/// (how long the model took).
pub const INFRA: &[&str] = &[
    "command_log",
    "history",
    "vault_meta",
    "category_guess",
    "model_time",
];

pub fn is_infra(table: &str) -> bool {
    table.starts_with('_')
        || table.starts_with("sqlite_")
        || table.starts_with("d_")
        || INFRA.contains(&table)
}

pub struct Column {
    pub name: String,
    pub decl_type: String,
    pub pk: i64,
}

pub fn user_tables(conn: &Connection) -> Result<Vec<String>> {
    let mut st =
        conn.prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")?;
    let names = st
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(names.into_iter().filter(|n| !is_infra(n)).collect())
}

pub fn columns(conn: &Connection, table: &str) -> Result<Vec<Column>> {
    let mut st = conn.prepare("SELECT name, type, pk FROM pragma_table_info(?1) ORDER BY cid")?;
    let cols = st
        .query_map([table], |r| {
            Ok(Column {
                name: r.get(0)?,
                decl_type: r.get(1)?,
                pk: r.get(2)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(cols)
}

pub(crate) fn ident(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn lit(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Primary key columns in order; empty means the table uses its rowid.
pub fn pk_columns(cols: &[Column]) -> Vec<&str> {
    let mut pk: Vec<&Column> = cols.iter().filter(|c| c.pk > 0).collect();
    pk.sort_by_key(|c| c.pk);
    pk.into_iter().map(|c| c.name.as_str()).collect()
}

/// `json_array(<p>.pk1, ...)`: the row key as stored in `history.row_key`.
fn row_key_expr(cols: &[Column], p: &str) -> String {
    let pk = pk_columns(cols);
    if pk.is_empty() {
        format!("json_array({p}.rowid)")
    } else {
        let parts: Vec<String> = pk.iter().map(|c| format!("{p}.{}", ident(c))).collect();
        format!("json_array({})", parts.join(", "))
    }
}

/// `json_object('c1', <p>.c1, ...)`: a whole row as JSON.
pub fn row_json_expr(cols: &[Column], p: &str) -> String {
    let parts: Vec<String> = cols
        .iter()
        .map(|c| {
            if p.is_empty() {
                format!("{}, {}", lit(&c.name), ident(&c.name))
            } else {
                format!("{}, {p}.{}", lit(&c.name), ident(&c.name))
            }
        })
        .collect();
    format!("json_object({})", parts.join(", "))
}

/// `pk1 = json_extract(?N, '$[0]') AND ...`: match a row by its stored row key.
pub fn row_key_match(cols: &[Column], param: usize) -> String {
    let pk = pk_columns(cols);
    if pk.is_empty() {
        format!("rowid = json_extract(?{param}, '$[0]')")
    } else {
        pk.iter()
            .enumerate()
            .map(|(i, c)| format!("{} = json_extract(?{param}, '$[{i}]')", ident(c)))
            .collect::<Vec<_>>()
            .join(" AND ")
    }
}

/// Create all triggers, and create again each that is not as this build writes it. A vault that is up to
/// date is only read: this runs at every open. `with_history` is false for `blobs.db` (guards only).
pub fn install(conn: &Connection, with_history: bool) -> Result<()> {
    let have: std::collections::HashMap<String, String> = conn
        .prepare("SELECT name, sql FROM sqlite_schema WHERE type = 'trigger'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for t in user_tables(conn)? {
        let cols = columns(conn, &t)?;
        if cols.len() > 60 {
            return Err(Error::Schema(format!(
                "table {t} has {} columns; json_object allows about 63",
                cols.len()
            )));
        }
        let q = ident(&t);
        let mut want = Vec::new();
        want.push(format!(
            "CREATE TRIGGER {} BEFORE DELETE ON {q} WHEN pw_purge_allowed() = 0 BEGIN \
             SELECT RAISE(ABORT, 'pw: delete refused on {t}; use deleted_at or merged_into'); END",
            ident(&format!("_g_del_{t}"))
        ));
        if with_history {
            if let Some(c) = cols
                .iter()
                .find(|c| c.decl_type.eq_ignore_ascii_case("BLOB"))
            {
                return Err(Error::Schema(format!(
                    "table {t} column {} is a BLOB; bytes belong in blobs.db",
                    c.name
                )));
            }
            // Undo of an insert soft-deletes the row, so every user table needs it.
            if !cols.iter().any(|c| c.name == "deleted_at") {
                return Err(Error::Schema(format!(
                    "table {t} has no deleted_at column; undo needs it"
                )));
            }
            let name = lit(&t);
            let cmd = "(SELECT cmd_id FROM _ctx WHERE id = 1)";
            let now = crate::NOW_SQL;
            let (kn, ko) = (row_key_expr(&cols, "NEW"), row_key_expr(&cols, "OLD"));
            let (jn, jo) = (row_json_expr(&cols, "NEW"), row_json_expr(&cols, "OLD"));
            want.push(format!(
                "CREATE TRIGGER {} AFTER INSERT ON {q} BEGIN \
                 INSERT INTO history (tbl, row_key, op, old, new, cmd_id, at) \
                 VALUES ({name}, {kn}, 'insert', NULL, {jn}, {cmd}, {now}); END",
                ident(&format!("_h_ins_{t}"))
            ));
            want.push(format!(
                "CREATE TRIGGER {} AFTER UPDATE ON {q} BEGIN \
                 INSERT INTO history (tbl, row_key, op, old, new, cmd_id, at) \
                 VALUES ({name}, {kn}, 'update', {jo}, {jn}, {cmd}, {now}); END",
                ident(&format!("_h_upd_{t}"))
            ));
            want.push(format!(
                "CREATE TRIGGER {} AFTER DELETE ON {q} BEGIN \
                 INSERT INTO history (tbl, row_key, op, old, new, cmd_id, at) \
                 VALUES ({name}, {ko}, 'delete', {jo}, NULL, {cmd}, {now}); END",
                ident(&format!("_h_del_{t}"))
            ));
        }
        for suffix in ["_h_ins", "_h_upd", "_h_del", "_g_del"] {
            let name = format!("{suffix}_{t}");
            let new = want
                .iter()
                .find(|w| w.starts_with(&format!("CREATE TRIGGER {} ", ident(&name))));
            let old = have.get(&name);
            if old == new {
                continue;
            }
            if old.is_some() {
                conn.execute_batch(&format!("DROP TRIGGER {}", ident(&name)))?;
            }
            if let Some(sql) = new {
                conn.execute_batch(sql)?;
            }
        }
    }
    Ok(())
}

/// Tables that are missing a required trigger. Empty means the schema is safe.
pub fn missing_triggers(conn: &Connection, with_history: bool) -> Result<Vec<String>> {
    let mut missing = Vec::new();
    for t in user_tables(conn)? {
        let mut want = vec![format!("_g_del_{t}")];
        if with_history {
            want.extend(["_h_ins", "_h_upd", "_h_del"].map(|s| format!("{s}_{t}")));
        }
        for w in want {
            let n: i64 = conn.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type = 'trigger' AND name = ?1 AND tbl_name = ?2",
                [&w, &t],
                |r| r.get(0),
            )?;
            if n == 0 {
                missing.push(w);
            }
        }
    }
    Ok(missing)
}
