//! Recurring payments (build step 14): the series the user tracks, their
//! state this cycle, and series found in the bank lines.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::Date;
use pennywise_core::recurring::{self as core, Cadence, Seen};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

const KINDS: [&str; 8] = [
    "bill",
    "subscription",
    "rent",
    "emi",
    "sip",
    "insurance",
    "income",
    "other",
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub name: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub payee_id: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub category_id: Option<String>,
    pub amount_minor: i64,
    #[serde(default)]
    pub tolerance_pct: Option<i64>,
    pub cadence: String,
    pub start_on: String,
    #[serde(default)]
    pub note: Option<String>,
}

fn check(tx: &Transaction, f: &Fields) -> R<(String, String, String)> {
    let name = f.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(rejected("a name has 1 to 80 letters"));
    }
    let kind = f.kind.clone().unwrap_or_else(|| "bill".into());
    if !KINDS.contains(&kind.as_str()) {
        return Err(rejected("unknown kind"));
    }
    let c = Cadence::parse(&f.cadence)
        .ok_or_else(|| rejected("cadence: weekly, monthly, quarterly or yearly"))?;
    let start = Date::parse(&f.start_on).ok_or_else(|| rejected("start_on: use YYYY-MM-DD"))?;
    if f.amount_minor == 0 {
        return Err(rejected("the amount cannot be ₹0"));
    }
    if let Some(p) = &f.payee_id {
        let ok: bool = tx.query_row("SELECT count(*) > 0 FROM payee WHERE id = ?1", [p], |r| {
            r.get(0)
        })?;
        if !ok {
            return Err(rejected("no such payee"));
        }
    }
    if let Some(a) = &f.account_id {
        let ok: bool = tx.query_row(
            "SELECT count(*) > 0 FROM account WHERE id = ?1 AND deleted_at IS NULL",
            [a],
            |r| r.get(0),
        )?;
        if !ok {
            return Err(rejected("no such account"));
        }
    }
    if let Some(cat) = &f.category_id {
        let ok: bool = tx.query_row(
            "SELECT count(*) > 0 FROM category WHERE id = ?1",
            [cat],
            |r| r.get(0),
        )?;
        if !ok {
            return Err(rejected("no such category"));
        }
    }
    Ok((name, kind, format!("{}|{}", c.as_str(), start)))
}

/// `recurring.add`.
pub fn add(tx: &Transaction, f: &Fields) -> R<Value> {
    let (name, kind, cs) = check(tx, f)?;
    let (cadence, start) = cs.split_once('|').unwrap();
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO recurring (id, name, kind, payee_id, account_id, category_id, amount_minor, tolerance_pct, \
             cadence, start_on, note, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, name, kind, f.payee_id, f.account_id, f.category_id, f.amount_minor, f.tolerance_pct.unwrap_or(15), cadence, start, f.note],
    )?;
    Ok(json!({ "id": id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub id: String,
    #[serde(flatten)]
    pub f: Fields,
}

/// `recurring.update`.
pub fn update(tx: &Transaction, a: &Update) -> R<Value> {
    let (name, kind, cs) = check(tx, &a.f)?;
    let (cadence, start) = cs.split_once('|').unwrap();
    let n = tx.execute(
        &format!(
            "UPDATE recurring SET name = ?2, kind = ?3, payee_id = ?4, account_id = ?5, category_id = ?6, amount_minor = ?7, \
             tolerance_pct = ?8, cadence = ?9, start_on = ?10, note = ?11, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"
        ),
        params![a.id, name, kind, a.f.payee_id, a.f.account_id, a.f.category_id, a.f.amount_minor, a.f.tolerance_pct.unwrap_or(15), cadence, start, a.f.note],
    )?;
    if n == 0 {
        return Err(rejected("no such recurring payment"));
    }
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct End {
    pub id: String,
    /// The day it ended; null resumes it.
    pub ended_on: Option<String>,
}

/// `recurring.end`: it stopped (or, with null, started again).
pub fn end(tx: &Transaction, a: &End) -> R<Value> {
    if let Some(d) = &a.ended_on {
        Date::parse(d).ok_or_else(|| rejected("ended_on: use YYYY-MM-DD"))?;
    }
    let n = tx.execute(
        &format!("UPDATE recurring SET ended_on = ?2, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        params![a.id, a.ended_on],
    )?;
    if n == 0 {
        return Err(rejected("no such recurring payment"));
    }
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Id {
    pub id: String,
}

/// `recurring.remove`.
pub fn remove(tx: &Transaction, a: &Id) -> R<Value> {
    let n = tx.execute(
        &format!("UPDATE recurring SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        [&a.id],
    )?;
    if n == 0 {
        return Err(rejected("no such recurring payment"));
    }
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dismiss {
    pub payee_id: String,
}

/// `recurring.dismiss`: this payee is not a recurring payment.
pub fn dismiss(tx: &Transaction, a: &Dismiss) -> R<Value> {
    tx.execute(
        &format!(
            "INSERT INTO recurring_dismissed (payee_id, created_at, updated_at) VALUES (?1, {NOW_SQL}, {NOW_SQL}) \
             ON CONFLICT (payee_id) DO UPDATE SET deleted_at = NULL, updated_at = {NOW_SQL}"
        ),
        [&a.payee_id],
    )?;
    Ok(json!({ "payee_id": a.payee_id }))
}

#[derive(Debug, Serialize, Clone)]
pub struct Hit {
    pub txn_id: String,
    pub booked_on: String,
    pub amount_minor: i64,
}

#[derive(Debug, Serialize)]
pub struct SeriesView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub payee_id: Option<String>,
    pub account_id: Option<String>,
    pub category_id: Option<String>,
    pub amount_minor: i64,
    pub tolerance_pct: i64,
    pub cadence: String,
    pub start_on: String,
    pub ended_on: Option<String>,
    pub note: Option<String>,
    /// paid | due | late | ended | not_started
    pub state: String,
    /// The due day of this cycle (paid, due or late), or the next one.
    pub due_on: Option<String>,
    pub next_on: Option<String>,
    /// Days from today to `due_on` (negative: late).
    pub in_days: Option<i64>,
    pub monthly_minor: i64,
    /// The last payments that matched, newest first.
    pub hits: Vec<Hit>,
    /// The latest amount differs from the expected one by more than the tolerance.
    pub changed_minor: Option<i64>,
    /// The last due day with no payment seen, once it is long past.
    pub missed_on: Option<String>,
    /// Due days with more than one payment that could be it: the user says which.
    pub asks: Vec<Ask>,
}

#[derive(Debug, Serialize, Clone)]
pub struct Ask {
    pub due_on: String,
    pub txn_ids: Vec<String>,
}

/// The user's own word on payments of a series: setting `recurring.picks`,
/// `{series id: {"yes": [txn id], "no": [txn id]}}`.
#[derive(Default)]
struct Picks {
    yes: std::collections::HashSet<String>,
    no: std::collections::HashSet<String>,
}

fn picks(conn: &Connection) -> crate::Result<std::collections::HashMap<String, Picks>> {
    let text: Option<String> = conn
        .query_row(
            "SELECT value FROM setting WHERE key = 'recurring.picks' AND deleted_at IS NULL",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let v: Value = text
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let mut out = std::collections::HashMap::new();
    if let Some(m) = v.as_object() {
        for (id, p) in m {
            let set = |k: &str| -> std::collections::HashSet<String> {
                p[k].as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            out.insert(
                id.clone(),
                Picks {
                    yes: set("yes"),
                    no: set("no"),
                },
            );
        }
    }
    Ok(out)
}

/// What a series needs for its calendar.
struct Plan<'a> {
    start_on: &'a str,
    cadence: &'a str,
    amount_minor: i64,
    tolerance_pct: i64,
    account_id: Option<&'a str>,
    ended_on: Option<&'a str>,
}

/// The payments of a series found by the calendar: around each due day (a few days early or late),
/// on its account, with its amount. One payment that fits counts by itself; more than one is a
/// question for the user (only for the recent due days). Payments the user said yes to always count,
/// the ones said no to never.
fn by_calendar(
    conn: &Connection,
    p: &Plan,
    picks: Option<&Picks>,
    today: Date,
    known: &std::collections::HashSet<String>,
    taken: &std::collections::HashSet<String>,
) -> crate::Result<(Vec<Hit>, Vec<Ask>)> {
    let (Some(start), Some(c)) = (Date::parse(p.start_on), Cadence::parse(p.cadence)) else {
        return Ok((vec![], vec![]));
    };
    let end = p
        .ended_on
        .and_then(Date::parse)
        .filter(|e| *e < today)
        .unwrap_or(today);
    let slack = c.slack();
    // On any account only the exact amount: else an unrelated payment of about that much could count.
    let tol = if p.account_id.is_some() {
        p.tolerance_pct.clamp(1, 10)
    } else {
        0
    };
    let span = p.amount_minor.abs() * tol / 100;
    let (lo, hi) = (p.amount_minor - span, p.amount_minor + span);
    // Back to the oldest payment there is: a plan added late still has its whole history.
    // A month with no fitting payment is skipped, not the end.
    let oldest: Option<String> = conn.query_row(
        "SELECT min(booked_on) FROM d_txn WHERE (?1 IS NULL OR account_id = ?1)",
        [p.account_id],
        |r| r.get(0),
    )?;
    let oldest = oldest
        .as_deref()
        .and_then(Date::parse)
        .filter(|o| *o < start)
        .unwrap_or(start);
    let mut k0: i64 = 0;
    while let Some(d) = core::nth(start, c, k0 - 1) {
        if d.add_days(slack).is_none_or(|x| x < oldest) || k0 < -2000 {
            break;
        }
        k0 -= 1;
    }
    let first = core::nth(start, c, k0).unwrap_or(start);
    let from = first.add_days(-slack).unwrap_or(first).to_string();
    let mut st = conn.prepare_cached(
        "SELECT d.txn_id, min(d.booked_on), sum(d.amount_minor) FROM d_txn d \
         WHERE (?1 IS NULL OR d.account_id = ?1) AND d.booked_on BETWEEN ?2 AND ?3 \
         GROUP BY d.txn_id HAVING sum(d.amount_minor) BETWEEN ?4 AND ?5",
    )?;
    let rows: Vec<Hit> = st
        .query_map(
            params![p.account_id, from, end.to_string(), lo.min(hi), lo.max(hi)],
            |r| {
                Ok(Hit {
                    txn_id: r.get(0)?,
                    booked_on: r.get(1)?,
                    amount_minor: r.get(2)?,
                })
            },
        )?
        .collect::<std::result::Result<_, _>>()?;
    let empty = Picks::default();
    let picks = picks.unwrap_or(&empty);
    let mut hits: Vec<Hit> = rows
        .iter()
        .filter(|h| picks.yes.contains(&h.txn_id))
        .cloned()
        .collect();
    let mut asks = vec![];
    for k in k0..2000 {
        let Some(due) = core::nth(start, c, k) else {
            break;
        };
        if due > end {
            break;
        }
        let near: Vec<&Hit> = rows
            .iter()
            .filter(|h| {
                !picks.no.contains(&h.txn_id)
                    && (known.contains(&h.txn_id) || !taken.contains(&h.txn_id))
            })
            .filter(|h| Date::parse(&h.booked_on).is_some_and(|d| due.days_until(d).abs() <= slack))
            .collect();
        if near
            .iter()
            .any(|h| known.contains(&h.txn_id) || picks.yes.contains(&h.txn_id))
        {
            continue;
        }
        let exact: Vec<&&Hit> = near
            .iter()
            .filter(|h| h.amount_minor == p.amount_minor)
            .collect();
        let one = match (exact.len(), near.len()) {
            (1, _) => Some(*exact[0]),
            (_, 1) => Some(near[0]),
            _ => None,
        };
        // On any account, one payment of that amount near the day is still only a guess: ask.
        let one = one.filter(|_| p.account_id.is_some());
        if let Some(h) = one {
            if !hits.iter().any(|x| x.txn_id == h.txn_id) {
                hits.push(h.clone());
            }
        } else if !near.is_empty() && today.days_until(due) > -120 {
            asks.push(Ask {
                due_on: due.to_string(),
                txn_ids: near.iter().map(|h| h.txn_id.clone()).collect(),
            });
        }
    }
    Ok((hits, asks))
}

#[derive(Debug, Serialize)]
pub struct Suggestion {
    pub payee_id: String,
    pub name: String,
    pub category_id: Option<String>,
    pub account_id: String,
    pub amount_minor: i64,
    pub cadence: String,
    pub last_on: String,
    pub next_on: String,
    pub count: usize,
}

fn matches(amount: i64, want: i64, tol: i64) -> bool {
    amount.signum() == want.signum() && (amount - want).abs() * 100 <= want.abs() * tol
}

/// The recent payments of a series: by payee (or by the name in the bank
/// text when it has no payee), the amount within the tolerance.
fn hits_of(conn: &Connection, s: &SeriesView) -> crate::Result<Vec<Hit>> {
    if s.payee_id.is_none() {
        return hits_by_words(conn, s);
    }
    let mut st = conn.prepare_cached(
        "SELECT d.txn_id, d.booked_on, sum(d.amount_minor) FROM d_txn d JOIN txn t ON t.id = d.txn_id \
         WHERE (?1 IS NOT NULL AND d.payee_id = ?1 OR ?1 IS NULL AND t.text LIKE '%' || ?2 || '%') \
         AND (?3 IS NULL OR d.account_id = ?3) AND d.booked_on >= date('now', '-800 days') \
         GROUP BY d.txn_id ORDER BY d.booked_on DESC LIMIT 60",
    )?;
    let rows = st
        .query_map(params![s.payee_id, s.name, s.account_id], |r| {
            Ok(Hit {
                txn_id: r.get(0)?,
                booked_on: r.get(1)?,
                amount_minor: r.get(2)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    // Wide tolerance here: a price change still shows (and is flagged).
    Ok(rows
        .into_iter()
        .filter(|h| matches(h.amount_minor, s.amount_minor, s.tolerance_pct.max(40)))
        .take(60)
        .collect())
}

/// Words of a name that say who it is ("Canara", "Robeco" of "Canara Robeco Emerging Equities Fund
/// Direct Growth"): the words every fund or plan has are left out.
pub fn name_words(name: &str) -> Vec<String> {
    // Bank text copied as the name ("UPI/DR/…/x"): only the whole of it says who it is.
    if name.contains('/') || name.contains('@') {
        return Vec::new();
    }
    const COMMON: &[&str] = &[
        "fund",
        "funds",
        "direct",
        "growth",
        "plan",
        "regular",
        "option",
        "india",
        "cap",
        "the",
        "and",
        "sip",
        "mutual",
        "equity",
        "equities",
        "opportunities",
        "opportunity",
        "flexi",
        "mid",
        "large",
        "small",
        "multi",
        "midcap",
        "smallcap",
        "largecap",
        "emerging",
        "monthly",
        "month",
        "recharge",
        "payment",
        "bill",
        "idcw",
        "dividend",
        "index",
        "scheme",
        "housing",
        "rent",
        "upi",
        "neft",
        "imps",
        "rtgs",
        "nach",
        "ach",
        "ybl",
        "yesb",
        "ibl",
        "axl",
        "paytm",
        "okaxis",
        "oksbi",
        "okicici",
        "okhdfcbank",
        "transfer",
        "debit",
        "credit",
        "ltd",
        "limited",
        "pvt",
        "private",
    ];
    let mut out: Vec<String> = Vec::new();
    for w in name.split(|c: char| !c.is_alphanumeric()) {
        let l = w.to_lowercase();
        if l.chars().count() >= 3
            && !l.chars().all(|c| c.is_ascii_digit())
            && !COMMON.contains(&l.as_str())
            && !out.contains(&l)
        {
            out.push(l);
        }
    }
    out
}

/// With no payee: a payment whose bank text or payee name has a word of the series' name, and
/// whose amount is within the series' own tolerance (not the wide one: many plans cost the same).
fn hits_by_words(conn: &Connection, s: &SeriesView) -> crate::Result<Vec<Hit>> {
    let words = name_words(&s.name);
    let mut st = conn.prepare_cached(
        "SELECT d.txn_id, d.booked_on, sum(d.amount_minor), lower(t.text || ' ' || coalesce(p.name, '')) \
         FROM d_txn d JOIN txn t ON t.id = d.txn_id LEFT JOIN payee p ON p.id = d.payee_id \
         WHERE (?1 IS NULL OR d.account_id = ?1) AND d.booked_on >= date('now', '-800 days') \
         GROUP BY d.txn_id HAVING sum(d.amount_minor) BETWEEN ?2 AND ?3 ORDER BY d.booked_on DESC LIMIT 400",
    )?;
    let tol = s.tolerance_pct.clamp(1, 40);
    let span = s.amount_minor.abs() * s.tolerance_pct.max(40) / 100;
    let (lo, hi) = (s.amount_minor - span, s.amount_minor + span);
    let whole = s.name.to_lowercase();
    let rows = st
        .query_map(params![s.account_id, lo.min(hi), lo.max(hi)], |r| {
            Ok((
                Hit {
                    txn_id: r.get(0)?,
                    booked_on: r.get(1)?,
                    amount_minor: r.get(2)?,
                },
                r.get::<_, String>(3)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter(|(h, text)| {
            if text.contains(&whole) {
                matches(h.amount_minor, s.amount_minor, s.tolerance_pct.max(40))
            } else {
                matches(h.amount_minor, s.amount_minor, tol)
                    && words.iter().any(|w| text.contains(w.as_str()))
            }
        })
        .map(|(h, _)| h)
        .take(60)
        .collect())
}

/// Every payment, of any date, that belongs to a tracked series.
pub fn paid(conn: &Connection) -> crate::Result<std::collections::HashSet<String>> {
    let mut out = std::collections::HashSet::new();
    let mut series = conn.prepare(
        "SELECT name, payee_id, account_id, amount_minor, tolerance_pct, ended_on FROM recurring WHERE deleted_at IS NULL",
    )?;
    type Series = (
        String,
        Option<String>,
        Option<String>,
        i64,
        i64,
        Option<String>,
    );
    let series: Vec<Series> = series
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut st = conn.prepare(
        "SELECT d.txn_id, sum(d.amount_minor), lower(t.text || ' ' || coalesce(p.name, '')) \
         FROM d_txn d JOIN txn t ON t.id = d.txn_id LEFT JOIN payee p ON p.id = d.payee_id \
         WHERE (?1 IS NOT NULL AND d.payee_id = ?1 OR ?1 IS NULL) \
         AND (?3 IS NULL OR d.account_id = ?3) AND (?4 IS NULL OR t.booked_on <= ?4) AND ?2 = ?2 GROUP BY d.txn_id HAVING ?1 IS NOT NULL OR sum(d.amount_minor) BETWEEN ?5 AND ?6",
    )?;
    for (name, payee, account, amount, tol, ended) in series {
        let words = name_words(&name);
        let span = amount.abs() * tol.max(40) / 100;
        let hits = st.query_map(
            params![payee, name, account, ended, amount - span, amount + span],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )?;
        for h in hits {
            let (id, paid, text) = h?;
            let ok = if payee.is_some() {
                matches(paid, amount, tol.max(40))
            } else if text.contains(&name.to_lowercase()) {
                // The whole name is in the bank text: as sure as a payee.
                matches(paid, amount, tol.max(40))
            } else {
                matches(paid, amount, tol.clamp(1, 40))
                    && words.iter().any(|w| text.contains(w.as_str()))
            };
            if ok {
                out.insert(id);
            }
        }
    }
    // And the ones the calendar finds (a payment with no payee and no word of the name).
    let all_picks = picks(conn)?;
    let today = Date::parse(&conn.query_row("SELECT date('now')", [], |r| r.get::<_, String>(0))?);
    let mut cal = conn.prepare(
        "SELECT id, start_on, cadence, amount_minor, tolerance_pct, account_id, ended_on FROM recurring WHERE deleted_at IS NULL",
    )?;
    type Row = (
        String,
        String,
        String,
        i64,
        i64,
        Option<String>,
        Option<String>,
    );
    let rows: Vec<Row> = cal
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
        .collect::<std::result::Result<_, _>>()?;
    if let Some(today) = today {
        let none = std::collections::HashSet::new();
        for (id, start_on, cadence, amount_minor, tolerance_pct, account_id, ended_on) in &rows {
            let plan = Plan {
                start_on,
                cadence,
                amount_minor: *amount_minor,
                tolerance_pct: *tolerance_pct,
                account_id: account_id.as_deref(),
                ended_on: ended_on.as_deref(),
            };
            let (hits, _) =
                by_calendar(conn, &plan, all_picks.get(id), today, &out.clone(), &none)?;
            out.extend(hits.into_iter().map(|h| h.txn_id));
        }
    }
    Ok(out)
}

/// Every tracked series with its state on `today`.
pub fn series(conn: &Connection, today: Date) -> crate::Result<Vec<SeriesView>> {
    let mut st = conn.prepare(
        "SELECT id, name, kind, payee_id, account_id, category_id, amount_minor, tolerance_pct, cadence, start_on, ended_on, note \
         FROM recurring WHERE deleted_at IS NULL ORDER BY name COLLATE NOCASE",
    )?;
    let mut out: Vec<SeriesView> = st
        .query_map([], |r| {
            Ok(SeriesView {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                payee_id: r.get(3)?,
                account_id: r.get(4)?,
                category_id: r.get(5)?,
                amount_minor: r.get(6)?,
                tolerance_pct: r.get(7)?,
                cadence: r.get(8)?,
                start_on: r.get(9)?,
                ended_on: r.get(10)?,
                note: r.get(11)?,
                state: String::new(),
                due_on: None,
                next_on: None,
                in_days: None,
                monthly_minor: 0,
                hits: vec![],
                changed_minor: None,
                missed_on: None,
                asks: vec![],
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let all_picks = picks(conn)?;
    // First every series' own payments, then the calendar's: one payment the calendar gives to two
    // series (two plans of one amount on one day) is a question, not a guess.
    let mut by_cal: Vec<std::collections::HashSet<String>> = vec![];
    for s in &mut out {
        s.hits = hits_of(conn, s)?;
    }
    // A payment that is another series' own is never this one's by the calendar.
    let owned: std::collections::HashSet<String> = out
        .iter()
        .flat_map(|s| s.hits.iter().map(|h| h.txn_id.clone()))
        .collect();
    for s in &mut out {
        let known: std::collections::HashSet<String> =
            s.hits.iter().map(|h| h.txn_id.clone()).collect();
        let plan = Plan {
            start_on: &s.start_on,
            cadence: &s.cadence,
            amount_minor: s.amount_minor,
            tolerance_pct: s.tolerance_pct,
            account_id: s.account_id.as_deref(),
            ended_on: s.ended_on.as_deref(),
        };
        let (cal, asks) = by_calendar(conn, &plan, all_picks.get(&s.id), today, &known, &owned)?;
        let picked = all_picks.get(&s.id);
        by_cal.push(
            cal.iter()
                .filter(|h| !picked.is_some_and(|p| p.yes.contains(&h.txn_id)))
                .map(|h| h.txn_id.clone())
                .collect(),
        );
        for h in cal {
            if !known.contains(&h.txn_id) {
                s.hits.push(h);
            }
        }
        s.asks = asks;
    }
    let mut count = std::collections::HashMap::<String, usize>::new();
    for set in &by_cal {
        for id in set {
            *count.entry(id.clone()).or_default() += 1;
        }
    }
    for (s, set) in out.iter_mut().zip(&by_cal) {
        let shared: Vec<Hit> = s
            .hits
            .iter()
            .filter(|h| set.contains(&h.txn_id) && count[&h.txn_id] > 1)
            .cloned()
            .collect();
        for h in shared {
            s.hits.retain(|x| x.txn_id != h.txn_id);
            s.asks.push(Ask {
                due_on: h.booked_on.clone(),
                txn_ids: vec![h.txn_id.clone()],
            });
        }
    }
    one_per_due_day(&mut out, &all_picks, today);
    for s in &mut out {
        let c = Cadence::parse(&s.cadence).unwrap_or(Cadence::Monthly);
        s.monthly_minor = c.monthly(s.amount_minor);
        if let Some(h) = s.hits.first()
            && !matches(h.amount_minor, s.amount_minor, s.tolerance_pct)
        {
            s.changed_minor = Some(h.amount_minor - s.amount_minor);
        }
        let Some(start) = Date::parse(&s.start_on) else {
            continue;
        };
        if s.ended_on
            .as_deref()
            .is_some_and(|e| Date::parse(e).is_some_and(|e| e <= today))
        {
            s.state = "ended".into();
            continue;
        }
        let Some((k, due)) = core::current(start, c, today) else {
            s.state = "not_started".into();
            s.due_on = Some(start.to_string());
            s.next_on = Some(start.to_string());
            s.in_days = Some(today.days_until(start));
            continue;
        };
        let slack = c.slack();
        let paid = s
            .hits
            .iter()
            .any(|h| Date::parse(&h.booked_on).is_some_and(|d| (due.days_until(d)).abs() <= slack));
        let mut next = core::nth(start, c, k + 1);
        let mut due = due;
        let mut paid = paid;
        // Long past and never seen: missed; the next one is what is due.
        if !paid
            && today.days_until(due) < -(c.days() / 2).min(30)
            && let Some(n) = next
        {
            s.missed_on = Some(due.to_string());
            due = n;
            next = core::nth(start, c, k + 2);
            paid = false;
        }
        s.due_on = Some(due.to_string());
        s.next_on = Some(if paid {
            next.map(|d| d.to_string()).unwrap_or_default()
        } else {
            due.to_string()
        });
        s.in_days = Some(today.days_until(due));
        s.state = if paid {
            "paid"
        } else if today.days_until(due) < -slack.min(3) {
            "late"
        } else {
            "due"
        }
        .into();
    }
    // Late first, then due soonest, then paid, then ended.
    let rank = |s: &SeriesView| match s.state.as_str() {
        "late" => 0,
        "due" | "not_started" => 1,
        "paid" => 2,
        _ => 3,
    };
    out.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.next_on.cmp(&b.next_on))
    });
    Ok(out)
}

/// One payment for each due day of a series, and one series for each payment. Several plans of one
/// amount with one payee (SIPs through one clearing house) would else each count every one of them:
/// each due day takes the payment nearest to it (then the nearest amount), the user's own yes first.
fn one_per_due_day(
    out: &mut [SeriesView],
    picks: &std::collections::HashMap<String, Picks>,
    today: Date,
) {
    // (score, series, due day, payment): lower is better.
    let mut all: Vec<((i64, i64), usize, i64, Hit)> = vec![];
    for (i, s) in out.iter().enumerate() {
        let (Some(start), Some(c)) = (Date::parse(&s.start_on), Cadence::parse(&s.cadence)) else {
            continue;
        };
        let yes = picks.get(&s.id);
        for h in &s.hits {
            let Some(d) = Date::parse(&h.booked_on) else {
                continue;
            };
            // The due day nearest to the payment.
            // Before the start too: the plan may be added long after its first payment.
            let k0 = start.days_until(d) / c.days().max(1);
            let best = (k0.saturating_sub(1)..=k0 + 1)
                .filter_map(|k| core::nth(start, c, k).map(|due| (k, due)))
                // Never a due day still ahead: a payment is not made for a day that has not come.
                .filter(|(_, due)| today.days_until(*due) <= c.slack())
                // Early by the slack at most; late by twice that.
                .filter(|(_, due)| {
                    let by = due.days_until(d);
                    -c.slack() <= by && by <= 2 * c.slack()
                })
                .map(|(k, due)| (k, due.days_until(d).abs()))
                .min_by_key(|x| x.1);
            let Some((k, gap)) = best else { continue };
            if gap > 2 * c.slack() {
                continue;
            }
            let off = (h.amount_minor - s.amount_minor).abs();
            let sure = yes.is_some_and(|p| p.yes.contains(&h.txn_id));
            all.push(((if sure { -1 } else { gap }, off), i, k, h.clone()));
        }
    }
    all.sort_by_key(|x| x.0);
    let mut taken_due = std::collections::HashSet::new();
    let mut taken_txn = std::collections::HashSet::new();
    let mut keep: Vec<Vec<Hit>> = vec![vec![]; out.len()];
    for (_, i, k, h) in all {
        if taken_due.contains(&(i, k)) || taken_txn.contains(&h.txn_id) {
            continue;
        }
        taken_due.insert((i, k));
        taken_txn.insert(h.txn_id.clone());
        keep[i].push(h);
    }
    for (s, mut hits) in out.iter_mut().zip(keep) {
        hits.sort_by(|a, b| b.booked_on.cmp(&a.booked_on));
        s.hits = hits;
        // A question about a payment that counts for another plan now is no question.
        s.asks.retain_mut(|a| {
            a.txn_ids.retain(|t| !taken_txn.contains(t));
            !a.txn_ids.is_empty()
        });
    }
}

/// Series found in the bank lines that are not tracked or dismissed yet.
pub fn suggestions(conn: &Connection, today: Date) -> crate::Result<Vec<Suggestion>> {
    let mut st = conn.prepare(
        "SELECT d.payee_id, d.booked_on, sum(d.amount_minor), max(d.account_id), max(d.category_id) FROM d_txn d \
         WHERE d.payee_id IS NOT NULL AND d.booked_on >= date(?1, '-800 days') AND coalesce(d.flow, '') <> 'transfer' \
         AND d.moved_minor = 0 \
         AND d.payee_id NOT IN (SELECT payee_id FROM recurring WHERE deleted_at IS NULL AND payee_id IS NOT NULL) \
         AND d.payee_id NOT IN (SELECT payee_id FROM recurring_dismissed WHERE deleted_at IS NULL) \
         GROUP BY d.txn_id ORDER BY d.payee_id, d.booked_on",
    )?;
    let mut by: HashMap<String, (Vec<Seen>, String, Option<String>)> = HashMap::new();
    let rows = st.query_map([today.to_string()], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Option<String>>(4)?,
        ))
    })?;
    for row in rows {
        let (p, on, amt, acc, cat) = row?;
        let Some(on) = Date::parse(&on) else { continue };
        let e = by.entry(p).or_insert_with(|| (vec![], acc.clone(), None));
        e.0.push(Seen { on, amount: amt });
        e.1 = acc;
        if cat.is_some() {
            e.2 = cat;
        }
    }
    let mut out = vec![];
    for (payee, (mut seen, acc, cat)) in by {
        // Money out and money in are separate series.
        for sign in [-1i64, 1] {
            let side: Vec<Seen> = seen
                .iter()
                .copied()
                .filter(|s| s.amount.signum() == sign)
                .collect();
            if let Some(f) = core::detect(&side, today) {
                let name: String = conn
                    .query_row("SELECT name FROM payee WHERE id = ?1", [&payee], |r| {
                        r.get(0)
                    })
                    .optional()?
                    .unwrap_or_default();
                out.push(Suggestion {
                    payee_id: payee.clone(),
                    name,
                    category_id: cat.clone(),
                    account_id: acc.clone(),
                    amount_minor: f.amount,
                    cadence: f.cadence.as_str().into(),
                    last_on: f.last.to_string(),
                    next_on: f.next.to_string(),
                    count: f.count,
                });
            }
        }
        seen.clear();
    }
    out.sort_by_key(|g| std::cmp::Reverse(g.amount_minor.abs()));
    Ok(out)
}
