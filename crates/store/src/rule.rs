//! The user's custom rules: commands, the list view, and a read-only preview.
//!
//! Matching and checking are in `pennywise_core::rule`; `derive` applies the first
//! matching rule to each payment. A rule edit is one command, so it has history and undo.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::rule::{Facts, Miss, Rule};
use rusqlite::{Connection, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(m: &str) -> CmdError {
    CmdError::Rejected(m.into())
}

#[derive(Debug, Deserialize)]
pub struct Fields {
    pub name: String,
    /// true: the rule works on payments saved from now on; false: on all payments, old ones too.
    #[serde(default)]
    pub from_now: bool,
    #[serde(flatten)]
    pub rule: Rule,
}

#[derive(Debug, Deserialize)]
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
pub struct Enable {
    pub id: String,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub id: String,
    /// -1 up (earlier), 1 down (later).
    pub by: i64,
}

fn check(tx: &Transaction, f: &Fields) -> R<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(rejected("The name must be 1 to 80 letters."));
    }
    f.rule.check().map_err(rejected)?;
    let a = &f.rule.act;
    let exists = |sql: &str, id: &str| -> R<bool> {
        Ok(tx.query_row(sql, [id], |r| r.get::<_, i64>(0))? > 0)
    };
    if let Some(c) = &a.category_id
        && !exists(
            "SELECT count(*) FROM category WHERE id = ?1 AND deleted_at IS NULL",
            c,
        )?
    {
        return Err(rejected("No such category."));
    }
    if let Some(t) = &a.trip_id
        && !exists(
            "SELECT count(*) FROM trip WHERE id = ?1 AND deleted_at IS NULL",
            t,
        )?
    {
        return Err(rejected("No such trip."));
    }
    if let Some(s) = &a.income_source_id
        && !exists(
            "SELECT count(*) FROM income_source WHERE id = ?1 AND deleted_at IS NULL",
            s,
        )?
    {
        return Err(rejected("No such income source."));
    }
    for id in &f.rule.cond.account_ids {
        if !exists(
            "SELECT count(*) FROM account WHERE id = ?1 AND deleted_at IS NULL",
            id,
        )? {
            return Err(rejected("No such account."));
        }
    }
    if let Some(fl) = &a.flow
        && fl.parse::<pennywise_core::flow::Flow>().is_err()
    {
        return Err(rejected("Unknown kind of payment."));
    }
    Ok(name)
}

fn json_of(tx: &Transaction, f: &Fields) -> R<(String, String)> {
    let mut cond = f.rule.cond.clone();
    cond.added_after = if f.from_now {
        Some(tx.query_row(&format!("SELECT {NOW_SQL}"), [], |r| r.get::<_, String>(0))?)
    } else {
        None
    };
    Ok((
        serde_json::to_string(&cond)?,
        serde_json::to_string(&f.rule.act)?,
    ))
}

/// `rule.add`: at the end of the list.
pub fn add(tx: &Transaction, f: &Fields) -> R<Value> {
    let name = check(tx, f)?;
    let (cond, act) = json_of(tx, f)?;
    let pos: i64 = tx.query_row(
        "SELECT coalesce(max(position) + 1, 0) FROM custom_rule WHERE deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO custom_rule (id, name, position, cond, act, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, name, pos, cond, act],
    )?;
    Ok(json!({ "id": id }))
}

/// `rule.update`.
pub fn update(tx: &Transaction, a: &Update) -> R<Value> {
    let name = check(tx, &a.f)?;
    let (mut cond, act) = json_of(tx, &a.f)?;
    if a.f.from_now {
        cond = tx.query_row(
            "SELECT json_set(?2, '$.added_after', coalesce(json_extract(cond, '$.added_after'), json_extract(?2, '$.added_after'))) \
             FROM custom_rule WHERE id = ?1",
            params![a.id, cond],
            |r| r.get(0),
        )?;
    }
    let n = tx.execute(
        &format!(
            "UPDATE custom_rule SET name = ?2, cond = ?3, act = ?4, updated_at = {NOW_SQL} \
             WHERE id = ?1 AND deleted_at IS NULL"
        ),
        params![a.id, name, cond, act],
    )?;
    if n == 0 {
        return Err(rejected("No such rule."));
    }
    Ok(json!({ "id": a.id }))
}

/// `rule.remove`: the rule goes; payments keep nothing from it (they are worked out again).
pub fn remove(tx: &Transaction, a: &Id) -> R<Value> {
    let n = tx.execute(
        &format!("UPDATE custom_rule SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        [&a.id],
    )?;
    if n == 0 {
        return Err(rejected("No such rule."));
    }
    Ok(json!({ "id": a.id }))
}

/// `rule.enable`.
pub fn enable(tx: &Transaction, a: &Enable) -> R<Value> {
    let n = tx.execute(
        &format!("UPDATE custom_rule SET enabled = ?2, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        params![a.id, a.enabled],
    )?;
    if n == 0 {
        return Err(rejected("No such rule."));
    }
    Ok(json!({ "id": a.id }))
}

/// `rule.move`: swap places with the neighbour above or below.
pub fn move_by(tx: &Transaction, a: &Move) -> R<Value> {
    let ids: Vec<String> = tx
        .prepare(
            "SELECT id FROM custom_rule WHERE deleted_at IS NULL ORDER BY position, created_at, id",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let Some(i) = ids.iter().position(|x| *x == a.id) else {
        return Err(rejected("No such rule."));
    };
    let j = i as i64 + a.by.signum();
    if j < 0 || j >= ids.len() as i64 {
        return Ok(json!({ "id": a.id }));
    }
    let mut order = ids;
    order.swap(i, j as usize);
    // Write every position (they may have gaps or ties); a row is touched only when it changes.
    for (pos, id) in order.iter().enumerate() {
        tx.execute(
            &format!("UPDATE custom_rule SET position = ?2, updated_at = {NOW_SQL} WHERE id = ?1 AND position <> ?2"),
            params![id, pos as i64],
        )?;
    }
    Ok(json!({ "id": a.id }))
}

/// Every name a payment has for a rule, one on each line. The one on the screen is among them: the
/// user writes the rule from what the screen says.
pub(crate) fn names(institution: &str, text: &str, payee: &[Option<&str>]) -> String {
    let bank = pennywise_core::display::bank_code(institution);
    let shown = pennywise_core::display::shown(bank, text).name;
    let read = pennywise_core::payee::parse(text).map(|p| p.name);
    let mut all: Vec<&str> = Vec::new();
    for n in payee
        .iter()
        .copied()
        .chain([shown.as_deref(), read.as_deref()])
        .flatten()
    {
        if !n.is_empty() && !all.contains(&n) {
            all.push(n);
        }
    }
    all.join("\n")
}

/// Enabled rules in the user's order, with their ids. A row that cannot be read is skipped.
pub fn load(conn: &Connection) -> rusqlite::Result<Vec<(String, Rule)>> {
    let mut st = conn.prepare(
        "SELECT id, cond, act FROM custom_rule WHERE deleted_at IS NULL AND enabled = 1 \
         ORDER BY position, created_at, id",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, c, a)| {
            Some((
                id,
                Rule {
                    cond: serde_json::from_str(&c).ok()?,
                    act: serde_json::from_str(&a).ok()?,
                },
            ))
        })
        .collect())
}

#[derive(Debug, Serialize)]
pub struct RuleView {
    pub id: String,
    pub name: String,
    pub position: i64,
    pub enabled: bool,
    pub rule: Rule,
    /// Payments this rule decides today.
    pub matches: i64,
    /// Its category was removed: the user has to choose another one.
    pub broken: bool,
    /// Its category is hidden. The rule still files payments there.
    pub hidden: bool,
}

/// Every rule (also switched off), in order, with how many payments each decides.
pub fn list(conn: &Connection) -> crate::Result<Vec<RuleView>> {
    let mut st = conn.prepare(
        "SELECT r.id, r.name, r.position, r.enabled, r.cond, r.act, \
         (SELECT count(*) FROM d_rule_hit h WHERE h.rule_id = r.id), \
         json_extract(r.act, '$.category_id') IS NOT NULL AND NOT EXISTS ( \
           SELECT 1 FROM category c WHERE c.id = json_extract(r.act, '$.category_id') AND c.deleted_at IS NULL), \
         EXISTS (SELECT 1 FROM category c LEFT JOIN category p ON p.id = c.parent_id \
           WHERE c.id = json_extract(r.act, '$.category_id') AND c.deleted_at IS NULL \
           AND (c.archived_at IS NOT NULL OR p.archived_at IS NOT NULL)) \
         FROM custom_rule r WHERE r.deleted_at IS NULL ORDER BY r.position, r.created_at, r.id",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, bool>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get(6)?,
                (r.get::<_, bool>(7)?, r.get::<_, bool>(8)?),
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter_map(
            |(id, name, position, enabled, c, a, matches, (broken, hidden))| {
                Some(RuleView {
                    id,
                    name,
                    position,
                    enabled,
                    rule: Rule {
                        cond: serde_json::from_str(&c).ok()?,
                        act: serde_json::from_str(&a).ok()?,
                    },
                    matches,
                    broken,
                    hidden,
                })
            },
        )
        .collect())
}

#[derive(Debug, Serialize)]
pub struct Example {
    pub txn_id: String,
    pub text: String,
    pub amount_minor: i64,
    pub booked_on: String,
    pub category_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Preview {
    /// Payments the draft rule fits.
    pub matches: i64,
    /// Of those, ones with a category the user picked by hand (the rule leaves them).
    pub protected: i64,
    pub examples: Vec<Example>,
}

/// A payment as a rule sees it, from the tables.
struct Row {
    id: String,
    account: String,
    amount: i64,
    text: String,
    rail: String,
    on: String,
    added_at: String,
    note: String,
    bank: String,
    names: String,
    /// The category the user picked by hand.
    hand: bool,
    category: Option<String>,
}

impl Row {
    fn facts(&self) -> Facts<'_> {
        Facts {
            account_id: &self.account,
            bank: pennywise_core::display::bank_code(&self.bank),
            amount_minor: self.amount,
            text: &self.text,
            payee: &self.names,
            rail: &self.rail,
            date: &self.on,
            added_at: &self.added_at,
            note: &self.note,
        }
    }
}

/// Every payment, newest first, or only one.
fn rows(conn: &Connection, only: Option<&str>) -> R<Vec<Row>> {
    let mut st = conn.prepare(
        "SELECT t.id, t.account_id, t.amount_minor, t.text, t.rail, t.booked_on, t.created_at, \
         coalesce(u.note, ''), coalesce(a.institution, a.name), \
         (SELECT p.name FROM payee p WHERE p.id = u.payee_id), \
         (SELECT p.name FROM d_txn d JOIN payee p ON p.id = d.payee_id WHERE d.txn_id = t.id ORDER BY d.line_no LIMIT 1), \
         u.category_id IS NOT NULL, \
         (SELECT d.category_id FROM d_txn d WHERE d.txn_id = t.id ORDER BY d.line_no LIMIT 1) \
         FROM txn t JOIN account a ON a.id = t.account_id \
         LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' \
         AND (?1 IS NULL OR t.id = ?1) \
         ORDER BY t.booked_on DESC, t.id DESC",
    )?;
    let rows = st
        .query_map([only], |r| {
            let (text, bank): (String, String) = (r.get(3)?, r.get(8)?);
            let (picked, known): (Option<String>, Option<String>) = (r.get(9)?, r.get(10)?);
            Ok(Row {
                id: r.get(0)?,
                account: r.get(1)?,
                amount: r.get(2)?,
                names: names(&bank, &text, &[picked.as_deref(), known.as_deref()]),
                text,
                rail: r.get(4)?,
                on: r.get(5)?,
                added_at: r.get(6)?,
                note: r.get(7)?,
                bank,
                hand: r.get(11)?,
                category: r.get(12)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// What a draft rule would match among today's payments. Reads only.
pub fn preview(conn: &Connection, rule: &Rule) -> R<Preview> {
    rule.check().map_err(rejected)?;
    let mut out = Preview {
        matches: 0,
        protected: 0,
        examples: Vec::new(),
    };
    for row in rows(conn, None)? {
        if !rule.matches(&row.facts()) {
            continue;
        }
        out.matches += 1;
        out.protected += i64::from(row.hand);
        if out.examples.len() < 5 {
            out.examples.push(Example {
                txn_id: row.id,
                text: row.text,
                amount_minor: row.amount,
                booked_on: row.on,
                category_id: row.category,
            });
        }
    }
    Ok(out)
}

/// A rule that nearly fits a payment, and the one condition that stops it.
#[derive(Debug, Serialize)]
pub struct WhyNot {
    pub rule_id: String,
    pub name: String,
    pub miss: Miss,
}

/// The rules that would give this payment a category but for one condition. Only for a payment
/// that has none, or only the AI's, and that a rule may file (no transfer, refund or split).
/// None: there is no such payment.
pub fn why_not(conn: &Connection, txn_id: &str) -> crate::Result<Option<Vec<WhyNot>>> {
    let Some(row) = rows(conn, Some(txn_id))
        .map_err(|e| crate::Error::Invalid(e.to_string()))?
        .pop()
    else {
        return Ok(None);
    };
    let open: bool = conn.query_row(
        "SELECT count(*) = 1 AND sum(d.category_id IS NULL OR (d.cat_source = 'guess' AND NOT d.reviewed)) = 1 \
         AND sum(coalesce(d.flow, '') IN ('transfer', 'refund')) = 0 \
         AND NOT EXISTS (SELECT 1 FROM txn_alloc x WHERE x.txn_id = ?1 AND x.deleted_at IS NULL) \
         FROM d_txn d WHERE d.txn_id = ?1",
        [txn_id],
        |r| Ok(r.get::<_, Option<bool>>(0)?.unwrap_or(false)),
    )?;
    if !open {
        return Ok(Some(Vec::new()));
    }
    let f = row.facts();
    let near = list(conn)?
        .into_iter()
        .filter(|r| r.enabled && !r.broken && r.rule.act.category_id.is_some())
        .filter_map(|r| {
            Some(WhyNot {
                miss: r.rule.near(&f)?,
                rule_id: r.id,
                name: r.name,
            })
        })
        .take(3)
        .collect();
    Ok(Some(near))
}
