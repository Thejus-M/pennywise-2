//! Money as integer minor units (paise for INR). See `docs/DATA-MODEL.md` R5.

use std::fmt;

/// The largest amount accepted: ₹10,00,00,00,00,000 (10 lakh crore) in paise.
pub const MAX_ABS_MINOR: i64 = 1_000_000_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoneyError {
    Empty,
    Invalid,
    /// Finer than one paisa (for example `1.234`).
    TooPrecise,
    TooLarge,
}

impl fmt::Display for MoneyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            MoneyError::Empty => "no amount",
            MoneyError::Invalid => "not an amount",
            MoneyError::TooPrecise => "an amount has at most 2 decimals",
            MoneyError::TooLarge => "amount is too large",
        })
    }
}

impl std::error::Error for MoneyError {}

/// Parse an amount as a bank file writes it: an optional currency mark (`₹`, `Rs`,
/// `Rs.`, `INR`), a sign (`-`, `+`, a trailing `-`, or `(…)`), digits with any comma
/// grouping, decimals (only zeros after the second), and an optional `Dr`/`Cr`
/// suffix. `Dr` makes the amount negative, `Cr` positive.
pub fn parse_amount(s: &str) -> Result<i64, MoneyError> {
    parse(s, false)
}

/// Parse an amount the user types: like [`parse_amount`] without `Dr`/`Cr`, plus the
/// shorthands `k` (thousand), `l`/`lac`/`lakh` and `cr`/`crore`: `2.5k` is ₹2,500.
pub fn parse_typed(s: &str) -> Result<i64, MoneyError> {
    parse(s, true)
}

fn strip_suffix_ci<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    let n = s.len().checked_sub(suffix.len())?;
    (s.is_char_boundary(n) && s[n..].eq_ignore_ascii_case(suffix)).then(|| &s[..n])
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    (s.len() >= prefix.len()
        && s.is_char_boundary(prefix.len())
        && s[..prefix.len()].eq_ignore_ascii_case(prefix))
    .then(|| &s[prefix.len()..])
}

fn parse(input: &str, typed: bool) -> Result<i64, MoneyError> {
    let mut s = input.trim();
    if s.is_empty() {
        return Err(MoneyError::Empty);
    }
    let mut neg = false;
    let mut signs = 0;
    if let Some(inner) = s.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        neg = true;
        signs += 1;
        s = inner.trim();
    }

    // Suffix: Dr/Cr (bank) or a multiplier (typed). Whole paise per unit.
    let mut mult: i128 = 1;
    let mut drcr: Option<bool> = None;
    if typed {
        for (suf, m) in [
            ("crore", 10_000_000),
            ("cr", 10_000_000),
            ("lakh", 100_000),
            ("lac", 100_000),
            ("l", 100_000),
            ("k", 1_000),
        ] {
            if let Some(rest) = strip_suffix_ci(s, suf) {
                if rest.ends_with(|c: char| c.is_ascii_digit() || c == '.' || c == ' ') {
                    s = rest.trim_end();
                    mult = m;
                }
                break;
            }
        }
    } else {
        for (suf, is_dr) in [("dr.", true), ("dr", true), ("cr.", false), ("cr", false)] {
            if let Some(rest) = strip_suffix_ci(s, suf) {
                s = rest.trim_end();
                drcr = Some(is_dr);
                break;
            }
        }
        if let Some(rest) = s.strip_suffix('-') {
            s = rest.trim_end();
            neg = !neg;
            signs += 1;
        }
    }

    // Leading sign and currency marks, in any order.
    loop {
        let before = s;
        if let Some(r) = s.strip_prefix('-').or_else(|| s.strip_prefix('−')) {
            neg = !neg;
            signs += 1;
            s = r;
        } else if let Some(r) = s.strip_prefix('+') {
            signs += 1;
            s = r;
        } else if let Some(r) = s.strip_prefix('₹') {
            s = r;
        } else if let Some(r) = strip_prefix_ci(s, "inr") {
            s = r;
        } else if let Some(r) = strip_prefix_ci(s, "rs.").or_else(|| strip_prefix_ci(s, "rs")) {
            s = r;
        }
        s = s.trim_start();
        if s == before {
            break;
        }
    }
    if signs > 1 || (signs > 0 && drcr.is_some()) {
        return Err(MoneyError::Invalid);
    }

    let (int_part, frac_part) = match s.split_once('.') {
        Some((i, f)) => (i, f),
        None => (s, ""),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return Err(MoneyError::Invalid);
    }
    if int_part.starts_with(',') || int_part.ends_with(',') || int_part.contains(",,") {
        return Err(MoneyError::Invalid);
    }
    let digits: String = int_part.chars().filter(|&c| c != ',').collect();
    if !digits.chars().all(|c| c.is_ascii_digit()) || !frac_part.chars().all(|c| c.is_ascii_digit())
    {
        return Err(MoneyError::Invalid);
    }
    let digits = digits.trim_start_matches('0');
    if digits.len() > 16 {
        return Err(MoneyError::TooLarge);
    }
    let frac = frac_part.trim_end_matches('0');
    if frac.len() > 9 {
        return Err(MoneyError::TooPrecise);
    }
    let mut mantissa: i128 = 0;
    for c in digits.chars().chain(frac.chars()) {
        mantissa = mantissa * 10 + i128::from(c as u8 - b'0');
    }
    let scale = 10i128.pow(frac.len() as u32);
    let scaled = mantissa * mult * 100;
    if scaled % scale != 0 {
        return Err(MoneyError::TooPrecise);
    }
    let minor = scaled / scale;
    if minor > i128::from(MAX_ABS_MINOR) {
        return Err(MoneyError::TooLarge);
    }
    let minor = minor as i64;
    Ok(match drcr {
        Some(true) => -minor,
        Some(false) => minor,
        None if neg => -minor,
        None => minor,
    })
}

/// Digits with Indian grouping: `12345678` → `1,23,45,678`.
pub fn group_indian(n: u64) -> String {
    let s = n.to_string();
    if s.len() <= 3 {
        return s;
    }
    let (mut head, last3) = s.split_at(s.len() - 3);
    let mut parts = Vec::new();
    while head.len() > 2 {
        let (a, b) = head.split_at(head.len() - 2);
        parts.push(b);
        head = a;
    }
    parts.push(head);
    parts.reverse();
    format!("{},{last3}", parts.join(","))
}

/// `₹1,23,456.78`, or `-₹1,23,456.78`.
pub fn format_inr(minor: i64) -> String {
    let sign = if minor < 0 { "-" } else { "" };
    let abs = minor.unsigned_abs();
    format!("{sign}₹{}.{:02}", group_indian(abs / 100), abs % 100)
}

/// `-1234.50`: plain decimal text for files and logs-free exports.
pub fn format_plain(minor: i64) -> String {
    let sign = if minor < 0 { "-" } else { "" };
    let abs = minor.unsigned_abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

/// `n / d`, rounded half to even. `d` must be positive.
pub fn div_round_half_even(n: i128, d: i128) -> i128 {
    debug_assert!(d > 0);
    let q = n.div_euclid(d);
    let r = n.rem_euclid(d);
    match (2 * r).cmp(&d) {
        std::cmp::Ordering::Less => q,
        std::cmp::Ordering::Greater => q + 1,
        std::cmp::Ordering::Equal => q + (q & 1),
    }
}

/// Value of `units_e6` units at `price_minor` per unit, rounded half to even.
pub fn mul_units_price(units_e6: i64, price_minor: i64) -> i64 {
    let v = div_round_half_even(i128::from(units_e6) * i128::from(price_minor), 1_000_000);
    v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

/// Split `total` in proportion to `weights` so the parts sum exactly to `total`
/// (largest remainder; ties go to the earlier weight). `None` when all weights are 0.
pub fn largest_remainder(total: i64, weights: &[u64]) -> Option<Vec<i64>> {
    let sum: u128 = weights.iter().map(|&w| u128::from(w)).sum();
    if sum == 0 {
        return None;
    }
    let abs = u128::from(total.unsigned_abs());
    let mut parts: Vec<u128> = Vec::with_capacity(weights.len());
    let mut rems: Vec<(u128, usize)> = Vec::with_capacity(weights.len());
    for (i, &w) in weights.iter().enumerate() {
        let x = abs * u128::from(w);
        parts.push(x / sum);
        rems.push((x % sum, i));
    }
    let given: u128 = parts.iter().sum();
    let mut left = abs - given;
    rems.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, i) in rems {
        if left == 0 {
            break;
        }
        parts[i] += 1;
        left -= 1;
    }
    Some(
        parts
            .into_iter()
            .map(|p| if total < 0 { -(p as i64) } else { p as i64 })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bank_amounts() {
        let ok = [
            ("1,23,456.78", 12_345_678),
            ("123456.78", 12_345_678),
            ("1,234.5", 123_450),
            ("₹ 1,234.00", 123_400),
            ("Rs. 99", 9_900),
            ("INR 10", 1_000),
            ("-250", -25_000),
            ("(250.00)", -25_000),
            ("250.00-", -25_000),
            ("500.00 Dr", -50_000),
            ("500.00 DR.", -50_000),
            ("500.00Cr", 50_000),
            ("1234.500", 123_450),
            (".5", 50),
            ("0", 0),
            ("₹-5", -500),
        ];
        for (s, want) in ok {
            assert_eq!(parse_amount(s), Ok(want), "{s}");
        }
        let bad = [
            ("", MoneyError::Empty),
            ("abc", MoneyError::Invalid),
            ("1.234", MoneyError::TooPrecise),
            ("--5", MoneyError::Invalid),
            ("-5 Dr", MoneyError::Invalid),
            ("1,,000", MoneyError::Invalid),
            ("1 000", MoneyError::Invalid),
            ("99999999999999999", MoneyError::TooLarge),
            ("2k", MoneyError::Invalid),
        ];
        for (s, want) in bad {
            assert_eq!(parse_amount(s), Err(want), "{s}");
        }
    }

    #[test]
    fn typed_amounts() {
        let ok = [
            ("2.5k", 250_000),
            ("2.5 K", 250_000),
            ("1l", 10_000_000),
            ("1.25 lakh", 12_500_000),
            ("2cr", 2_000_000_000),
            ("250", 25_000),
            ("-40", -4_000),
        ];
        for (s, want) in ok {
            assert_eq!(parse_typed(s), Ok(want), "{s}");
        }
        assert_eq!(parse_typed("500 Dr"), Err(MoneyError::Invalid));
        assert_eq!(parse_typed("1.0001k"), Ok(100_010));
        assert_eq!(parse_typed("1.000001k"), Err(MoneyError::TooPrecise));
    }

    #[test]
    fn formatting() {
        assert_eq!(format_inr(12_345_678), "₹1,23,456.78");
        assert_eq!(format_inr(-5), "-₹0.05");
        assert_eq!(format_inr(100_000_000_000), "₹1,00,00,00,000.00");
        assert_eq!(format_plain(-123_450), "-1234.50");
        assert_eq!(group_indian(999), "999");
        assert_eq!(group_indian(1_000), "1,000");
        assert_eq!(group_indian(100_000), "1,00,000");
    }

    #[test]
    fn rounding_and_splits() {
        assert_eq!(div_round_half_even(5, 2), 2);
        assert_eq!(div_round_half_even(7, 2), 4);
        assert_eq!(div_round_half_even(-5, 2), -2);
        assert_eq!(div_round_half_even(-7, 2), -4);
        // 1.5 units at ₹10.01 = ₹15.015, half to even = ₹15.02
        assert_eq!(mul_units_price(1_500_000, 1_001), 1_502);
        assert_eq!(largest_remainder(100, &[1, 1, 1]), Some(vec![34, 33, 33]));
        assert_eq!(
            largest_remainder(-100, &[1, 1, 1]),
            Some(vec![-34, -33, -33])
        );
        assert_eq!(largest_remainder(5, &[0, 0]), None);
    }

    proptest::proptest! {
        #[test]
        fn format_then_parse_round_trips(m in -MAX_ABS_MINOR..=MAX_ABS_MINOR) {
            proptest::prop_assert_eq!(parse_amount(&format_inr(m)), Ok(m));
            proptest::prop_assert_eq!(parse_amount(&format_plain(m)), Ok(m));
            proptest::prop_assert_eq!(parse_typed(&format_inr(m)), Ok(m));
        }

        #[test]
        fn splits_sum_exactly(total in -10_000_000i64..10_000_000, w in proptest::collection::vec(0u64..1000, 1..8)) {
            if let Some(parts) = largest_remainder(total, &w) {
                proptest::prop_assert_eq!(parts.iter().sum::<i64>(), total);
            }
        }
    }
}
