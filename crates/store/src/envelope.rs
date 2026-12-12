//! Envelopes (the widget's money plan): each month gives each envelope an
//! amount; spending in the envelope's categories comes out of it.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

type R<T> = Result<T, CmdError>;

fn rejected(m: &str) -> CmdError {
    CmdError::Rejected(m.into())
}

pub const GROUPS: [&str; 4] = ["fixed", "living", "lifestyle", "goals"];

/// The widget's first plan, on the built-in category keys.
const DEFAULTS: &[(&str, &str, &[&str])] = &[
    ("Rent & home", "fixed", &["housing"]),
    ("Bills & utilities", "fixed", &["bills"]),
    ("Subscriptions", "fixed", &["subscriptions"]),
    ("Loans & EMI", "fixed", &["loan_cost"]),
    ("Groceries", "living", &["groceries"]),
    ("Transport", "living", &["transport", "vehicle"]),
    ("Health", "living", &["health", "insurance"]),
    ("Personal care", "living", &["personal"]),
    ("Food out", "lifestyle", &["food_out"]),
    ("Shopping", "lifestyle", &["shopping"]),
    ("Fun", "lifestyle", &["entertainment", "fitness"]),
    ("Gifts", "lifestyle", &["family"]),
    ("Other", "lifestyle", &["education", "fees", "misc", "tax"]),
    ("Investments (SIPs)", "goals", &[]),
    ("Emergency fund", "goals", &[]),
    ("Travel", "goals", &["travel"]),
    ("Gadgets & repairs", "goals", &[]),
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Set {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub group: String,
    #[serde(default)]
    pub category_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Id {
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assign {
    pub month: String,
    /// Envelope id to amount (paise); 0 clears it.
    pub amounts: HashMap<String, i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub month: String,
    pub from: String,
    pub to: String,
    pub amount_minor: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seed {}

fn month_ok(m: &str) -> R<()> {
    let ok = m.len() == 7
        && m.as_bytes()[4] == b'-'
        && m[..4].parse::<u16>().is_ok()
        && m[5..].parse::<u8>().is_ok_and(|x| (1..=12).contains(&x));
    if ok {
        Ok(())
    } else {
        Err(rejected("month: use YYYY-MM"))
    }
}

fn live(tx: &Transaction, id: &str) -> R<()> {
    let x: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM envelope WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    x.map(|_| ()).ok_or_else(|| rejected("no such envelope"))
}

fn put_categories(tx: &Transaction, id: &str, cats: &[String]) -> R<()> {
    tx.execute(
        &format!("UPDATE envelope_category SET deleted_at = {NOW_SQL} WHERE envelope_id = ?1 AND deleted_at IS NULL"),
        [id],
    )?;
    for c in cats {
        let ok: Option<i64> = tx
            .query_row("SELECT 1 FROM category WHERE id = ?1", [c], |r| r.get(0))
            .optional()?;
        if ok.is_none() {
            return Err(rejected("no such category"));
        }
        // A category leaves any other envelope.
        tx.execute(
            "INSERT INTO envelope_category (category_id, envelope_id) VALUES (?1, ?2) \
             ON CONFLICT (category_id) DO UPDATE SET envelope_id = excluded.envelope_id, deleted_at = NULL",
            params![c, id],
        )?;
    }
    Ok(())
}

/// `envelope.set`: make an envelope, or change its name, group, categories.
pub fn set(tx: &Transaction, a: &Set) -> R<Value> {
    let name = a.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(rejected("give the envelope a name (up to 60 letters)"));
    }
    if !GROUPS.contains(&a.group.as_str()) {
        return Err(rejected("group: fixed, living, lifestyle or goals"));
    }
    let id = match &a.id {
        Some(id) => {
            live(tx, id)?;
            tx.execute(
                &format!(
                    "UPDATE envelope SET name = ?2, grp = ?3, updated_at = {NOW_SQL} WHERE id = ?1"
                ),
                params![id, name, a.group],
            )?;
            id.clone()
        }
        None => {
            let id = new_id();
            tx.execute(
                &format!(
                    "INSERT INTO envelope (id, name, grp, sort, created_at, updated_at) VALUES \
                     (?1, ?2, ?3, (SELECT coalesce(max(sort), -1) + 1 FROM envelope), {NOW_SQL}, {NOW_SQL})"
                ),
                params![id, name, a.group],
            )?;
            id
        }
    };
    put_categories(tx, &id, &a.category_ids)?;
    Ok(json!({ "id": id }))
}

/// `envelope.remove`.
pub fn remove(tx: &Transaction, a: &Id) -> R<Value> {
    live(tx, &a.id)?;
    tx.execute(
        &format!(
            "UPDATE envelope SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        [&a.id],
    )?;
    tx.execute(
        &format!("UPDATE envelope_category SET deleted_at = {NOW_SQL} WHERE envelope_id = ?1 AND deleted_at IS NULL"),
        [&a.id],
    )?;
    Ok(json!({ "id": a.id }))
}

fn put_month(tx: &Transaction, id: &str, month: &str, amount: i64) -> R<()> {
    tx.execute(
        "INSERT INTO envelope_month (envelope_id, month, assigned_minor) VALUES (?1, ?2, ?3) \
         ON CONFLICT (envelope_id, month) DO UPDATE SET assigned_minor = excluded.assigned_minor, deleted_at = NULL",
        params![id, month, amount],
    )?;
    Ok(())
}

fn assigned(tx: &Transaction, id: &str, month: &str) -> R<i64> {
    Ok(tx
        .query_row(
            "SELECT assigned_minor FROM envelope_month WHERE envelope_id = ?1 AND month = ?2 AND deleted_at IS NULL",
            params![id, month],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0))
}

/// `envelope.assign`: what a month gives each envelope.
pub fn assign(tx: &Transaction, a: &Assign) -> R<Value> {
    month_ok(&a.month)?;
    for (id, amt) in &a.amounts {
        if *amt < 0 {
            return Err(rejected("an amount cannot be negative"));
        }
        live(tx, id)?;
        put_month(tx, id, &a.month, *amt)?;
    }
    Ok(json!({ "month": a.month }))
}

/// `envelope.move`: move money between two envelopes of a month (never below 0).
pub fn r#move(tx: &Transaction, a: &Move) -> R<Value> {
    month_ok(&a.month)?;
    live(tx, &a.from)?;
    live(tx, &a.to)?;
    if a.from == a.to || a.amount_minor <= 0 {
        return Err(rejected("pick two envelopes and an amount"));
    }
    let have = assigned(tx, &a.from, &a.month)?;
    let p = a.amount_minor.min(have);
    if p <= 0 {
        return Err(rejected("that envelope has nothing to move this month"));
    }
    put_month(tx, &a.from, &a.month, have - p)?;
    let to = assigned(tx, &a.to, &a.month)?;
    put_month(tx, &a.to, &a.month, to + p)?;
    Ok(json!({ "moved_minor": p }))
}

/// `envelope.seed`: the widget's first plan, when there are no envelopes yet.
pub fn seed(tx: &Transaction, _: &Seed) -> R<Value> {
    let n: i64 = tx.query_row(
        "SELECT count(*) FROM envelope WHERE deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    if n > 0 {
        return Ok(json!({ "made": 0 }));
    }
    for (name, grp, keys) in DEFAULTS {
        let mut cats = Vec::new();
        for k in *keys {
            if let Some(id) = tx
                .query_row(
                    "SELECT id FROM category WHERE key = ?1 AND archived_at IS NULL",
                    [k],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
            {
                cats.push(id);
            }
        }
        set(
            tx,
            &Set {
                id: None,
                name: (*name).into(),
                group: (*grp).into(),
                category_ids: cats,
            },
        )?;
    }
    Ok(json!({ "made": DEFAULTS.len() }))
}

#[derive(Debug, Serialize)]
pub struct EnvelopeView {
    pub id: String,
    pub name: String,
    pub group: String,
    pub category_ids: Vec<String>,
    pub assigned_minor: i64,
    /// Spent this month from its categories (and their sub-categories); refunds lower it.
    pub spent_minor: i64,
    pub left_minor: i64,
}

#[derive(Debug, Serialize)]
pub struct Plan {
    pub month: String,
    pub envelopes: Vec<EnvelopeView>,
    pub income_minor: i64,
    pub assigned_minor: i64,
    /// Income not yet given to an envelope.
    pub to_assign_minor: i64,
    /// Spending in categories no envelope holds.
    pub outside_minor: i64,
}

/// The plan for one month (YYYY-MM).
pub fn view(conn: &Connection, month: &str) -> crate::Result<Plan> {
    let envs: Vec<(String, String, String)> = conn
        .prepare("SELECT id, name, grp FROM envelope WHERE deleted_at IS NULL ORDER BY sort, name")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut cat_env: HashMap<String, String> = HashMap::new();
    for row in conn
        .prepare("SELECT category_id, envelope_id FROM envelope_category WHERE deleted_at IS NULL")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
    {
        let (c, e) = row?;
        cat_env.insert(c, e);
    }
    let parent: HashMap<String, Option<String>> = conn
        .prepare("SELECT id, parent_id FROM category")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    // A sub-category goes to its own envelope, else to its parent's.
    let env_of = |c: &str| -> Option<String> {
        cat_env.get(c).cloned().or_else(|| {
            parent
                .get(c)
                .cloned()
                .flatten()
                .and_then(|p| cat_env.get(&p).cloned())
        })
    };
    let mut spent: HashMap<String, i64> = HashMap::new();
    let mut outside = 0;
    let mut income = 0;
    let mut st = conn.prepare(
        "SELECT flow, category_id, sum(amount_minor) FROM d_txn \
         WHERE month = ?1 AND flow IN ('expense', 'refund', 'income') GROUP BY 1, 2",
    )?;
    for row in st.query_map([month], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })? {
        let (flow, cat, amt) = row?;
        if flow == "income" {
            income += amt;
            continue;
        }
        match cat.as_deref().and_then(env_of) {
            Some(e) => *spent.entry(e).or_default() += -amt,
            None => outside += -amt,
        }
    }
    let mut months: HashMap<String, i64> = HashMap::new();
    for row in conn
        .prepare("SELECT envelope_id, assigned_minor FROM envelope_month WHERE month = ?1 AND deleted_at IS NULL")?
        .query_map([month], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
    {
        let (e, a) = row?;
        months.insert(e, a);
    }
    let mut total = 0;
    let envelopes = envs
        .into_iter()
        .map(|(id, name, group)| {
            let a = months.get(&id).copied().unwrap_or(0);
            let s = spent.get(&id).copied().unwrap_or(0);
            total += a;
            let mut category_ids: Vec<String> = cat_env
                .iter()
                .filter(|(_, e)| **e == id)
                .map(|(c, _)| c.clone())
                .collect();
            category_ids.sort();
            EnvelopeView {
                id,
                name,
                group,
                category_ids,
                assigned_minor: a,
                spent_minor: s,
                left_minor: a - s,
            }
        })
        .collect();
    Ok(Plan {
        month: month.into(),
        envelopes,
        income_minor: income,
        assigned_minor: total,
        to_assign_minor: income - total,
        outside_minor: outside,
    })
}
