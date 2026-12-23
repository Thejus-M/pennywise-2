//! One rule for "does the ledger agree with the bank".
//!
//! The ledger balance of an account at the end of a day is its opening balance
//! (true at the end of `opening_date`) plus the payments booked after it, up to
//! that day. The bank's own balance after the last line of a day is the truth.
//! The difference between the two, day by day, shows where the ledger lost or
//! doubled a payment: the difference changes on exactly that day.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayDiff {
    pub day: String,
    pub bank_minor: i64,
    pub ledger_minor: i64,
    /// Ledger minus bank. Negative: the ledger has too little money (a credit is
    /// missing or a debit is doubled). Positive: too much.
    pub diff_minor: i64,
}

/// The ledger balance at the end of `day`; `daily` is (day, sum of payments), by day.
pub fn ledger_at(opening: i64, opening_date: &str, daily: &[(String, i64)], day: &str) -> i64 {
    opening
        + daily
            .iter()
            .filter(|(d, _)| d.as_str() > opening_date && d.as_str() <= day)
            .map(|(_, a)| a)
            .sum::<i64>()
}

/// The ledger against the bank's end-of-day balances (`bank`: (day, balance), by day).
/// Days up to the opening date are left out: the opening stands for them.
pub fn day_diffs(
    opening: i64,
    opening_date: &str,
    daily: &[(String, i64)],
    bank: &[(String, i64)],
) -> Vec<DayDiff> {
    bank.iter()
        .filter(|(d, _)| d.as_str() > opening_date)
        .map(|(d, b)| {
            let l = ledger_at(opening, opening_date, daily, d);
            DayDiff {
                day: d.clone(),
                bank_minor: *b,
                ledger_minor: l,
                diff_minor: l - b,
            }
        })
        .collect()
}

/// The days on which the difference changed: each is a payment the ledger
/// lost or doubled (`change_minor` is by how much the ledger moved away).
pub fn change_points(diffs: &[DayDiff]) -> Vec<(DayDiff, i64)> {
    let mut prev = 0;
    let mut out = Vec::new();
    for d in diffs {
        if d.diff_minor != prev {
            out.push((d.clone(), d.diff_minor - prev));
            prev = d.diff_minor;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: &str) -> String {
        x.to_string()
    }

    #[test]
    fn a_missing_credit_shows_on_its_day_and_stays() {
        // Opening 1000 on 01-01. Bank: +500 on 01-02 (1500), -200 on 01-03 (1300), -100 on 01-04 (1200).
        // The ledger lost the +500.
        let daily = vec![(s("2026-01-03"), -200), (s("2026-01-04"), -100)];
        let bank = vec![
            (s("2026-01-02"), 1500),
            (s("2026-01-03"), 1300),
            (s("2026-01-04"), 1200),
        ];
        let d = day_diffs(1000, "2026-01-01", &daily, &bank);
        assert_eq!(
            d.iter().map(|x| x.diff_minor).collect::<Vec<_>>(),
            vec![-500, -500, -500]
        );
        let c = change_points(&d);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].0.day, "2026-01-02");
        assert_eq!(c[0].1, -500);
    }

    #[test]
    fn a_doubled_debit_and_a_match() {
        let daily = vec![
            (s("2026-01-02"), -300),
            (s("2026-01-02"), -300),
            (s("2026-01-03"), 50),
        ];
        let bank = vec![(s("2026-01-02"), 700), (s("2026-01-03"), 750)];
        let d = day_diffs(1000, "2026-01-01", &daily, &bank);
        assert_eq!(d[0].diff_minor, -300);
        assert_eq!(change_points(&d).len(), 1);
        let ok = day_diffs(
            1000,
            "2026-01-01",
            &[(s("2026-01-02"), -300)],
            &[(s("2026-01-02"), 700)],
        );
        assert!(change_points(&ok).is_empty());
    }

    #[test]
    fn days_up_to_the_opening_date_are_left_out() {
        let d = day_diffs(
            1000,
            "2026-01-05",
            &[],
            &[(s("2026-01-05"), 1000), (s("2026-01-04"), 900)],
        );
        assert!(d.is_empty());
    }
}
