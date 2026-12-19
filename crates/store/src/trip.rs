//! Trips (the widget's trips): payments in a trip's dates join it by
//! themselves, so a trip's spending is seen on its own. The owner takes a
//! payment out, adds one from outside the dates, or says a category never
//! belongs to a trip (rent, SIPs).

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::Date;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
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
    pub start_on: String,
    pub end_on: String,
    #[serde(default)]
    pub place: Option<String>,
    #[serde(default)]
    pub budget_minor: Option<i64>,
    #[serde(default)]
    pub note: Option<String>,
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub trip_id: String,
    pub txn_id: String,
    /// add, remove, or auto (back to "by its date").
    pub mode: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Never {
    pub category_id: String,
    pub never: bool,
}

fn check(f: &Fields) -> R<(String, Option<String>, Option<String>)> {
    let name = f.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(rejected("give the trip a name (up to 80 letters)"));
    }
    let (Some(a), Some(b)) = (Date::parse(&f.start_on), Date::parse(&f.end_on)) else {
        return Err(rejected("dates: use YYYY-MM-DD"));
    };
    if a > b {
        return Err(rejected("the trip ends before it starts"));
    }
    if f.budget_minor.is_some_and(|b| b < 0) {
        return Err(rejected("the budget cannot be negative"));
    }
    let clean = |s: &Option<String>, max: usize| {
        s.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(max).collect::<String>())
    };
    Ok((name, clean(&f.place, 80), clean(&f.note, 500)))
}

/// `trip.add`.
pub fn add(tx: &Transaction, f: &Fields) -> R<Value> {
    let (name, place, note) = check(f)?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO trip (id, name, place, start_on, end_on, budget_minor, note, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, name, place, f.start_on, f.end_on, f.budget_minor, note],
    )?;
    Ok(json!({ "id": id }))
}

/// `trip.update`.
pub fn update(tx: &Transaction, a: &Update) -> R<Value> {
    let (name, place, note) = check(&a.f)?;
    let n = tx.execute(
        &format!(
            "UPDATE trip SET name = ?2, place = ?3, start_on = ?4, end_on = ?5, budget_minor = ?6, note = ?7, \
             updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"
        ),
        params![a.id, name, place, a.f.start_on, a.f.end_on, a.f.budget_minor, note],
    )?;
    if n == 0 {
        return Err(rejected("no such trip"));
    }
    Ok(json!({ "id": a.id }))
}

/// `trip.remove`.
pub fn remove(tx: &Transaction, a: &Id) -> R<Value> {
    let n = tx.execute(
        &format!("UPDATE trip SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        [&a.id],
    )?;
    if n == 0 {
        return Err(rejected("no such trip"));
    }
    Ok(json!({ "id": a.id }))
}

/// `trip.member`: take a payment out of a trip, add one, or go back to its date.
pub fn member(tx: &Transaction, a: &Member) -> R<Value> {
    let live: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM trip WHERE id = ?1 AND deleted_at IS NULL",
            [&a.trip_id],
            |r| r.get(0),
        )
        .optional()?;
    if live.is_none() {
        return Err(rejected("no such trip"));
    }
    let t: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM txn WHERE id = ?1 AND deleted_at IS NULL",
            [&a.txn_id],
            |r| r.get(0),
        )
        .optional()?;
    if t.is_none() {
        return Err(rejected("no such payment"));
    }
    match a.mode.as_str() {
        "add" | "remove" => {
            tx.execute(
                "INSERT INTO trip_member (trip_id, txn_id, mode) VALUES (?1, ?2, ?3) \
                 ON CONFLICT (trip_id, txn_id) DO UPDATE SET mode = excluded.mode, deleted_at = NULL",
                params![a.trip_id, a.txn_id, a.mode],
            )?;
        }
        "auto" => {
            tx.execute(
                &format!("UPDATE trip_member SET deleted_at = {NOW_SQL} WHERE trip_id = ?1 AND txn_id = ?2"),
                params![a.trip_id, a.txn_id],
            )?;
        }
        _ => return Err(rejected("mode: add, remove or auto")),
    }
    Ok(json!({ "trip_id": a.trip_id }))
}

/// `trip.never`: a category that never joins a trip by its date.
pub fn never(tx: &Transaction, a: &Never) -> R<Value> {
    if a.never {
        tx.execute(
            "INSERT OR IGNORE INTO trip_never (category_id) VALUES (?1)",
            [&a.category_id],
        )?;
    } else {
        tx.execute(
            &format!("UPDATE trip_never SET deleted_at = {NOW_SQL} WHERE category_id = ?1"),
            [&a.category_id],
        )?;
    }
    Ok(json!({ "category_id": a.category_id }))
}

#[derive(Debug, Serialize)]
pub struct TripTxn {
    pub id: String,
    pub booked_on: String,
    pub amount_minor: i64,
    pub text: String,
    pub category_id: Option<String>,
    /// date (joined by its date), add (added by hand), remove (taken out).
    pub how: String,
}

#[derive(Debug, Serialize)]
pub struct TripView {
    pub id: String,
    pub name: String,
    pub place: Option<String>,
    pub start_on: String,
    pub end_on: String,
    pub budget_minor: Option<i64>,
    pub note: Option<String>,
    /// Money out on the trip (positive).
    pub spent_minor: i64,
    /// Spending by category id ("" when none).
    pub by_category: Vec<(String, i64)>,
    pub txns: Vec<TripTxn>,
    /// The category ids in `by_category` that are what a trip costs (travel, stay,
    /// food out); the rest were also bought in the trip's dates.
    pub cost_categories: Vec<String>,
    /// Where the trip stands on the day asked for; only from [`list_on`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<pennywise_core::trip::Progress>,
}

type TripRow = (
    String,
    String,
    Option<String>,
    String,
    String,
    Option<i64>,
    Option<String>,
);

/// Every trip, newest first, with its payments (taken-out ones listed too).
pub fn list(conn: &Connection) -> crate::Result<(Vec<TripView>, Vec<String>)> {
    list_on(conn, None)
}

/// [`list`], and with `today` each trip's [`Progress`](pennywise_core::trip::Progress).
pub fn list_on(
    conn: &Connection,
    today: Option<pennywise_core::calendar::Date>,
) -> crate::Result<(Vec<TripView>, Vec<String>)> {
    // A category's top-level name, to tell trip costs from other spending.
    let top: std::collections::HashMap<String, String> = conn
        .prepare(
            "SELECT c.id, coalesce(p.name, c.name) FROM category c \
             LEFT JOIN category p ON p.id = c.parent_id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let never: Vec<String> = conn
        .prepare("SELECT category_id FROM trip_never WHERE deleted_at IS NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let trips: Vec<TripRow> = conn
        .prepare(
            "SELECT id, name, place, start_on, end_on, budget_minor, note FROM trip \
             WHERE deleted_at IS NULL ORDER BY start_on DESC",
        )?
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
        .collect::<rusqlite::Result<_>>()?;
    let mut st = conn.prepare(
        "SELECT t.id, t.booked_on, t.amount_minor, t.text, \
         (SELECT d.category_id FROM d_txn d WHERE d.txn_id = t.id AND coalesce(d.flow, '') <> 'lent' ORDER BY d.line_no LIMIT 1), \
         coalesce(m.mode, CASE WHEN h.trip_id IS NOT NULL THEN 'rule' END), \
         EXISTS (SELECT 1 FROM d_txn d WHERE d.txn_id = t.id AND d.flow = 'transfer') \
         FROM txn t LEFT JOIN trip_member m ON m.trip_id = ?1 AND m.txn_id = t.id AND m.deleted_at IS NULL \
         LEFT JOIN d_rule_hit h ON h.txn_id = t.id AND h.trip_id = ?1 \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' AND t.amount_minor < 0 \
         AND ((t.booked_on BETWEEN ?2 AND ?3) OR m.mode = 'add' OR h.trip_id IS NOT NULL) \
         ORDER BY t.booked_on, t.id",
    )?;
    let mut out = Vec::new();
    for (id, name, place, start_on, end_on, budget_minor, note) in trips {
        let rows = st
            .query_map(params![id, start_on, end_on], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, bool>(6)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut txns = Vec::new();
        let mut spent = 0;
        let mut cats: std::collections::BTreeMap<String, i64> = Default::default();
        for (tid, day, amt, text, cat, mode, transfer) in rows {
            let how = match mode.as_deref() {
                Some("add") => "add",
                Some("rule") => "rule",
                Some("remove") => "remove",
                _ if transfer || cat.as_ref().is_some_and(|c| never.contains(c)) => continue,
                _ => "date",
            };
            if how != "remove" {
                spent += -amt;
                *cats.entry(cat.clone().unwrap_or_default()).or_default() += -amt;
            }
            txns.push(TripTxn {
                id: tid,
                booked_on: day,
                amount_minor: amt,
                text,
                category_id: cat,
                how: how.into(),
            });
        }
        let mut by_category: Vec<(String, i64)> = cats.into_iter().collect();
        by_category.sort_by_key(|c| std::cmp::Reverse(c.1));
        let cost_categories = by_category
            .iter()
            .filter(|(c, _)| {
                top.get(c)
                    .is_some_and(|n| pennywise_core::trip::is_trip_cost(n))
            })
            .map(|(c, _)| c.clone())
            .collect();
        let progress = match (
            today,
            pennywise_core::calendar::Date::parse(&start_on),
            pennywise_core::calendar::Date::parse(&end_on),
        ) {
            (Some(t), Some(s), Some(e)) => {
                Some(pennywise_core::trip::progress(s, e, t, spent, budget_minor))
            }
            _ => None,
        };
        out.push(TripView {
            id,
            name,
            place,
            start_on,
            end_on,
            budget_minor,
            note,
            spent_minor: spent,
            by_category,
            txns,
            cost_categories,
            progress,
        });
    }
    Ok((out, never))
}

/// Each trip's spending inside one month (YYYY-MM), for the Home screen.
pub fn month_spent(conn: &Connection, month: &str) -> crate::Result<Vec<(String, i64)>> {
    let (trips, _) = list(conn)?;
    Ok(trips
        .into_iter()
        .filter_map(|t| {
            let s: i64 = t
                .txns
                .iter()
                .filter(|x| x.how != "remove" && x.booked_on.starts_with(month))
                .map(|x| -x.amount_minor)
                .sum();
            (s > 0).then_some((t.name, s))
        })
        .collect())
}
