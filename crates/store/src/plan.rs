//! Step 18, first slice: the money plan numbers, all read from the derive
//! tables (d_month, d_txn, d_balance) and the recurring series. Nothing is
//! stored; every number can be checked against the Payments list.
//!
//! - safe to spend: this month's money in, less what is spent, less the
//!   recurring payments still due this month, shared over the days left;
//! - month-end forecast: spent so far, plus bills still due, plus the usual
//!   variable spend per day for the days left;
//! - savings rate for each of the last six months;
//! - emergency fund: cash you can reach, in months of usual essential spend;
//! - leaks: small, frequent, optional payments, as a monthly and yearly cost;
//! - the financial-year report (April to March).

use crate::Result;
use pennywise_core::calendar::{Date, Month};
use rusqlite::{Connection, params};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct MonthSaved {
    pub month: String,
    pub income_minor: i64,
    pub expense_minor: i64,
    pub saved_minor: i64,
    /// Whole percent of money in that was kept; None with no money in.
    pub rate_pct: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Leak {
    pub payee_id: Option<String>,
    pub name: String,
    pub n: i64,
    pub average_minor: i64,
    pub monthly_minor: i64,
    pub yearly_minor: i64,
}

#[derive(Debug, Serialize)]
pub struct FyRow {
    /// The year the FY starts in: 2026 is April 2026 to March 2027.
    pub fy: i64,
    pub income_minor: i64,
    pub expense_minor: i64,
    pub saved_minor: i64,
}

#[derive(Debug, Serialize)]
pub struct Plan {
    pub month: String,
    pub days_left: i64,
    pub income_minor: i64,
    /// True when no money came in yet this month and the usual is used.
    pub income_is_usual: bool,
    pub spent_minor: i64,
    pub bills_due_minor: i64,
    pub safe_minor: i64,
    pub safe_per_day_minor: i64,
    pub usual_expense_minor: i64,
    pub forecast_minor: i64,
    pub savings: Vec<MonthSaved>,
    pub liquid_minor: i64,
    pub usual_essential_minor: i64,
    /// Months of essential spend the reachable cash covers, times ten.
    pub emergency_months_x10: Option<i64>,
    pub leaks: Vec<Leak>,
    pub fy: Vec<FyRow>,
    pub goals: Vec<crate::goal::GoalView>,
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

pub fn plan(conn: &Connection, today: Date) -> Result<Plan> {
    let m = today.month_of();
    let last = m.last();
    let days_left = today.days_until(last) + 1;
    let days_in = i64::from(last.day());

    // Up to six whole months before this one.
    let mut prev: Vec<Month> = Vec::new();
    let mut p = m;
    for _ in 0..6 {
        match p.prev() {
            Some(x) => {
                prev.push(x);
                p = x;
            }
            None => break,
        }
    }
    let mut st = conn.prepare_cached(
        "SELECT income_minor, expense_minor, essential_minor, variable_minor FROM d_month WHERE month = ?1",
    )?;
    let mut row = |mo: &Month| -> Result<Option<(i64, i64, i64, i64)>> {
        let mut r = st.query(params![mo.to_string()])?;
        Ok(match r.next()? {
            Some(x) => Some((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?)),
            None => None,
        })
    };
    let mut savings = Vec::new();
    let (mut inc3, mut exp3, mut ess3, mut var3) = (vec![], vec![], vec![], vec![]);
    for (i, mo) in prev.iter().enumerate() {
        let Some((inc, exp, ess, var)) = row(mo)? else {
            continue;
        };
        if i < 3 {
            inc3.push(inc);
            exp3.push(exp);
            ess3.push(ess);
            var3.push(var);
        }
        savings.push(MonthSaved {
            month: mo.to_string(),
            income_minor: inc,
            expense_minor: exp,
            saved_minor: inc - exp,
            rate_pct: (inc > 0).then(|| (inc - exp) * 100 / inc),
        });
    }
    savings.reverse();
    let (inc_now, spent) = row(&m)?.map(|r| (r.0, r.1)).unwrap_or((0, 0));
    let usual_income = median(inc3);
    let income_is_usual = inc_now == 0 && usual_income > 0;
    let income = if income_is_usual {
        usual_income
    } else {
        inc_now
    };

    let bills_due: i64 = crate::recurring::series(conn, today)?
        .iter()
        .filter(|s| s.amount_minor < 0 && matches!(s.state.as_str(), "due" | "late"))
        .filter(|s| {
            s.due_on
                .as_deref()
                .is_some_and(|d| d <= last.to_string().as_str())
        })
        .map(|s| -s.amount_minor)
        .sum();
    let safe = (income - spent - bills_due).max(0);
    let usual_var = median(var3);
    let forecast = spent + bills_due + usual_var * days_left / days_in.max(1);

    let liquid: i64 = conn.query_row(
        "SELECT coalesce(sum(b.ledger_minor), 0) FROM d_balance b JOIN account a ON a.id = b.account_id \
         WHERE a.deleted_at IS NULL AND a.archived_at IS NULL \
           AND a.kind IN ('savings', 'current', 'cash', 'wallet', 'upi_lite')",
        [],
        |r| r.get(0),
    )?;
    let usual_ess = median(ess3);
    let emergency = (usual_ess > 0).then(|| liquid.max(0) * 10 / usual_ess);

    let from = today.add_days(-90).unwrap_or(today).to_string();
    // Payments, not lines: one bill can have a line for each category.
    // Grouped by payee; a line without one (typed in by hand) by its text.
    let mut st = conn.prepare(
        "SELECT d.payee_id, coalesce(p.name, t.text), count(DISTINCT d.txn_id), sum(d.expense_minor) FROM d_txn d \
         JOIN txn t ON t.id = d.txn_id LEFT JOIN payee p ON p.id = d.payee_id \
         WHERE d.booked_on > ?1 AND d.nature = 'discretionary' AND d.expense_minor > 0 \
         GROUP BY coalesce(d.payee_id, 'text:' || t.text) \
         HAVING count(DISTINCT d.txn_id) >= 6 \
         AND sum(d.expense_minor) / count(DISTINCT d.txn_id) <= 50000 \
         ORDER BY sum(d.expense_minor) DESC LIMIT 5",
    )?;
    let leaks = st
        .query_map([&from], |r| {
            let (n, sum): (i64, i64) = (r.get(2)?, r.get(3)?);
            Ok(Leak {
                payee_id: r.get(0)?,
                name: r.get(1)?,
                n,
                average_minor: sum / n,
                monthly_minor: sum / 3,
                yearly_minor: sum * 4,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut st = conn.prepare(
        "SELECT fy, sum(income_minor), sum(expense_minor) FROM d_txn GROUP BY fy ORDER BY fy DESC LIMIT 3",
    )?;
    let fy = st
        .query_map([], |r| {
            let (i, e): (i64, i64) = (r.get(1)?, r.get(2)?);
            Ok(FyRow {
                fy: r.get(0)?,
                income_minor: i,
                expense_minor: e,
                saved_minor: i - e,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(Plan {
        month: m.to_string(),
        days_left,
        income_minor: income,
        income_is_usual,
        spent_minor: spent,
        bills_due_minor: bills_due,
        safe_minor: safe,
        safe_per_day_minor: safe / days_left.max(1),
        usual_expense_minor: median(exp3),
        forecast_minor: forecast,
        savings,
        liquid_minor: liquid,
        usual_essential_minor: usual_ess,
        emergency_months_x10: emergency,
        leaks,
        fy,
        goals: crate::goal::list(conn, today)?,
    })
}
