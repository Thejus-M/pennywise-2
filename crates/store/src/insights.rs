//! Home and insights (build step 9): read-only views over the derived tables.
//! Every figure comes from `d_txn`, so it agrees with the month view: spend is
//! net of refunds, transfers are never spend, money in nobody classified is
//! not income.

use crate::Result;
use pennywise_core::calendar::{Date, Month};
use rusqlite::{Connection, params};
use serde::Serialize;

#[derive(Debug, Serialize, Default, Clone, Copy)]
pub struct Totals {
    pub income_minor: i64,
    pub spend_minor: i64,
    pub moved_minor: i64,
}

#[derive(Debug, Serialize)]
pub struct Changed {
    pub category_id: String,
    pub now_minor: i64,
    /// The median of the three months before.
    pub usual_minor: i64,
}

#[derive(Debug, Serialize)]
pub struct Top {
    pub payee_id: String,
    pub name: String,
    pub minor: i64,
    pub n: i64,
}

#[derive(Debug, Serialize)]
pub struct Insights {
    pub month: String,
    pub days: u8,
    /// Spend so far by day of the month (cumulative); up to today in the
    /// current month.
    pub spend_by_day: Vec<i64>,
    /// The usual pace: by day, the median of the three months before
    /// (cumulative); empty without history.
    pub pace_by_day: Vec<i64>,
    pub month_totals: Totals,
    pub fy: i32,
    pub fy_totals: Totals,
    pub changed: Vec<Changed>,
    pub top_payees: Vec<Top>,
    pub top_sources: Vec<Top>,
}

fn median(mut v: Vec<i64>) -> i64 {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2
    }
}

/// Cumulative spend by day for one month (`days` entries).
fn cumulative(conn: &Connection, m: Month, days: u8) -> Result<Vec<i64>> {
    let mut st = conn.prepare_cached(
        "SELECT CAST(substr(booked_on, 9, 2) AS INTEGER), sum(expense_minor) FROM d_txn \
         WHERE month = ?1 AND flow IS NOT NULL GROUP BY 1",
    )?;
    let mut per = vec![0i64; days as usize];
    for r in st.query_map([m.to_string()], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
    })? {
        let (d, v) = r?;
        if (1..=days as i64).contains(&d) {
            per[(d - 1) as usize] += v;
        }
    }
    let mut acc = 0;
    Ok(per
        .into_iter()
        .map(|v| {
            acc += v;
            acc
        })
        .collect())
}

fn totals(conn: &Connection, where_sql: &str, arg: &dyn rusqlite::ToSql) -> Result<Totals> {
    Ok(conn.query_row(
        &format!(
            "SELECT coalesce(sum(income_minor), 0), coalesce(sum(expense_minor), 0), \
             coalesce(sum(moved_minor), 0) FROM d_txn WHERE flow IS NOT NULL AND {where_sql}"
        ),
        [arg],
        |r| {
            Ok(Totals {
                income_minor: r.get(0)?,
                spend_minor: r.get(1)?,
                moved_minor: r.get(2)?,
            })
        },
    )?)
}

fn top(conn: &Connection, m: Month, income: bool) -> Result<Vec<Top>> {
    let col = if income {
        "income_minor"
    } else {
        "expense_minor"
    };
    let mut st = conn.prepare(&format!(
        "SELECT d.payee_id, p.name, sum(d.{col}), count(DISTINCT d.txn_id) FROM d_txn d \
         JOIN payee p ON p.id = d.payee_id WHERE d.month = ?1 AND d.flow IS NOT NULL \
         GROUP BY d.payee_id HAVING sum(d.{col}) > 0 ORDER BY 3 DESC LIMIT 5"
    ))?;
    Ok(st
        .query_map([m.to_string()], |r| {
            Ok(Top {
                payee_id: r.get(0)?,
                name: r.get(1)?,
                minor: r.get(2)?,
                n: r.get(3)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn insights(conn: &Connection, m: Month, today: Date) -> Result<Insights> {
    let days = m.last().days_until(m.first()).unsigned_abs() as u8 + 1;
    let mut spend = cumulative(conn, m, days)?;
    if today.month_of() == m {
        let today_day = m.first().days_until(today) as usize + 1;
        spend.truncate(today_day.min(days as usize));
    }
    // The usual pace: the three months before, each scaled to this month's
    // length by day number (a 31st takes the 30th of a shorter month).
    let mut prior = vec![];
    let mut p = m;
    for _ in 0..3 {
        let Some(q) = p.prev() else { break };
        p = q;
        let has: bool = conn.query_row(
            "SELECT count(*) > 0 FROM d_txn WHERE month = ?1",
            [p.to_string()],
            |r| r.get(0),
        )?;
        if has {
            let d = p.last().days_until(p.first()).unsigned_abs() as u8 + 1;
            prior.push(cumulative(conn, p, d)?);
        }
    }
    let pace = if prior.is_empty() {
        vec![]
    } else {
        (0..days as usize)
            .map(|i| median(prior.iter().map(|c| c[i.min(c.len() - 1)]).collect()))
            .collect()
    };

    let fy_start = crate::derive::fy_start_month(conn)?;
    let fy = m.first().fy(fy_start);
    let month_totals = totals(conn, "month = ?1", &m.to_string())?;
    let fy_totals = totals(conn, "fy = ?1", &fy)?;

    // Spending against usual, biggest change first.
    let mut now = std::collections::HashMap::<String, i64>::new();
    let mut st = conn.prepare(
        "SELECT category_id, sum(expense_minor) FROM d_month_category WHERE month = ?1 AND category_id <> '' GROUP BY 1",
    )?;
    for r in st.query_map([m.to_string()], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })? {
        let (c, v) = r?;
        now.insert(c, v);
    }
    let mut months = vec![];
    let mut p = m;
    for _ in 0..3 {
        if let Some(q) = p.prev() {
            p = q;
            months.push(p.to_string());
        }
    }
    let mut before = std::collections::HashMap::<String, Vec<i64>>::new();
    let mut st = conn.prepare(
        "SELECT category_id, month, sum(expense_minor) FROM d_month_category \
         WHERE month IN (?1, ?2, ?3) AND category_id <> '' GROUP BY 1, 2",
    )?;
    let args = (
        months.first().cloned(),
        months.get(1).cloned(),
        months.get(2).cloned(),
    );
    for r in st.query_map(params![args.0, args.1, args.2], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(2)?))
    })? {
        let (c, v) = r?;
        before.entry(c).or_default().push(v);
    }
    let n_before = months.len();
    let mut keys: std::collections::BTreeSet<String> = now.keys().cloned().collect();
    keys.extend(before.keys().cloned());
    let mut changed: Vec<Changed> = keys
        .into_iter()
        .map(|c| {
            let mut v = before.get(&c).cloned().unwrap_or_default();
            v.resize(n_before, 0);
            Changed {
                now_minor: *now.get(&c).unwrap_or(&0),
                usual_minor: median(v),
                category_id: c,
            }
        })
        .filter(|c| c.now_minor > 0 || c.usual_minor > 0)
        .collect();
    changed.sort_by_key(|c| std::cmp::Reverse((c.now_minor - c.usual_minor).abs()));
    changed.truncate(8);

    Ok(Insights {
        month: m.to_string(),
        days,
        spend_by_day: spend,
        pace_by_day: pace,
        month_totals,
        fy,
        fy_totals,
        changed,
        top_payees: top(conn, m, false)?,
        top_sources: top(conn, m, true)?,
    })
}

#[derive(Debug, Serialize)]
pub struct BalanceLine {
    pub account_id: String,
    /// (day, balance at the end of that day), oldest first, 91 days to `today`.
    pub points: Vec<(String, i64)>,
}

/// Each account's balance at the end of each of the last 90 days, worked back
/// from the ledger balance.
pub fn balance_lines(conn: &Connection, today: Date) -> Result<Vec<BalanceLine>> {
    let from = today.add_days(-90).unwrap_or(today);
    let mut accs = conn.prepare(
        "SELECT b.account_id, b.ledger_minor, a.kind, b.gap_minor FROM d_balance b JOIN account a ON a.id = b.account_id \
         WHERE a.archived_at IS NULL AND a.deleted_at IS NULL",
    )?;
    let accs = accs
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<i64>>(3)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut st = conn.prepare_cached(
        "SELECT booked_on, sum(amount_minor) FROM d_txn WHERE account_id = ?1 AND booked_on > ?2 GROUP BY 1",
    )?;
    let mut out = vec![];
    for (id, ledger, kind, gap) in accs {
        let ledger = crate::card::balance_of(conn, &id, &kind, ledger, gap)?;
        let moves: std::collections::HashMap<String, i64> = st
            .query_map(params![id, from.to_string()], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<std::result::Result<_, _>>()?;
        // Balance at the end of `today` (later-dated rows count back too).
        let after: i64 = conn.query_row(
            "SELECT coalesce(sum(amount_minor), 0) FROM d_txn WHERE account_id = ?1 AND booked_on > ?2",
            params![id, today.to_string()],
            |r| r.get(0),
        )?;
        let mut bal = ledger - after;
        let mut pts = vec![];
        let mut d = today;
        while d >= from {
            let k = d.to_string();
            pts.push((k.clone(), bal));
            bal -= moves.get(&k).copied().unwrap_or(0);
            match d.add_days(-1) {
                Some(x) => d = x,
                None => break,
            }
        }
        pts.reverse();
        out.push(BalanceLine {
            account_id: id,
            points: pts,
        });
    }
    Ok(out)
}
