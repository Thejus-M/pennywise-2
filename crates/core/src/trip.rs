//! Trips: where a trip stands against its dates and its budget.
//!
//! The store adds up a trip's payments; this module turns that sum, the dates and
//! today into what the Trips screen says ("₹4,200 left, about ₹1,400 a day for 3
//! days"). Today is passed in, so the result is the same for the same inputs.

use crate::calendar::Date;

/// Where a trip is in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Starts after today.
    Planned,
    /// Today is inside its dates.
    Now,
    /// Ended before today.
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Progress {
    pub status: Status,
    /// Days in the trip, first and last included.
    pub days: i64,
    /// Which day of the trip today is (1 = the first); 0 when not on the trip.
    pub day_of: i64,
    /// Days still to come on the trip, today included; 0 when not on the trip.
    pub days_left: i64,
    /// Days until a planned trip starts (0 = today); 0 otherwise.
    pub starts_in: i64,
    /// Budget less spending; negative when over. None without a budget.
    pub left_minor: Option<i64>,
    pub over_budget: bool,
    /// What is left spread over the days left (on a trip now), or over every day
    /// (a planned trip). None without a budget, when over it, or for a past trip.
    pub per_day_left_minor: Option<i64>,
    /// Spending so far spread over the days gone (the whole trip once it is over).
    pub per_day_spent_minor: i64,
}

/// A trip's place in time and its money against the budget.
///
/// `spent_minor` is money out on the trip (positive). A trip whose end is before
/// its start counts as one day.
pub fn progress(
    start: Date,
    end: Date,
    today: Date,
    spent_minor: i64,
    budget_minor: Option<i64>,
) -> Progress {
    let days = (start.days_until(end) + 1).max(1);
    let status = if today < start {
        Status::Planned
    } else if today > end {
        Status::Done
    } else {
        Status::Now
    };
    let (day_of, days_left, starts_in) = match status {
        Status::Now => {
            let d = start.days_until(today) + 1;
            (d, (days - d + 1).max(1), 0)
        }
        Status::Planned => (0, 0, today.days_until(start)),
        Status::Done => (0, 0, 0),
    };
    let left_minor = budget_minor.map(|b| b - spent_minor);
    let over_budget = left_minor.is_some_and(|l| l < 0);
    let per_day_left_minor = match (left_minor, status) {
        (Some(l), _) if l < 0 => None,
        (Some(l), Status::Now) => Some(l / days_left),
        (Some(l), Status::Planned) => Some(l / days),
        _ => None,
    };
    let gone = match status {
        Status::Now => day_of,
        Status::Done => days,
        Status::Planned => 1,
    };
    Progress {
        status,
        days,
        day_of,
        days_left,
        starts_in,
        left_minor,
        over_budget,
        per_day_left_minor,
        per_day_spent_minor: spent_minor / gone.max(1),
    }
}

/// Top-level categories that are what a trip costs (getting there, staying, eating).
/// Other spending in a trip's dates shows as "also bought on the trip".
const TRIP_COSTS: &[&str] = &[
    "travel",
    "transport",
    "food out",
    "eating out",
    "food",
    "stay",
    "hotel",
    "hotels",
    "fuel",
    "entertainment",
];

/// Whether a top-level category is a trip cost (case does not matter).
pub fn is_trip_cost(category: &str) -> bool {
    let c = category.trim().to_lowercase();
    TRIP_COSTS.contains(&c.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    #[test]
    fn on_a_trip_now_spreads_what_is_left_over_the_days_left() {
        let p = progress(
            d("2026-12-10"),
            d("2026-12-14"),
            d("2026-12-12"),
            40_000,
            Some(100_000),
        );
        assert_eq!(p.status, Status::Now);
        assert_eq!((p.days, p.day_of, p.days_left), (5, 3, 3));
        assert_eq!(p.left_minor, Some(60_000));
        assert_eq!(p.per_day_left_minor, Some(20_000));
        assert_eq!(p.per_day_spent_minor, 13_333);
        assert!(!p.over_budget);
    }

    #[test]
    fn over_budget_has_no_per_day_left() {
        let p = progress(
            d("2026-12-10"),
            d("2026-12-14"),
            d("2026-12-14"),
            120_000,
            Some(100_000),
        );
        assert!(p.over_budget);
        assert_eq!(p.left_minor, Some(-20_000));
        assert_eq!(p.per_day_left_minor, None);
        assert_eq!(p.days_left, 1);
    }

    #[test]
    fn planned_and_done() {
        let p = progress(
            d("2026-12-20"),
            d("2026-12-21"),
            d("2026-12-12"),
            0,
            Some(10_000),
        );
        assert_eq!(
            (p.status, p.starts_in, p.per_day_left_minor),
            (Status::Planned, 8, Some(5_000))
        );
        let p = progress(
            d("2026-11-01"),
            d("2026-11-04"),
            d("2026-12-12"),
            8_000,
            None,
        );
        assert_eq!(
            (p.status, p.per_day_spent_minor, p.left_minor),
            (Status::Done, 2_000, None)
        );
    }

    #[test]
    fn trip_costs_ignore_case() {
        assert!(is_trip_cost("Travel"));
        assert!(is_trip_cost(" food out "));
        assert!(!is_trip_cost("Groceries"));
    }
}
