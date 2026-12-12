//! Local calendar dates (`docs/DATA-MODEL.md` R4). A payment's date is the bank's
//! local booking date; month, weekday and financial year all come from it.

use std::fmt;

/// A calendar date between 1900-01-01 and 2999-12-31.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    y: i32,
    m: u8,
    d: u8,
}

pub fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: i32, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(y) => 29,
        2 => 28,
        _ => 0,
    }
}

fn digits(s: &str) -> Option<u32> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

impl Date {
    pub fn new(y: i32, m: u8, d: u8) -> Option<Date> {
        ((1900..=2999).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= days_in_month(y, m))
            .then_some(Date { y, m, d })
    }

    /// Strict `YYYY-MM-DD`.
    pub fn parse(s: &str) -> Option<Date> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        Date::new(
            digits(&s[0..4])? as i32,
            digits(&s[5..7])? as u8,
            digits(&s[8..10])? as u8,
        )
    }

    pub fn year(self) -> i32 {
        self.y
    }
    pub fn month(self) -> u8 {
        self.m
    }
    pub fn day(self) -> u8 {
        self.d
    }

    /// Days since 1970-01-01 (H. Hinnant's civil algorithm).
    pub fn to_days(self) -> i64 {
        let (m, d) = (i64::from(self.m), i64::from(self.d));
        let y = i64::from(self.y) - i64::from(m <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    pub fn from_days(z: i64) -> Option<Date> {
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        Date::new(i32::try_from(y).ok()?, m as u8, d as u8)
    }

    /// 0 = Monday … 6 = Sunday.
    pub fn weekday(self) -> u8 {
        (self.to_days() + 3).rem_euclid(7) as u8
    }

    pub fn add_days(self, n: i64) -> Option<Date> {
        Date::from_days(self.to_days() + n)
    }

    /// `other - self` in days.
    pub fn days_until(self, other: Date) -> i64 {
        other.to_days() - self.to_days()
    }

    pub fn month_of(self) -> Month {
        Month {
            y: self.y,
            m: self.m,
        }
    }

    /// The financial year, named by the year it starts in: with `start_month` 4,
    /// 2026-04-01 and 2027-03-31 are both in FY 2026 ("2026-27").
    pub fn fy(self, start_month: u8) -> i32 {
        if self.m >= start_month.clamp(1, 12) {
            self.y
        } else {
            self.y - 1
        }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
}

/// A calendar month, `YYYY-MM`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month {
    y: i32,
    m: u8,
}

impl Month {
    pub fn new(y: i32, m: u8) -> Option<Month> {
        Date::new(y, m, 1).map(|d| d.month_of())
    }

    /// Strict `YYYY-MM`.
    pub fn parse(s: &str) -> Option<Month> {
        let b = s.as_bytes();
        if b.len() != 7 || b[4] != b'-' {
            return None;
        }
        Month::new(digits(&s[0..4])? as i32, digits(&s[5..7])? as u8)
    }

    pub fn first(self) -> Date {
        Date {
            y: self.y,
            m: self.m,
            d: 1,
        }
    }

    pub fn last(self) -> Date {
        Date {
            y: self.y,
            m: self.m,
            d: days_in_month(self.y, self.m),
        }
    }

    pub fn next(self) -> Option<Month> {
        self.last().add_days(1).map(Date::month_of)
    }

    pub fn prev(self) -> Option<Month> {
        self.first().add_days(-1).map(Date::month_of)
    }
}

impl fmt::Display for Month {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.y, self.m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    #[test]
    fn parse_and_validate() {
        assert_eq!(d("2024-02-29").to_string(), "2024-02-29");
        for bad in [
            "2023-02-29",
            "2026-13-01",
            "2026-04-31",
            "26-04-01",
            "2026-4-01",
            "+026-04-01",
        ] {
            assert!(Date::parse(bad).is_none(), "{bad}");
        }
        assert_eq!(Month::parse("2026-04").unwrap().to_string(), "2026-04");
        assert!(Month::parse("2026-00").is_none());
    }

    #[test]
    fn days_and_weekdays() {
        assert_eq!(d("1970-01-01").to_days(), 0);
        assert_eq!(d("1970-01-01").weekday(), 3); // Thursday
        assert_eq!(d("2026-12-10").weekday(), 3); // Thursday
        assert_eq!(d("2000-03-01").add_days(-1), Some(d("2000-02-29")));
        assert_eq!(d("1900-03-01").add_days(-1), Some(d("1900-02-28")));
        assert_eq!(d("2026-03-31").days_until(d("2026-04-01")), 1);
    }

    #[test]
    fn financial_year() {
        assert_eq!(d("2026-03-31").fy(4), 2025);
        assert_eq!(d("2026-04-01").fy(4), 2026);
        assert_eq!(d("2027-03-31").fy(4), 2026);
        assert_eq!(d("2026-01-01").fy(1), 2026);
    }

    #[test]
    fn months() {
        let m = Month::parse("2024-02").unwrap();
        assert_eq!(m.last(), d("2024-02-29"));
        assert_eq!(m.next().unwrap().to_string(), "2024-03");
        assert_eq!(
            Month::parse("2026-01").unwrap().prev().unwrap().to_string(),
            "2025-12"
        );
    }

    proptest::proptest! {
        #[test]
        fn days_round_trip(z in -25_567i64..376_000) {
            let date = Date::from_days(z).unwrap();
            proptest::prop_assert_eq!(date.to_days(), z);
            proptest::prop_assert_eq!(Date::parse(&date.to_string()), Some(date));
        }
    }
}
