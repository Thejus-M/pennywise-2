//! Savings goals (step 18): a target by a day, and how far along it is.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::Date;
use rusqlite::{Connection, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(m: &str) -> CmdError {
    CmdError::Rejected(m.into())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub name: String,
    pub target_minor: i64,
    #[serde(default)]
    pub by_on: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub saved_minor: Option<i64>,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub id: String,
    #[serde(flatten)]
    pub f: Fields,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Id {
    pub id: String,
}

fn check(tx: &Transaction, f: &Fields) -> R<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(rejected("give the goal a name (up to 80 letters)"));
    }
    if f.target_minor <= 0 {
        return Err(rejected("the target must be more than zero"));
    }
    if f.saved_minor.is_some_and(|s| s < 0) {
        return Err(rejected("the amount put by cannot be negative"));
    }
    if let Some(d) = &f.by_on
        && Date::parse(d).is_none()
    {
        return Err(rejected("by: use YYYY-MM-DD"));
    }
    if let Some(a) = &f.account_id {
        let ok: i64 = tx.query_row(
            "SELECT count(*) FROM account WHERE id = ?1 AND deleted_at IS NULL",
            [a],
            |r| r.get(0),
        )?;
        if ok == 0 {
            return Err(rejected("no such account"));
        }
    }
    Ok(name)
}

/// `goal.add`.
pub fn add(tx: &Transaction, f: &Fields) -> R<Value> {
    let name = check(tx, f)?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO goal (id, name, target_minor, by_on, account_id, saved_minor, icon, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, name, f.target_minor, f.by_on, f.account_id, f.saved_minor.unwrap_or(0), f.icon.as_deref().filter(|s| !s.is_empty())],
    )?;
    Ok(json!({ "id": id }))
}

/// `goal.update`.
pub fn update(tx: &Transaction, a: &Update) -> R<Value> {
    let name = check(tx, &a.f)?;
    let n = tx.execute(
        &format!(
            "UPDATE goal SET name = ?2, target_minor = ?3, by_on = ?4, account_id = ?5, saved_minor = ?6, icon = ?7, \
             updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"
        ),
        params![a.id, name, a.f.target_minor, a.f.by_on, a.f.account_id, a.f.saved_minor.unwrap_or(0), a.f.icon.as_deref().filter(|s| !s.is_empty())],
    )?;
    if n == 0 {
        return Err(rejected("no such goal"));
    }
    Ok(json!({ "id": a.id }))
}

/// `goal.remove`.
pub fn remove(tx: &Transaction, a: &Id) -> R<Value> {
    let n = tx.execute(
        &format!("UPDATE goal SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        [&a.id],
    )?;
    if n == 0 {
        return Err(rejected("no such goal"));
    }
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Serialize)]
pub struct GoalView {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub target_minor: i64,
    pub by_on: Option<String>,
    pub account_id: Option<String>,
    pub account_name: Option<String>,
    /// The account balance when it lives in one, else what the user put by.
    pub saved_minor: i64,
    pub pct: i64,
    pub months_left: Option<i64>,
    /// What to put by each month to make it in time.
    pub monthly_minor: Option<i64>,
}

pub fn list(conn: &Connection, today: Date) -> crate::Result<Vec<GoalView>> {
    let mut st = conn.prepare(
        "SELECT g.id, g.name, g.icon, g.target_minor, g.by_on, g.account_id, a.name, \
         CASE WHEN g.account_id IS NULL THEN g.saved_minor ELSE coalesce(b.ledger_minor, 0) END \
         FROM goal g LEFT JOIN account a ON a.id = g.account_id LEFT JOIN d_balance b ON b.account_id = g.account_id \
         WHERE g.deleted_at IS NULL ORDER BY g.by_on IS NULL, g.by_on, g.created_at",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, i64>(7)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(
            |(id, name, icon, target, by_on, account_id, account_name, saved)| {
                let saved = saved.max(0);
                let left = (target - saved).max(0);
                let months_left = by_on.as_deref().and_then(Date::parse).map(|d| {
                    let idx = |x: Date| i64::from(x.year()) * 12 + i64::from(x.month());
                    (idx(d) - idx(today)).max(0)
                });
                GoalView {
                    id,
                    name,
                    icon,
                    target_minor: target,
                    by_on,
                    account_id,
                    account_name,
                    saved_minor: saved,
                    pct: (saved * 100 / target).min(100),
                    monthly_minor: months_left.map(|m| left / m.max(1)),
                    months_left,
                }
            },
        )
        .collect())
}
