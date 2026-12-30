//! When to remind the user about credit cards: a bill to pay, and a card (or all cards together)
//! that uses more than 30% of its limit, which is bad for the credit score.
//!
//! A reminder is a day, an hour (local time) and a short text. The text never names the bank,
//! the card or an amount: it travels through a push service and sits in a file outside the vault.

use crate::calendar::Date;

/// What one card says now.
#[derive(Debug, Clone)]
pub struct CardFact {
    /// Stable for the card, so that one reminder is sent once.
    pub key: String,
    /// The newest bill: its due day and what is still to pay of it.
    pub due_on: Option<Date>,
    pub left_minor: i64,
    /// The day the next bill is made.
    pub closes_on: Option<Date>,
    /// What the card owes now, and its limit.
    pub owed_minor: i64,
    pub limit_minor: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub day: Date,
    pub hour: u8,
    /// One send for each tag.
    pub tag: String,
    pub text: String,
}

/// Use above this part of a limit is too much.
pub const GOOD_PERCENT: i64 = 30;
/// The hours of the due day: from the morning, every 5 hours.
pub const DUE_DAY_HOURS: [u8; 3] = [9, 14, 19];

fn above(owed: i64, limit: i64) -> bool {
    limit > 0 && owed * 100 > limit * GOOD_PERCENT
}

/// The reminders from `today` on (and today's, whatever the hour: the sender skips the past ones).
pub fn plan(cards: &[CardFact], today: Date) -> Vec<Reminder> {
    let mut out = Vec::new();
    let mut push = |day: Option<Date>, hour: u8, tag: String, text: &str| {
        if let Some(day) = day.filter(|d| today.days_until(*d) >= 0) {
            out.push(Reminder {
                day,
                hour,
                tag,
                text: text.into(),
            });
        }
    };
    for c in cards {
        if let Some(due) = c.due_on.filter(|_| c.left_minor > 0) {
            let tag = |what: &str| format!("{}:{due}:{what}", c.key);
            push(
                due.add_days(-7),
                10,
                tag("week"),
                "A credit card bill is due in 7 days.",
            );
            push(
                due.add_days(-1),
                10,
                tag("day"),
                "A credit card bill is due tomorrow.",
            );
            for h in DUE_DAY_HOURS {
                push(
                    Some(due),
                    h,
                    tag(&format!("today{h}")),
                    "A credit card bill is due today and is not paid yet.",
                );
            }
        }
        if let Some(limit) = c.limit_minor.filter(|l| above(c.owed_minor, *l)) {
            // Now, once for each bill cycle, and again a week before the bill is made.
            let cycle = c.closes_on.map(|d| d.to_string()).unwrap_or_default();
            push(
                Some(today),
                9,
                format!("{}:{cycle}:over", c.key),
                "A credit card uses more than 30% of its limit. Pay some of it before the bill is made.",
            );
            if limit > 0 {
                push(
                    c.closes_on.and_then(|d| d.add_days(-7)),
                    10,
                    format!("{}:{cycle}:over-week", c.key),
                    "A credit card bill is made in 7 days, and the card uses more than 30% of its limit.",
                );
            }
        }
    }
    let (owed, limit) = cards.iter().fold((0, 0), |(o, l), c| match c.limit_minor {
        Some(lim) if lim > 0 => (o + c.owed_minor.max(0), l + lim),
        _ => (o, l),
    });
    if above(owed, limit) {
        push(
            Some(today),
            9,
            format!("all:{}:over", today.to_string().get(..7).unwrap_or("")),
            "All your credit cards together use more than 30% of their limits.",
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }
    fn card(left: i64, owed: i64, limit: Option<i64>) -> CardFact {
        CardFact {
            key: "c1".into(),
            due_on: Some(d("2027-01-10")),
            left_minor: left,
            closes_on: Some(d("2027-01-20")),
            owed_minor: owed,
            limit_minor: limit,
        }
    }

    #[test]
    fn a_bill_to_pay_gives_a_week_a_day_and_three_on_the_day() {
        let p = plan(&[card(50_000, 50_000, Some(10_000_000))], d("2027-01-01"));
        let days: Vec<(String, u8)> = p.iter().map(|r| (r.day.to_string(), r.hour)).collect();
        assert_eq!(
            days,
            [
                ("2027-01-03".into(), 10),
                ("2027-01-09".into(), 10),
                ("2027-01-10".into(), 9),
                ("2027-01-10".into(), 14),
                ("2027-01-10".into(), 19)
            ]
        );
        assert!(p.iter().all(|r| !r.text.contains("500")));
    }

    #[test]
    fn a_paid_bill_gives_nothing_and_past_days_are_left_out() {
        assert!(plan(&[card(0, 0, Some(10_000_000))], d("2027-01-01")).is_empty());
        let p = plan(&[card(50_000, 50_000, None)], d("2027-01-09"));
        assert_eq!(p.len(), 4);
    }

    #[test]
    fn above_30_percent_warns_now_and_a_week_before_the_bill_is_made() {
        let p = plan(&[card(0, 3_100_000, Some(10_000_000))], d("2027-01-01"));
        let tags: Vec<&str> = p.iter().map(|r| r.tag.as_str()).collect();
        assert_eq!(
            tags,
            [
                "c1:2027-01-20:over",
                "c1:2027-01-20:over-week",
                "all:2027-01:over"
            ]
        );
        assert!(plan(&[card(0, 3_000_000, Some(10_000_000))], d("2027-01-01")).is_empty());
    }

    #[test]
    fn the_total_counts_all_cards_with_a_limit() {
        let a = CardFact {
            key: "a".into(),
            ..card(0, 2_100_000, Some(10_000_000))
        };
        let b = CardFact {
            key: "b".into(),
            ..card(0, 2_500_000, Some(5_000_000))
        };
        let p = plan(&[a, b], d("2027-01-01"));
        assert!(p.iter().any(|r| r.tag == "all:2027-01:over"));
        assert!(
            p.iter().any(|r| r.tag.starts_with("b:")) && !p.iter().any(|r| r.tag.starts_with("a:"))
        );
    }
}
