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
            "INSERT INTO trip_never (category_id) VALUES (?1) \
             ON CONFLICT (category_id) DO UPDATE SET deleted_at = NULL",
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
    /// What it cost the user (positive): their part of a split, less refunds.
    pub my_minor: i64,
    /// My part that is not the trip's: lines of a category that stays out.
    pub rest_minor: i64,
    /// That part, by category.
    pub rest_by_category: Vec<(String, i64)>,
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
    /// What the trip cost the user (positive): their part of each split, less refunds.
    pub spent_minor: i64,
    /// What they paid for others on top.
    pub friends_minor: i64,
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

/// What one payment cost the user, by category, and what they paid for others.
#[derive(Default)]
struct Cost {
    by_category: Vec<(String, i64)>,
    others: i64,
    /// What was left away, by category.
    rest: Vec<(String, i64)>,
    /// Every own line has a category that stays out: nothing of it is the trip's.
    all_out: bool,
}

impl Cost {
    fn mine(&self) -> i64 {
        self.by_category.iter().map(|c| c.1).sum()
    }
}

fn add_part(to: &mut Vec<(String, i64)>, cat: &str, m: i64) {
    match to.iter_mut().find(|x| x.0 == cat) {
        Some(x) => x.1 += m,
        None => to.push((cat.into(), m)),
    }
}

/// The one rule for what a payment costs on a trip: the spending lines of the ledger
/// (a friend's part is lent, not spent), less every refund linked to it. A refund
/// pays back each part of the payment by its size. Lines of a category that is `out`
/// (it never belongs to a trip) are left away.
fn cost_of(conn: &Connection, txn: &str, out: impl Fn(&String) -> bool) -> crate::Result<Cost> {
    let mut st = conn.prepare_cached(
        "SELECT coalesce(d.category_id, ''), d.amount_minor, d.expense_minor, coalesce(d.flow, '') \
         FROM d_txn d WHERE d.txn_id = ?1 \
         UNION ALL \
         SELECT coalesce(d.category_id, ''), 0, d.expense_minor, 'refund' FROM refund_link f \
         JOIN d_txn d ON d.txn_id = f.refund_txn_id \
         WHERE f.purchase_txn_id = ?1 AND f.state = 'linked' AND f.deleted_at IS NULL",
    )?;
    let rows: Vec<(String, i64, i64, String)> = st
        .query_map([txn], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut c = Cost::default();
    let (mut whole, mut kept) = (0, 0);
    let mut back: Vec<(String, i64)> = Vec::new();
    for (cat, amount, expense, flow) in rows {
        if flow == "lent" {
            c.others -= amount;
            whole -= amount;
            continue;
        }
        if flow == "refund" {
            back.push((cat, expense));
            continue;
        }
        // Own money moved elsewhere is no spending, but a person who puts it in the
        // trip by hand says that it is (cash taken out for the trip).
        let cost = if flow == "transfer" && expense == 0 {
            -amount
        } else {
            expense
        };
        whole += cost;
        if out(&cat) {
            add_part(&mut c.rest, &cat, cost);
            c.all_out = c.by_category.is_empty();
            continue;
        }
        c.all_out = false;
        kept += cost;
        c.by_category.push((cat, cost));
    }
    let friends = c.others;
    let left = c.rest.clone();
    let away: i64 = left.iter().map(|x| x.1).sum();
    for (cat, r) in back {
        let part = |of: i64| {
            if whole == 0 {
                return 0;
            }
            (r as i128 * of as i128 / whole as i128) as i64
        };
        let theirs = part(friends);
        // With nothing left away, my part is the exact rest: no paisa is lost.
        let mine = if kept + friends == whole {
            r - theirs
        } else {
            part(kept)
        };
        c.others += theirs;
        // Each category that was left away gets its part back; the last one takes the odd paisa.
        let mut more = r - theirs - mine;
        for (i, (cat, size)) in left.iter().enumerate() {
            let p = if i + 1 == left.len() || away == 0 {
                more
            } else {
                ((r - theirs - mine) as i128 * *size as i128 / away as i128) as i64
            };
            add_part(&mut c.rest, cat, p);
            more -= p;
        }
        c.by_category.push((cat, mine));
    }
    Ok(c)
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
    let parent: std::collections::HashMap<String, String> = conn
        .prepare("SELECT id, parent_id FROM category WHERE parent_id IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    // A category stands for its subcategories too.
    let is_never =
        |c: &String| never.contains(c) || parent.get(c).is_some_and(|p| never.contains(p));
    // Rent and subscriptions go on without the trip, unless the user counts them.
    let count_recurring: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM setting WHERE key = 'trip.count_recurring' AND value = 'true' AND deleted_at IS NULL)",
        [],
        |r| r.get(0),
    )?;
    let recurring = if count_recurring {
        Default::default()
    } else {
        crate::recurring::paid(conn)?
    };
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
        let (mut spent, mut friends) = (0, 0);
        let mut cats: std::collections::BTreeMap<String, i64> = Default::default();
        for (tid, day, amt, text, cat, mode, transfer) in rows {
            let how = match mode.as_deref() {
                Some("add") => "add",
                Some("rule") => "rule",
                Some("remove") => "remove",
                _ if transfer || recurring.contains(&tid) => continue,
                _ => "date",
            };
            // Only what joined by its date leaves lines away: a payment that the user or
            // their rule put in counts in full.
            let cost = cost_of(conn, &tid, |c| how == "date" && is_never(c))?;
            if cost.all_out {
                continue;
            }
            let cat = match cat {
                Some(c) if how == "date" && is_never(&c) => {
                    cost.by_category.first().map(|c| c.0.clone())
                }
                c => c,
            };
            let mine = cost.mine();
            let rest = cost.rest;
            if how != "remove" {
                spent += mine;
                friends += cost.others;
                for (c, m) in cost.by_category {
                    *cats.entry(c).or_default() += m;
                }
            }
            txns.push(TripTxn {
                id: tid,
                booked_on: day,
                amount_minor: amt,
                my_minor: mine,
                rest_minor: rest.iter().map(|x| x.1).sum(),
                rest_by_category: rest,
                text,
                category_id: cat,
                how: how.into(),
            });
        }
        let mut by_category: Vec<(String, i64)> = cats.into_iter().filter(|c| c.1 != 0).collect();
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
            friends_minor: friends,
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
                .map(|x| x.my_minor)
                .sum();
            (s > 0).then_some((t.name, s))
        })
        .collect())
}
