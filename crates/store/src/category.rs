//! The user's own categories and subcategories (R10): add, rename, change
//! the icon or colour, archive. Built-in categories can get another name,
//! icon or colour too; their key stays.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::Deserialize;
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

fn name_ok(s: &str) -> R<String> {
    let n = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() || n.chars().count() > 40 {
        return Err(rejected("a name has 1 to 40 letters"));
    }
    Ok(n)
}

fn icon_ok(s: &Option<String>) -> R<()> {
    if let Some(i) = s
        && (i.is_empty()
            || i.len() > 40
            || !i
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
    {
        return Err(rejected("unknown icon"));
    }
    Ok(())
}

fn color_ok(s: &Option<String>) -> R<()> {
    if let Some(c) = s
        && !(c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(rejected("colour: use #RRGGBB"));
    }
    Ok(())
}

/// flow, nature, fixity, report group, colour, parent: what a subcategory inherits.
type ParentRow = (
    String,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
);

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    pub name: String,
    /// A subcategory of this one; a top category when absent.
    #[serde(default)]
    pub parent_id: Option<String>,
    /// For a top category: "expense" (default) or "income".
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
}

/// `category.create`.
pub fn create(tx: &Transaction, a: &Create) -> R<Value> {
    let name = name_ok(&a.name)?;
    icon_ok(&a.icon)?;
    color_ok(&a.color)?;
    let (flow, nature, fixity, group, color, parent) = match &a.parent_id {
        Some(p) => {
            let row: Option<ParentRow> = tx
                .query_row(
                    "SELECT flow_default, nature, fixity, report_group, color, parent_id FROM category \
                     WHERE id = ?1 AND deleted_at IS NULL AND archived_at IS NULL",
                    [p],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
                )
                .optional()?;
            let (f, n, x, g, c, pp) = row.ok_or_else(|| rejected("no such category"))?;
            if pp.is_some() {
                return Err(rejected("a subcategory cannot have its own subcategories"));
            }
            (f, n, x, g, a.color.clone().or(c), Some(p.clone()))
        }
        None => {
            let flow = match a.direction.as_deref().unwrap_or("expense") {
                "expense" => "expense",
                "income" => "income",
                _ => return Err(rejected("direction: expense or income")),
            };
            let nature = (flow == "expense").then(|| "discretionary".to_string());
            let fixity = (flow == "expense").then(|| "variable".to_string());
            (
                flow.to_string(),
                nature,
                fixity,
                "own".to_string(),
                a.color.clone(),
                None,
            )
        }
    };
    let dup: bool = tx.query_row(
        "SELECT count(*) > 0 FROM category WHERE deleted_at IS NULL AND lower(name) = lower(?1) AND parent_id IS ?2",
        params![name, parent],
        |r| r.get(0),
    )?;
    if dup {
        return Err(rejected("there is already a category with that name here"));
    }
    let sort: i64 = tx.query_row(
        "SELECT coalesce(max(sort), 0) + 1 FROM category WHERE parent_id IS ?1",
        [&parent],
        |r| r.get(0),
    )?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO category (id, key, parent_id, name, flow_default, nature, fixity, report_group, color, icon, sort, \
             created_at, updated_at) VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, parent, name, flow, nature, fixity, group, color, a.icon, sort],
    )?;
    Ok(json!({ "id": id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    /// "" clears it (back to the built-in icon).
    #[serde(default)]
    pub icon: Option<String>,
    /// "" clears it.
    #[serde(default)]
    pub color: Option<String>,
}

/// `category.update`.
pub fn update(tx: &Transaction, a: &Update) -> R<Value> {
    let live: bool = tx.query_row(
        "SELECT count(*) > 0 FROM category WHERE id = ?1 AND deleted_at IS NULL",
        [&a.id],
        |r| r.get(0),
    )?;
    if !live {
        return Err(rejected("no such category"));
    }
    if let Some(n) = &a.name {
        let n = name_ok(n)?;
        tx.execute(
            &format!("UPDATE category SET name = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
            params![a.id, n],
        )?;
    }
    if let Some(i) = &a.icon {
        let i = (!i.is_empty()).then(|| i.clone());
        icon_ok(&i)?;
        tx.execute(
            &format!("UPDATE category SET icon = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
            params![a.id, i],
        )?;
    }
    if let Some(c) = &a.color {
        let c = (!c.is_empty()).then(|| c.clone());
        color_ok(&c)?;
        tx.execute(
            &format!("UPDATE category SET color = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
            params![a.id, c],
        )?;
    }
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Archive {
    pub id: String,
    pub archived: bool,
}

/// `category.archive`: hidden from the pickers; payments keep it.
pub fn archive(tx: &Transaction, a: &Archive) -> R<Value> {
    let n = tx.execute(
        &format!(
            "UPDATE category SET archived_at = CASE WHEN ?2 THEN {NOW_SQL} END, updated_at = {NOW_SQL} \
             WHERE (id = ?1 OR parent_id = ?1) AND deleted_at IS NULL"
        ),
        params![a.id, a.archived],
    )?;
    if n == 0 {
        return Err(rejected("no such category"));
    }
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Remove {
    pub id: String,
    /// Where its payments, payees and plans go; None leaves them with no category.
    #[serde(default)]
    pub move_to: Option<String>,
}

/// `category.remove`: the category and its subcategories go. What used them moves to
/// `move_to`, or has no category. One undo brings all of it back.
pub fn remove(tx: &Transaction, a: &Remove) -> R<Value> {
    let key: Option<Option<String>> = tx
        .query_row(
            "SELECT key FROM category WHERE id = ?1 AND deleted_at IS NULL",
            [&a.id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(key) = key else {
        return Err(rejected("no such category"));
    };
    // The app itself files payments under these: transfers, card bills, refunds and the like.
    if key
        .as_deref()
        .is_some_and(|k| k == "transfer" || k.starts_with("transfer."))
    {
        return Err(rejected(
            "this kind is part of the app and cannot be deleted",
        ));
    }
    let mut st = tx.prepare(
        "SELECT id FROM category WHERE (id = ?1 OR parent_id = ?1) AND deleted_at IS NULL",
    )?;
    let gone: Vec<String> = st
        .query_map([&a.id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    drop(st);
    if let Some(m) = &a.move_to {
        if gone.contains(m) {
            return Err(rejected("move them to another category"));
        }
        let live: bool = tx.query_row(
            "SELECT count(*) > 0 FROM category WHERE id = ?1 AND deleted_at IS NULL",
            [m],
            |r| r.get(0),
        )?;
        if !live {
            return Err(rejected("no such category to move to"));
        }
    }
    let set = serde_json::to_string(&gone).unwrap_or_default();
    let within = "(SELECT value FROM json_each(?1))";
    let mut moved = 0;
    for t in ["txn_user", "txn_alloc", "payee", "recurring"] {
        moved += tx.execute(
            &format!(
                "UPDATE {t} SET category_id = ?2, updated_at = {NOW_SQL} WHERE category_id IN {within}"
            ),
            params![set, a.move_to],
        )?;
    }
    // What pointed at it and means nothing without it.
    tx.execute(
        &format!("DELETE FROM category_guess WHERE category_id IN {within}"),
        [&set],
    )?;
    for t in ["envelope_category", "trip_never"] {
        tx.execute(
            &format!(
                "UPDATE {t} SET deleted_at = {NOW_SQL} WHERE deleted_at IS NULL AND category_id IN {within}"
            ),
            [&set],
        )?;
    }
    tx.execute(
        &format!(
            "UPDATE category SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id IN {within}"
        ),
        [&set],
    )?;
    Ok(json!({ "id": a.id, "moved": moved }))
}
