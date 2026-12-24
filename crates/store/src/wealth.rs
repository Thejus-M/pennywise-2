//! Wealth, India tax and tips (build step 19).
//!
//! - Net worth: the bank accounts Pennywise reads (their ledger balance; a card
//!   owed is negative) and the holdings the owner adds (an FD, EPF, a loan).
//! - Tax: an estimate for the current financial year (April to March) under
//!   the old and the new regime, from the money in so far, spread over the
//!   year, and the deductions the owner gives (setting `tax.profile`).
//! - Tips: plain rules on these numbers and the Plan's. No model, no cloud.
//!
//! Slabs are FY 2025-26, which the Income-tax Act 2025 keeps for FY 2026-27.
//! Surcharge (income above ₹50 lakh) is not counted, and the page says so.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::Date;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

const LIABILITIES: [&str; 5] = [
    "home_loan",
    "car_loan",
    "personal_loan",
    "education_loan",
    "other_loan",
];

pub fn is_liability(kind: &str) -> bool {
    LIABILITIES.contains(&kind)
}

fn rejected(m: &str) -> CmdError {
    CmdError::Rejected(m.into())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub name: String,
    pub kind: String,
    pub value_minor: i64,
    pub as_of: String,
    #[serde(default)]
    pub rate_bps: Option<i64>,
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

fn check(f: &Fields) -> R<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(rejected("give it a name (up to 80 letters)"));
    }
    if f.value_minor < 0 {
        return Err(rejected(
            "the value cannot be negative; a loan is its own kind",
        ));
    }
    if Date::parse(&f.as_of).is_none() {
        return Err(rejected("as of: use YYYY-MM-DD"));
    }
    if f.rate_bps.is_some_and(|r| !(0..=5000).contains(&r)) {
        return Err(rejected("the rate is between 0% and 50%"));
    }
    Ok(name)
}

/// `holding.add`.
pub fn add(tx: &Transaction, f: &Fields) -> R<Value> {
    let name = check(f)?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO holding (id, name, kind, value_minor, as_of, rate_bps, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, name, f.kind, f.value_minor, f.as_of, f.rate_bps],
    )
    .map_err(|_| rejected("unknown kind"))?;
    Ok(json!({ "id": id }))
}

/// `holding.update`: a new value or name.
pub fn update(tx: &Transaction, a: &Update) -> R<Value> {
    let name = check(&a.f)?;
    let n = tx
        .execute(
            &format!(
                "UPDATE holding SET name = ?2, kind = ?3, value_minor = ?4, as_of = ?5, rate_bps = ?6, \
                 updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"
            ),
            params![a.id, name, a.f.kind, a.f.value_minor, a.f.as_of, a.f.rate_bps],
        )
        .map_err(|_| rejected("unknown kind"))?;
    if n == 0 {
        return Err(rejected("no such holding"));
    }
    Ok(json!({ "id": a.id }))
}

/// `holding.remove`.
pub fn remove(tx: &Transaction, a: &Id) -> R<Value> {
    let n = tx.execute(
        &format!("UPDATE holding SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        [&a.id],
    )?;
    if n == 0 {
        return Err(rejected("no such holding"));
    }
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Serialize)]
pub struct Line {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// Positive: has; negative: owes.
    pub value_minor: i64,
    pub as_of: Option<String>,
    pub rate_bps: Option<i64>,
    /// "account" (read from the bank) or "holding" (added by the owner).
    pub source: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Projection {
    pub years: i64,
    pub value_minor: i64,
}

#[derive(Debug, Serialize)]
pub struct NetWorth {
    pub has_minor: i64,
    pub owes_minor: i64,
    pub net_minor: i64,
    pub lines: Vec<Line>,
    /// What saving the usual amount each month would make it, at `growth_bps`.
    pub monthly_saving_minor: i64,
    pub growth_bps: i64,
    pub projection: Vec<Projection>,
}

/// Growth assumed for the projection: 8% a year.
const GROWTH_BPS: i64 = 800;

pub fn net_worth(conn: &Connection, monthly_saving: i64) -> crate::Result<NetWorth> {
    let mut lines = Vec::new();
    let mut st = conn.prepare(
        "SELECT a.id, a.name, a.kind, coalesce(b.ledger_minor, 0), b.last_txn_on, b.gap_minor FROM account a \
         LEFT JOIN d_balance b ON b.account_id = a.id WHERE a.deleted_at IS NULL AND a.archived_at IS NULL \
         ORDER BY a.sort, a.name",
    )?;
    for r in st.query_map([], |r| {
        Ok((
            Line {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                value_minor: r.get(3)?,
                as_of: r.get(4)?,
                rate_bps: None,
                source: "account",
            },
            r.get::<_, Option<i64>>(5)?,
        ))
    })? {
        let (mut l, gap) = r?;
        l.value_minor = crate::card::balance_of(conn, &l.id, &l.kind, l.value_minor, gap)?;
        lines.push(l);
    }
    let mut st = conn.prepare(
        "SELECT id, name, kind, value_minor, as_of, rate_bps FROM holding WHERE deleted_at IS NULL \
         ORDER BY value_minor DESC",
    )?;
    for r in st.query_map([], |r| {
        let kind: String = r.get(2)?;
        let v: i64 = r.get(3)?;
        Ok(Line {
            id: r.get(0)?,
            name: r.get(1)?,
            value_minor: if is_liability(&kind) { -v } else { v },
            kind,
            as_of: r.get(4)?,
            rate_bps: r.get(5)?,
            source: "holding",
        })
    })? {
        lines.push(r?);
    }
    let has: i64 = lines.iter().map(|l| l.value_minor.max(0)).sum();
    let owes: i64 = lines.iter().map(|l| (-l.value_minor).max(0)).sum();
    let net = has - owes;
    let saving = monthly_saving.max(0);
    let projection = [1, 3, 5, 10]
        .into_iter()
        .map(|years| {
            // Month by month: last month's value grows, then this month's saving goes in.
            let r = GROWTH_BPS as f64 / 10_000.0 / 12.0;
            let mut v = net as f64;
            for _ in 0..years * 12 {
                v = v * (1.0 + r) + saving as f64;
            }
            Projection {
                years,
                value_minor: v.round() as i64,
            }
        })
        .collect();
    Ok(NetWorth {
        has_minor: has,
        owes_minor: owes,
        net_minor: net,
        lines,
        monthly_saving_minor: saving,
        growth_bps: GROWTH_BPS,
        projection,
    })
}

// ------------------------------------------------------------------ tax

/// What the owner tells Pennywise for the tax estimate (setting `tax.profile`),
/// in rupees: only what the bank lines cannot show.
#[derive(Debug, Default, Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct Profile {
    pub salaried: Option<bool>,
    /// 80C: EPF, PPF, ELSS, life insurance, home-loan principal, children's fees.
    pub c80_minor: i64,
    /// 80D: health insurance.
    pub d80_minor: i64,
    /// 80CCD(1B): own NPS, up to ₹50,000.
    pub nps_minor: i64,
    /// 24(b): home-loan interest, up to ₹2 lakh.
    pub home_interest_minor: i64,
    /// HRA that is exempt.
    pub hra_minor: i64,
    /// Income this FY not in these bank accounts (salary credited elsewhere, a bonus).
    pub other_income_minor: i64,
}

#[derive(Debug, Serialize)]
pub struct Regime {
    pub taxable_minor: i64,
    pub deductions_minor: i64,
    pub tax_minor: i64,
    /// Tax as a share of the income, times ten (12.3% is 123).
    pub rate_x10: i64,
}

#[derive(Debug, Serialize)]
pub struct Tax {
    pub fy: i64,
    pub months_seen: i64,
    pub income_so_far_minor: i64,
    pub income_year_minor: i64,
    pub old: Regime,
    pub new: Regime,
    /// "old" or "new": the lower tax.
    pub better: &'static str,
    pub saves_minor: i64,
    /// Paid into investment categories this FY (a hint for 80C).
    pub invested_minor: i64,
    pub profile: Profile,
}

/// Tax on `taxable` paise with `slabs` [(upper limit in rupees, rate %)], the
/// last limit `i64::MAX`.
fn slab_tax(taxable: i64, slabs: &[(i64, i64)]) -> i64 {
    let mut tax = 0;
    let mut lower = 0;
    for &(upper, rate) in slabs {
        let up = upper.saturating_mul(100);
        if taxable > lower {
            tax += (taxable.min(up) - lower) * rate / 100;
        }
        lower = up;
    }
    tax
}

const NEW_SLABS: [(i64, i64); 7] = [
    (400_000, 0),
    (800_000, 5),
    (1_200_000, 10),
    (1_600_000, 15),
    (2_000_000, 20),
    (2_400_000, 25),
    (i64::MAX, 30),
];
const OLD_SLABS: [(i64, i64); 4] = [(250_000, 0), (500_000, 5), (1_000_000, 20), (i64::MAX, 30)];

/// New regime: standard deduction ₹75,000 (salaried); 87A makes the tax nil up
/// to ₹12 lakh taxable, with marginal relief just above; cess 4%.
pub fn new_regime(income: i64, salaried: bool) -> Regime {
    let std = if salaried { 7_500_000 } else { 0 };
    let taxable = (income - std).max(0);
    let mut tax = slab_tax(taxable, &NEW_SLABS);
    let limit = 120_000_000;
    if taxable <= limit {
        tax = 0;
    } else {
        tax = tax.min(taxable - limit);
    }
    finish(income, std, taxable, tax)
}

/// Old regime: standard deduction ₹50,000 (salaried) and the deductions given,
/// each to its cap; 87A up to ₹12,500 when taxable is ₹5 lakh or less; cess 4%.
pub fn old_regime(income: i64, salaried: bool, p: &Profile) -> Regime {
    let std = if salaried { 5_000_000 } else { 0 };
    let ded = std
        + p.c80_minor.clamp(0, 15_000_000)
        + p.d80_minor.clamp(0, 10_000_000)
        + p.nps_minor.clamp(0, 5_000_000)
        + p.home_interest_minor.clamp(0, 20_000_000)
        + p.hra_minor.max(0);
    let taxable = (income - ded).max(0);
    let mut tax = slab_tax(taxable, &OLD_SLABS);
    if taxable <= 50_000_000 {
        tax = (tax - 1_250_000).max(0);
    }
    finish(income, ded, taxable, tax)
}

fn finish(income: i64, ded: i64, taxable: i64, tax: i64) -> Regime {
    let tax = tax + tax * 4 / 100;
    // Rounded to the rupee, as the return is.
    let tax = (tax + 50) / 100 * 100;
    Regime {
        taxable_minor: taxable,
        deductions_minor: ded.min(income),
        tax_minor: tax,
        rate_x10: if income > 0 { tax * 1000 / income } else { 0 },
    }
}

fn fy_of(d: Date) -> i64 {
    let y = i64::from(d.year());
    if d.month() >= 4 { y } else { y - 1 }
}

pub fn profile(conn: &Connection) -> crate::Result<Profile> {
    let v: Option<String> = conn
        .query_row(
            "SELECT value FROM setting WHERE key = 'tax.profile' AND deleted_at IS NULL",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(v.and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

pub fn tax(conn: &Connection, today: Date) -> crate::Result<Tax> {
    let fy = fy_of(today);
    let p = profile(conn)?;
    // Months of this FY so far (April is 1), but only those the bank lines
    // cover: a vault that starts in October spreads three months, not seven.
    let elapsed = (i64::from(today.month()) + 12 - 4) % 12 + 1;
    let covered: i64 = conn.query_row(
        "SELECT count(DISTINCT month) FROM d_txn WHERE fy = ?1",
        [fy],
        |r| r.get(0),
    )?;
    let months = covered.clamp(1, elapsed);
    let so_far: i64 = conn.query_row(
        "SELECT coalesce(sum(income_minor), 0) FROM d_txn WHERE fy = ?1",
        [fy],
        |r| r.get(0),
    )?;
    let invested: i64 = conn.query_row(
        "SELECT coalesce(sum(d.expense_minor), 0) FROM d_txn d JOIN category c ON c.id = d.category_id \
         LEFT JOIN category p ON p.id = c.parent_id \
         WHERE d.fy = ?1 AND (c.key LIKE 'invest%' OR p.key LIKE 'invest%')",
        [fy],
        |r| r.get(0),
    )?;
    // The months seen, spread over twelve; the owner's other income on top.
    let year = so_far * 12 / months + p.other_income_minor.max(0);
    let salaried = p.salaried.unwrap_or(true);
    let old = old_regime(year, salaried, &p);
    let new = new_regime(year, salaried);
    let (better, saves) = if new.tax_minor <= old.tax_minor {
        ("new", old.tax_minor - new.tax_minor)
    } else {
        ("old", new.tax_minor - old.tax_minor)
    };
    Ok(Tax {
        fy,
        months_seen: months,
        income_so_far_minor: so_far,
        income_year_minor: year,
        old,
        new,
        better,
        saves_minor: saves,
        invested_minor: invested,
        profile: p,
    })
}

// ------------------------------------------------------------------ tips

#[derive(Debug, Serialize)]
pub struct Tip {
    /// "warn", "good" or "idea".
    pub tone: &'static str,
    pub title: String,
    pub body: String,
}

fn rupees(minor: i64) -> String {
    let r = minor / 100;
    let s = r.abs().to_string();
    // Indian grouping: 12,34,567.
    let (head, tail) = if s.len() > 3 {
        s.split_at(s.len() - 3)
    } else {
        ("", s.as_str())
    };
    let mut out = String::new();
    let hb = head.as_bytes();
    for (i, c) in hb.iter().enumerate() {
        if i > 0 && (hb.len() - i) % 2 == 0 {
            out.push(',');
        }
        out.push(*c as char);
    }
    if !head.is_empty() {
        out.push(',');
    }
    out.push_str(tail);
    format!("{}₹{out}", if r < 0 { "-" } else { "" })
}

pub fn tips(plan: &crate::plan::Plan, nw: &NetWorth, tax: &Tax) -> Vec<Tip> {
    let mut t = Vec::new();
    match plan.emergency_months_x10 {
        Some(m) if m < 30 => t.push(Tip {
            tone: "warn",
            title: "Build the emergency fund first".into(),
            body: format!(
                "The cash you can reach covers {}.{} months of the usual essentials. Aim for 6 months ({}) before investing more.",
                m / 10,
                m % 10,
                rupees(plan.usual_essential_minor * 6)
            ),
        }),
        Some(m) if m > 120 => t.push(Tip {
            tone: "idea",
            title: "Cash is sitting idle".into(),
            body: format!(
                "You hold {}.{} months of essentials in cash. Keep 6 months; the rest ({}) could earn more in an FD or a debt fund.",
                m / 10,
                m % 10,
                rupees((plan.liquid_minor - plan.usual_essential_minor * 6).max(0))
            ),
        }),
        Some(_) => t.push(Tip {
            tone: "good",
            title: "Emergency fund is healthy".into(),
            body: "Your cash covers 3 or more months of essentials.".into(),
        }),
        None => {}
    }
    let saved: Vec<_> = plan.savings.iter().filter(|s| s.income_minor > 0).collect();
    if !saved.is_empty() {
        let inc: i64 = saved.iter().map(|s| s.income_minor).sum();
        let sv: i64 = saved.iter().map(|s| s.saved_minor).sum();
        let pct = sv * 100 / inc.max(1);
        t.push(if pct < 20 {
            Tip {
                tone: "warn",
                title: format!("You save {pct}% of what comes in"),
                body: "20% or more is a safe habit. Start with the biggest leak below.".into(),
            }
        } else {
            Tip {
                tone: "good",
                title: format!("You save {pct}% of what comes in"),
                body: "That is above the 20% mark. Keep it steady.".into(),
            }
        });
    }
    if let Some(l) = plan.leaks.first() {
        t.push(Tip {
            tone: "idea",
            title: format!("{} adds up", l.name),
            body: format!(
                "{} payments, about {} a month: {} a year. Cutting it by half keeps {} a year.",
                l.n,
                rupees(l.monthly_minor),
                rupees(l.yearly_minor),
                rupees(l.yearly_minor / 2)
            ),
        });
    }
    if tax.income_year_minor > 0 && tax.saves_minor > 0 {
        t.push(Tip {
            tone: "idea",
            title: format!(
                "The {} regime saves {}",
                tax.better,
                rupees(tax.saves_minor)
            ),
            body: "Tell your employer at the start of the year, and choose it when you file."
                .into(),
        });
    }
    if tax.better == "old" || tax.profile.c80_minor > 0 {
        let room = (15_000_000 - tax.profile.c80_minor).max(0);
        if room > 0 && tax.income_year_minor > 0 {
            t.push(Tip {
                tone: "idea",
                title: format!("{} of 80C room left", rupees(room)),
                body: "Only in the old regime: PPF, ELSS or EPF (VPF) up to ₹1.5 lakh a year."
                    .into(),
            });
        }
    }
    for l in nw
        .lines
        .iter()
        .filter(|l| l.value_minor < 0 && l.rate_bps.is_some_and(|r| r >= 1000))
    {
        t.push(Tip {
            tone: "warn",
            title: format!(
                "{} costs {}.{}%",
                l.name,
                l.rate_bps.unwrap_or(0) / 100,
                l.rate_bps.unwrap_or(0) % 100 / 10
            ),
            body: "Paying it off early earns that rate for sure: better than most investments."
                .into(),
        });
    }
    for g in plan.goals.iter().filter(|g| g.pct < 100) {
        if let Some(m) = g.monthly_minor
            && nw.monthly_saving_minor > 0
            && m > nw.monthly_saving_minor
        {
            t.push(Tip {
                tone: "warn",
                title: format!("{} needs {} a month", g.name, rupees(m)),
                body: format!(
                    "You usually save {} a month. Move the date or the target.",
                    rupees(nw.monthly_saving_minor)
                ),
            });
        }
    }
    t
}

#[derive(Debug, Serialize)]
pub struct Wealth {
    pub net_worth: NetWorth,
    pub tax: Tax,
    pub tips: Vec<Tip>,
}

pub fn wealth(conn: &Connection, today: Date) -> crate::Result<Wealth> {
    let plan = crate::plan::plan(conn, today)?;
    let saving = {
        let mut v: Vec<i64> = plan.savings.iter().map(|s| s.saved_minor).collect();
        v.sort_unstable();
        v.get(v.len() / 2).copied().unwrap_or(0)
    };
    let nw = net_worth(conn, saving)?;
    let tax = tax(conn, today)?;
    let tips = tips(&plan, &nw, &tax);
    Ok(Wealth {
        net_worth: nw,
        tax,
        tips,
    })
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn new_regime_is_nil_to_twelve_lakh_taxable() {
        // ₹12.75 lakh salary: 12 lakh taxable after ₹75,000: nil.
        assert_eq!(new_regime(127_500_000, true).tax_minor, 0);
        // ₹12.85 lakh: 12.1 lakh taxable; slab tax 61,500 but relief caps it at 10,000; +4% cess.
        assert_eq!(new_regime(128_500_000, true).tax_minor, 1_040_000);
        // ₹20 lakh salary: 19.25 lakh taxable: 20k + 40k + 60k + 65k*... (slab sum) + cess.
        let r = new_regime(200_000_000, true);
        // 4-8: 20,000; 8-12: 40,000; 12-16: 60,000; 16-19.25: 65,000 → 1,85,000 + 4% = 1,92,400.
        assert_eq!(r.tax_minor, 19_240_000);
    }

    #[test]
    fn old_regime_counts_capped_deductions() {
        let p = Profile {
            c80_minor: 20_000_000,
            d80_minor: 2_500_000,
            ..Profile::default()
        };
        // ₹10 lakh: −50k std −1.5L 80C (capped) −25k 80D = 7.75L taxable.
        let r = old_regime(100_000_000, true, &p);
        assert_eq!(r.taxable_minor, 77_500_000);
        // 2.5-5: 12,500; 5-7.75: 55,000 → 67,500 + 4% = 70,200.
        assert_eq!(r.tax_minor, 7_020_000);
        // ₹5 lakh taxable or less: nil after 87A.
        assert_eq!(
            old_regime(55_000_000, true, &Profile::default()).tax_minor,
            0
        );
    }

    #[test]
    fn indian_grouping() {
        assert_eq!(rupees(123_456_700), "₹12,34,567");
        assert_eq!(rupees(99_900), "₹999");
        assert_eq!(rupees(-150_000), "-₹1,500");
    }
}
