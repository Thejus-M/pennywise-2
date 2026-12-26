//! Linking a read bill to the payment that paid for it (build step 15).
//!
//! The rules and weights are those of the first Pennywise's bill reader
//! (receipt-ledger-stitcher `match.py`), measured on real bills:
//!
//! - **The amount counts most**: a bank debit matches a bill's grand total to
//!   the paisa; a rupee off is rounding; 1 % (at least ₹5) is the limit.
//! - **Dates drift by a day or two**: a card settles later than the purchase.
//! - **The merchant can veto**: a name that clearly disagrees takes points
//!   away (a ₹250 restaurant bill is not a ₹250 cinema ticket).
//!
//! A bill is linked without asking only when the best payment scores at least
//! [`AUTO_FLOOR`] and beats the next by [`AUTO_MARGIN`]; a wrong link is worse
//! than none.

use crate::calendar::Date;
use std::collections::BTreeSet;

pub const AUTO_FLOOR: i32 = 85;
pub const AUTO_MARGIN: i32 = 15;
/// The most days between a bill and its payment.
pub const MAX_DAYS: i64 = 5;

/// Words that never identify a shop (rails, banks, places, filler).
const NOISE: &[&str] = &[
    "UPI", "P2M", "P2A", "P2V", "DR", "CR", "NEFT", "IMPS", "RTGS", "ACH", "NACH", "ECS", "BANK",
    "LTD", "LIMITED", "PVT", "PRIVATE", "INDIA", "COM", "THE", "AND", "PAY", "PAYMENT", "PAYMENTS",
    "TRANSFER", "TO", "FROM", "BRN", "POS", "ATM", "REF", "TXN", "STORE", "SHOP", "RETAIL", "IN",
    "OF", "AT", "HDFC", "ICICI", "AXIS", "SBI", "KOTAK", "YES", "IDFC", "INDUSIND", "PNB",
    "CANARA", "UNION", "FEDERAL", "RBL", "AU", "BOB", "PAYTM", "GPAY", "PHONEPE",
];

/// The identifying words of a shop name.
pub fn tokens(text: &str) -> BTreeSet<String> {
    text.to_uppercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| {
            t.len() >= 3
                && !NOISE.contains(t)
                && !t.chars().all(|c| c.is_ascii_digit())
                && !(t.len() > 12 && t.chars().any(|c| c.is_ascii_digit()))
        })
        .map(str::to_string)
        .collect()
}

/// One name inside the other: "KSBC" in "KSBCFL01".
fn partial(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    a.iter().any(|x| {
        b.iter().any(|y| {
            x.len() >= 4 && y.len() >= 4 && (x.contains(y.as_str()) || y.contains(x.as_str()))
        })
    })
}

#[derive(Debug, Clone)]
pub struct Bill {
    pub total_minor: i64,
    pub day: Option<Date>,
    pub merchant: Option<String>,
    /// A pump's slip: a card pays 1% more than it says.
    pub fuel: bool,
}

#[derive(Debug, Clone)]
pub struct Txn {
    pub id: String,
    pub day: Date,
    pub amount_minor: i64,
    /// The bank text and the payee name, for the merchant check.
    pub words: String,
    /// Paid by credit card (a card's posting date can lag two days).
    pub card: bool,
}

/// Pennywise 1's auto-link rules, tried in order. The first rule that finds
/// any payment decides, and links only when it finds exactly one:
/// 1. same day, exact total; 2. one day apart, exact total;
/// 3. two days apart, exact total, card payments only; 4. same day, within 50 paise;
/// 5. petrol by card, two days apart, with the card's surcharge on the total;
/// 6. up to [`MAX_DAYS`] apart, exact total: the nearest day, unless the shop's
///    name says something else (then it is only suggested).
///
/// Returns the payment and the rule's name.
pub fn strict_pick<'a>(b: &Bill, txns: &'a [Txn]) -> Option<(&'a str, &'static str)> {
    let day = b.day?;
    let taxed = |t: &Txn| t.card && crate::fuel::with_surcharge(-t.amount_minor, b.total_minor);
    // A pump's slip belongs to a payment at a pump: another payment of the same amount does not count beside one.
    let at_pump = |t: &Txn| {
        crate::fuel::sells(&t.words)
            && day.days_until(t.day).abs() <= 2
            && (-t.amount_minor == b.total_minor || taxed(t))
    };
    let pumps_only = b.fuel && txns.iter().any(at_pump);
    let txns = || txns.iter().filter(|t| !pumps_only || at_pump(t));
    let rules: [(&'static str, i64, i64, bool); 4] = [
        ("same-day", 0, 0, false),
        ("near-day", 1, 0, false),
        ("card-lag", 2, 0, true),
        ("round-off", 0, 50, false),
    ];
    for (name, days, paise, card_only) in rules {
        let hits: Vec<&Txn> = txns()
            .filter(|t| {
                day.days_until(t.day).abs() <= days
                    && (-t.amount_minor - b.total_minor).abs() <= paise
                    && (!card_only || t.card)
            })
            .collect();
        match hits.as_slice() {
            [] => continue,
            [one] => return Some((one.id.as_str(), name)),
            _ => return None,
        }
    }
    if !b.fuel {
        let t = nearest_exact(b.total_minor, day, MAX_DAYS, txns())?;
        return (!names_differ(b, t)).then_some((t.id.as_str(), "nearest-day"));
    }
    let mut hits = txns().filter(|t| taxed(t) && day.days_until(t.day).abs() <= 2);
    match (hits.next(), hits.next()) {
        (Some(t), None) => Some((t.id.as_str(), "card-surcharge")),
        _ => None,
    }
}

/// The payment of exactly this amount on the nearest day; `None` when there is
/// none within `days`, or two are as near. On 150 real links with the exact
/// amount this found the right payment every time.
pub fn nearest_exact<'a>(
    total_minor: i64,
    day: Date,
    days: i64,
    txns: impl Iterator<Item = &'a Txn>,
) -> Option<&'a Txn> {
    let mut hits: Vec<(i64, &Txn)> = txns
        .filter(|t| -t.amount_minor == total_minor)
        .map(|t| (day.days_until(t.day).abs(), t))
        .filter(|(d, _)| *d <= days)
        .collect();
    hits.sort_by_key(|(d, _)| *d);
    match hits.as_slice() {
        [] => None,
        [(a, _), (b, _), ..] if a == b => None,
        [(_, t), ..] => Some(t),
    }
}

/// Both sides name a shop, and no word of the two is alike.
fn names_differ(b: &Bill, t: &Txn) -> bool {
    let bw = b.merchant.as_deref().map(tokens).unwrap_or_default();
    let tw = tokens(&t.words);
    !bw.is_empty() && !tw.is_empty() && bw.is_disjoint(&tw) && !partial(&bw, &tw)
}

/// 0 to 100; 0 means "cannot be this payment".
pub fn score(b: &Bill, t: &Txn) -> i32 {
    if t.amount_minor >= 0 || b.total_minor <= 0 {
        return 0;
    }
    let gap = (-t.amount_minor - b.total_minor).abs();
    let mut points = if gap <= 1 {
        60
    } else if gap <= 100 {
        55
    } else if gap <= (b.total_minor / 100).max(500) {
        40
    } else {
        return 0;
    };
    if let Some(d) = b.day {
        match d.days_until(t.day).abs() {
            0 => points += 25,
            1 => points += 18,
            2..=3 => points += 8,
            4..=MAX_DAYS => points += 2,
            _ => return 0,
        }
    }
    let bw = b.merchant.as_deref().map(tokens).unwrap_or_default();
    let tw = tokens(&t.words);
    if !bw.is_empty() && !tw.is_empty() {
        let shared = bw.intersection(&tw).count() as i32;
        if shared > 0 {
            points += (6 + 3 * shared).min(15);
        } else if partial(&bw, &tw) {
            points += 6;
        } else {
            points -= 15;
        }
    }
    points.clamp(0, 100)
}

/// The best payments for a bill, best first (only those that could be it).
pub fn rank(b: &Bill, txns: &[Txn]) -> Vec<(String, i32)> {
    let mut out: Vec<(String, i32, i64)> = txns
        .iter()
        .map(|t| (t, score(b, t)))
        .filter(|(_, s)| *s > 0)
        .map(|(t, s)| {
            (
                t.id.clone(),
                s,
                b.day.map(|d| d.days_until(t.day).abs()).unwrap_or(999),
            )
        })
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
    out.into_iter().map(|(id, s, _)| (id, s)).take(10).collect()
}

/// The payment to link without asking, if one is clear enough.
pub fn auto_pick(ranked: &[(String, i32)]) -> Option<&str> {
    let (id, best) = ranked.first()?;
    if *best < AUTO_FLOOR {
        return None;
    }
    if ranked.get(1).is_some_and(|(_, s)| best - s < AUTO_MARGIN) {
        return None;
    }
    Some(id)
}

/// A score as 1 to 3 dots, for the screen.
pub fn certainty(score: i32) -> u8 {
    match score {
        s if s >= AUTO_FLOOR => 3,
        s if s >= 70 => 2,
        _ => 1,
    }
}

#[cfg(test)]
#[allow(clippy::inconsistent_digit_grouping)] // amounts are written as rupees_paise
mod tests {
    use super::*;

    fn t(id: &str, day: &str, amt: i64, words: &str) -> Txn {
        Txn {
            id: id.into(),
            day: Date::parse(day).unwrap(),
            amount_minor: amt,
            words: words.into(),
            card: false,
        }
    }

    #[test]
    fn strict_rules_in_pennywise_1_order() {
        let b = bill(50_000, "2026-12-08", "Fresh Mart");
        // Same day exact wins over a near-day exact.
        let x = [
            t("a", "2026-12-08", -50_000, ""),
            t("b", "2026-12-09", -50_000, ""),
        ];
        assert_eq!(strict_pick(&b, &x), Some(("a", "same-day")));
        // Two on the same day: no link.
        let x = [
            t("a", "2026-12-08", -50_000, ""),
            t("b", "2026-12-08", -50_000, ""),
        ];
        assert_eq!(strict_pick(&b, &x), None);
        // One day apart.
        let x = [t("a", "2026-12-09", -50_000, "")];
        assert_eq!(strict_pick(&b, &x), Some(("a", "near-day")));
        // Some days apart: the nearest one, unless it names another shop or two are as near.
        let mut c = t("a", "2026-12-10", -50_000, "");
        assert_eq!(
            strict_pick(&b, std::slice::from_ref(&c)),
            Some(("a", "nearest-day"))
        );
        let x = [c.clone(), t("b", "2026-12-12", -50_000, "")];
        assert_eq!(strict_pick(&b, &x), Some(("a", "nearest-day")));
        let x = [c.clone(), t("b", "2026-12-06", -50_000, "")];
        assert_eq!(strict_pick(&b, &x), None);
        let x = [t("a", "2026-12-10", -50_000, "GALAXY CINEMAS")];
        assert_eq!(strict_pick(&b, &x), None);
        let x = [t("a", "2026-12-14", -50_000, "")];
        assert_eq!(strict_pick(&b, &x), None);
        c.card = true;
        assert_eq!(strict_pick(&b, &[c]), Some(("a", "card-lag")));
        // Petrol by card: 1% more, or 1% and the tax on it. Only one such payment.
        let mut c = t("a", "2026-12-10", -50_590, "");
        c.card = true;
        assert_eq!(strict_pick(&b, std::slice::from_ref(&c)), None);
        let slip = Bill {
            fuel: true,
            ..b.clone()
        };
        assert_eq!(
            strict_pick(&slip, std::slice::from_ref(&c)),
            Some(("a", "card-surcharge"))
        );
        let mut two = c.clone();
        (two.id, two.amount_minor) = ("b".into(), -50_500);
        assert_eq!(strict_pick(&slip, &[c.clone(), two]), None);
        // Another payment has the very amount of the slip, but this one is at a pump.
        let shop = t("shop", "2026-12-08", -50_000, "DEMO GROCERY");
        let mut pump = c.clone();
        assert_eq!(
            strict_pick(&slip, &[shop.clone(), pump.clone()]),
            Some(("shop", "same-day"))
        );
        pump.words = "DEMO PETROL PUMP".into();
        assert_eq!(
            strict_pick(&slip, &[shop, pump]),
            Some(("a", "card-surcharge"))
        );
        c.card = false;
        assert_eq!(strict_pick(&slip, &[c]), None);
        // Round off: same day, within 50 paise.
        let x = [t("a", "2026-12-08", -50_040, "")];
        assert_eq!(strict_pick(&b, &x), Some(("a", "round-off")));
        let x = [t("a", "2026-12-08", -50_060, "")];
        assert_eq!(strict_pick(&b, &x), None);
    }

    fn bill(total: i64, day: &str, m: &str) -> Bill {
        Bill {
            total_minor: total,
            day: Date::parse(day),
            merchant: Some(m.into()),
            fuel: false,
        }
    }

    #[test]
    fn exact_same_day_same_shop_links() {
        let b = bill(402_00, "2026-12-09", "Demo Kirana Store");
        let r = rank(
            &b,
            &[
                t("a", "2026-12-09", -402_00, "UPI/DR/1/DEMO KIRANA/SBIN/x"),
                t("b", "2026-12-12", -402_00, "UPI/DR/2/SOMEONE ELSE/SBIN/x"),
            ],
        );
        assert_eq!(r[0], ("a".to_string(), 60 + 25 + 12));
        assert_eq!(auto_pick(&r), Some("a"));
    }

    #[test]
    fn the_merchant_vetoes_a_lookalike() {
        let b = bill(250_00, "2026-12-01", "Hotel Saravana");
        let cinema = t("c", "2026-12-03", -250_00, "PVR INOX CINEMAS");
        assert_eq!(score(&b, &cinema), 60 + 8 - 15);
        assert_eq!(auto_pick(&rank(&b, &[cinema])), None);
    }

    #[test]
    fn close_rivals_are_not_linked_without_asking() {
        let b = bill(100_00, "2026-12-01", "Tea");
        let r = rank(
            &b,
            &[
                t("a", "2026-12-01", -100_00, "X"),
                t("b", "2026-12-01", -100_00, "Y"),
            ],
        );
        assert_eq!(r.len(), 2);
        assert_eq!(auto_pick(&r), None);
    }

    #[test]
    fn amount_limits_and_direction() {
        let b = bill(1_000_00, "2026-12-01", "");
        assert_eq!(score(&b, &t("a", "2026-12-01", -1_000_50, "")), 55 + 25);
        assert_eq!(score(&b, &t("a", "2026-12-01", -1_009_00, "")), 40 + 25);
        assert_eq!(score(&b, &t("a", "2026-12-01", -1_020_00, "")), 0);
        assert_eq!(score(&b, &t("a", "2026-12-01", 1_000_00, "")), 0);
        assert_eq!(score(&b, &t("a", "2026-12-09", -1_000_00, "")), 0);
    }
}

/// Printed lines that add up the items and are no item themselves. Kept the
/// same as `SUMMARY_LINES` in the reader (readers/src/pwread/fields.py).
const SUMMARY_LINES: &[&str] = &[
    "total",
    "total amount",
    "total amt",
    "total value",
    "total bill",
    "total payable",
    "item total",
    "items total",
    "item total amount",
    "item total amt",
    "sub total",
    "subtotal",
    "sub total amount",
    "subtotal amount",
    "grand total",
    "grand total amount",
    "g total",
    "gross total",
    "gross amount",
    "net total",
    "net amount",
    "net amt",
    "net payable",
    "net amount payable",
    "net value",
    "bill total",
    "bill amount",
    "amount payable",
    "amount due",
    "to pay",
    "taxable value",
    "taxable amount",
    "total qty",
    "total quantity",
    "total items",
    "total savings",
];

/// "Item Total Amount", "Sub-Total: Rs 120.00": a total that a reader took for
/// an item. The whole text must be one of the known wordings, so a product
/// such as "Colgate Total" is never one.
pub fn is_summary_line(description: &str) -> bool {
    let text = description.to_lowercase();
    let mut words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    while words
        .last()
        .is_some_and(|w| matches!(*w, "rs" | "inr" | "₹") || w.chars().all(|c| c.is_ascii_digit()))
    {
        words.pop();
    }
    SUMMARY_LINES.contains(&words.join(" ").as_str())
}

/// One item of a bill, for [`category_order`].
#[derive(Debug, Clone, Default)]
pub struct ItemCategory {
    pub description: String,
    pub amount: f64,
    pub category: String,
    pub subcategory: String,
}

/// The categories a bill offers its payment, best first: the main category
/// with the most money on it, under that its largest subcategory, then the
/// smaller ones, and last the category of the whole bill.
pub fn category_order(
    items: &[ItemCategory],
    whole: Option<(&str, &str)>,
) -> Vec<(String, String)> {
    // (category, money, [(subcategory, money)]), in the order they are printed.
    type Main<'a> = (&'a str, f64, Vec<(&'a str, f64)>);
    let mut mains: Vec<Main> = Vec::new();
    for i in items {
        let (cat, sub, amt) = (i.category.trim(), i.subcategory.trim(), i.amount.abs());
        if cat.is_empty() || is_summary_line(&i.description) {
            continue;
        }
        let at = mains.iter().position(|m| m.0 == cat).unwrap_or_else(|| {
            mains.push((cat, 0.0, Vec::new()));
            mains.len() - 1
        });
        mains[at].1 += amt;
        match mains[at].2.iter_mut().find(|s| s.0 == sub) {
            Some(s) => s.1 += amt,
            None => mains[at].2.push((sub, amt)),
        }
    }
    mains.sort_by(|a, b| b.1.total_cmp(&a.1)); // stable: a tie keeps the printed order
    let mut out: Vec<(String, String)> = Vec::new();
    for (cat, _, mut subs) in mains {
        subs.sort_by(|a, b| b.1.total_cmp(&a.1));
        out.push((cat.into(), subs.first().map_or("", |s| s.0).into()));
    }
    if let Some((cat, sub)) = whole
        && !cat.trim().is_empty()
    {
        out.push((cat.trim().into(), sub.trim().into()));
    }
    out
}

#[cfg(test)]
mod category_tests {
    use super::*;

    #[test]
    fn totals_are_not_items_and_products_are() {
        for t in [
            "Item Total Amount",
            "ITEM TOTAL",
            "Sub-Total: Rs. 120.00",
            "Grand Total",
            "Net Amt",
            "TOTAL QTY 4",
            "Amount payable ₹",
            "total",
        ] {
            assert!(is_summary_line(t), "{t}");
        }
        for t in [
            "Colgate Total 120g",
            "Total Energies engine oil",
            "Net bag",
            "Gross weight rice",
            "",
            "Milk 500",
        ] {
            assert!(!is_summary_line(t), "{t}");
        }
    }

    #[test]
    fn the_most_money_comes_first_and_the_whole_bill_last() {
        let i = |d: &str, a: f64, c: &str, s: &str| ItemCategory {
            description: d.into(),
            amount: a,
            category: c.into(),
            subcategory: s.into(),
        };
        let items = [
            i("Soap", 60.0, "Care", "Bath"),
            i("Rice", 40.0, "Groceries", "Staples"),
            i("Chips", 45.0, "Groceries", "Snacks"),
            i("Item total", 145.0, "Care", "Bath"),
        ];
        let p = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            category_order(&items, Some(("Shopping", ""))),
            [
                p("Groceries", "Snacks"),
                p("Care", "Bath"),
                p("Shopping", "")
            ]
        );
        assert_eq!(
            category_order(&[i("Rice", 40.0, "", "")], Some(("Groceries", "Staples"))),
            [p("Groceries", "Staples")]
        );
        assert!(category_order(&[], None).is_empty());
    }
}
