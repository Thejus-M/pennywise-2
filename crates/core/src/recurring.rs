//! Recurring payments: when the next one is due, and series found in the
//! bank lines (the same payee about every week, month, quarter or year, at
//! about the same amount).

use crate::calendar::{Date, days_in_month};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cadence {
    Weekly,
    Monthly,
    Quarterly,
    Yearly,
}

impl Cadence {
    pub fn parse(s: &str) -> Option<Cadence> {
        Some(match s {
            "weekly" => Cadence::Weekly,
            "monthly" => Cadence::Monthly,
            "quarterly" => Cadence::Quarterly,
            "yearly" => Cadence::Yearly,
            _ => return None,
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Cadence::Weekly => "weekly",
            Cadence::Monthly => "monthly",
            Cadence::Quarterly => "quarterly",
            Cadence::Yearly => "yearly",
        }
    }
    /// About how many days apart.
    pub fn days(self) -> i64 {
        match self {
            Cadence::Weekly => 7,
            Cadence::Monthly => 30,
            Cadence::Quarterly => 91,
            Cadence::Yearly => 365,
        }
    }
    /// How far from the due day a payment still counts as this one.
    pub fn slack(self) -> i64 {
        match self {
            Cadence::Weekly => 2,
            Cadence::Monthly => 6,
            Cadence::Quarterly => 10,
            Cadence::Yearly => 20,
        }
    }
    /// Per month, in paise, for an amount (a weekly ₹100 is about ₹433 a month).
    pub fn monthly(self, amount: i64) -> i64 {
        match self {
            Cadence::Weekly => amount * 52 / 12,
            Cadence::Monthly => amount,
            Cadence::Quarterly => amount / 3,
            Cadence::Yearly => amount / 12,
        }
    }
}

fn add_months(d: Date, n: i64, anchor_day: u8) -> Option<Date> {
    let total = d.year() as i64 * 12 + (d.month() as i64 - 1) + n;
    let y = total.div_euclid(12) as i32;
    let m = (total.rem_euclid(12) + 1) as u8;
    Date::new(y, m, anchor_day.min(days_in_month(y, m)))
}

/// The k-th due day from `start` (k = 0 is `start`). A monthly series on the
/// 31st falls on the last day of shorter months.
pub fn nth(start: Date, c: Cadence, k: i64) -> Option<Date> {
    match c {
        Cadence::Weekly => start.add_days(7 * k),
        Cadence::Monthly => add_months(start, k, start.day()),
        Cadence::Quarterly => add_months(start, 3 * k, start.day()),
        Cadence::Yearly => add_months(start, 12 * k, start.day()),
    }
}

/// The due day of the cycle `today` is in: the last due day on or before
/// `today + slack` (so a payment a few days early belongs to it). None
/// before the series starts.
pub fn current(start: Date, c: Cadence, today: Date) -> Option<(i64, Date)> {
    let lead = today.add_days(c.slack())?;
    if lead < start {
        return None;
    }
    let mut k = (start.days_until(lead) / c.days()).max(0) + 1;
    loop {
        let d = nth(start, c, k)?;
        if d <= lead {
            return Some((k, d));
        }
        if k == 0 {
            return None;
        }
        k -= 1;
    }
}

/// A payment seen for a payee: day and amount (signed, paise).
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    pub on: Date,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub cadence: Cadence,
    /// The usual amount (the median), signed.
    pub amount: i64,
    pub last: Date,
    pub next: Date,
    pub count: usize,
}

fn median(mut v: Vec<i64>) -> i64 {
    v.sort_unstable();
    v[v.len() / 2]
}

/// Is this payee's history a series? Needs 3 payments (2 for yearly) about
/// one cadence apart, with amounts within 15% of the usual one, and the last
/// one not too long ago. `seen` is sorted by day.
pub fn detect(seen: &[Seen], today: Date) -> Option<Found> {
    if seen.len() < 2 {
        return None;
    }
    let gaps: Vec<i64> = seen
        .windows(2)
        .map(|w| w[0].on.days_until(w[1].on))
        .collect();
    let gap = median(gaps.clone());
    let cadence = [
        Cadence::Weekly,
        Cadence::Monthly,
        Cadence::Quarterly,
        Cadence::Yearly,
    ]
    .into_iter()
    .find(|c| (gap - c.days()).abs() <= c.slack().max(3))?;
    let need = if cadence == Cadence::Yearly { 2 } else { 3 };
    // Use the tail that keeps the cadence (a payee paid once long ago and
    // monthly since still counts).
    let mut tail = seen.len();
    for (i, g) in gaps.iter().enumerate().rev() {
        if (g - cadence.days()).abs() <= cadence.slack().max(3) + 2 {
            tail = i;
        } else {
            break;
        }
    }
    let run = &seen[tail..];
    if run.len() < need {
        return None;
    }
    let amount = median(run.iter().map(|s| s.amount).collect());
    if amount == 0 {
        return None;
    }
    let close = run
        .iter()
        .filter(|s| (s.amount - amount).abs() * 100 <= amount.abs() * 15)
        .count();
    if close * 4 < run.len() * 3 {
        return None;
    }
    let last = run.last()?.on;
    let next = nth(last, cadence, 1)?;
    // Stopped: two cycles missed.
    if last.days_until(today) > 2 * cadence.days() + cadence.slack() {
        return None;
    }
    Some(Found {
        cadence,
        amount,
        last,
        next,
        count: run.len(),
    })
}

#[cfg(test)]
#[allow(clippy::inconsistent_digit_grouping)] // amounts are written as rupees_paise
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    #[test]
    fn month_ends_and_cycles() {
        let s = d("2026-01-31");
        assert_eq!(nth(s, Cadence::Monthly, 1), Some(d("2026-02-28")));
        assert_eq!(nth(s, Cadence::Monthly, 2), Some(d("2026-03-31")));
        let start = d("2026-01-05");
        assert_eq!(
            current(start, Cadence::Monthly, d("2026-03-20")),
            Some((2, d("2026-03-05")))
        );
        // A few days before the due day: already that cycle.
        assert_eq!(
            current(start, Cadence::Monthly, d("2026-04-01")),
            Some((3, d("2026-04-05")))
        );
        assert_eq!(current(start, Cadence::Monthly, d("2025-12-01")), None);
        assert_eq!(Cadence::Weekly.monthly(100_00), 433_33);
    }

    #[test]
    fn finds_a_monthly_bill_and_skips_noise() {
        let s = |on: &str, a: i64| Seen {
            on: d(on),
            amount: a,
        };
        let rent = [
            s("2026-08-01", -20_000_00),
            s("2026-09-01", -20_000_00),
            s("2026-10-02", -20_000_00),
            s("2026-11-01", -20_000_00),
        ];
        let f = detect(&rent, d("2026-11-20")).unwrap();
        assert_eq!(f.cadence, Cadence::Monthly);
        assert_eq!(f.amount, -20_000_00);
        assert_eq!(f.next, d("2026-12-01"));
        // Random spacing is not a series.
        let tea = [
            s("2026-10-01", -20_00),
            s("2026-10-03", -20_00),
            s("2026-10-19", -25_00),
            s("2026-11-30", -20_00),
        ];
        assert!(detect(&tea, d("2026-12-01")).is_none());
        // Stopped long ago.
        assert!(detect(&rent, d("2027-03-01")).is_none());
    }
}
