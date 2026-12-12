//! Refunds (build step 6, `docs/FEATURES.md`): money back for a purchase is
//! not income; the purchase counts only what was not refunded.
//!
//! [`detect`] suggests which purchase a refund belongs to. Without payee keys
//! (build step 8) a shared word in the narration is the only link, so every
//! finding is a suggestion for the user; none is linked by itself.

use crate::calendar::Date;
use crate::matcher::text_key;

/// The most days between a purchase and its refund.
pub const WINDOW_DAYS: i64 = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tx {
    pub id: String,
    pub day: Date,
    pub amount_minor: i64,
    pub text: String,
    /// For a purchase: what earlier refunds already gave back (positive).
    pub refunded_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub refund_id: String,
    pub purchase_id: String,
    pub certainty: u8,
}

/// Words that say nothing about the merchant.
const NOISE: &[&str] = &[
    "UPI",
    "NEFT",
    "IMPS",
    "RTGS",
    "REFUND",
    "RFND",
    "REV",
    "REVERSAL",
    "REVERSED",
    "RETURN",
    "CREDIT",
    "DEBIT",
    "PAYMENT",
    "TRANSFER",
    "BANK",
    "INDIA",
    "LIMITED",
    "LTD",
    "PVT",
    "PRIVATE",
    "ONLINE",
    "PAYTM",
    "RAZORPAY",
    "PAYU",
    "BILLDESK",
    "CASHFREE",
    "OKAXIS",
    "OKSBI",
    "OKHDFCBANK",
    "OKICICI",
    "YBL",
    "IBL",
    "AXL",
    "FROM",
    "WITH",
    "THROUGH",
    "INB",
    "POS",
    "ECOM",
    "SBIN",
    "HDFC",
    "ICIC",
    "UTIB",
];

/// Words that say money came back.
fn says_refund(key: &str) -> bool {
    key.split(' ').any(|w| {
        matches!(
            w,
            "REFUND" | "RFND" | "REV" | "REVERSAL" | "REVERSED" | "RETURN" | "CHARGEBACK"
        )
    })
}

/// The merchant words of a narration: letters only, four or more, not noise.
fn words(key: &str) -> Vec<&str> {
    key.split(' ')
        .filter(|w| {
            w.len() >= 4 && w.chars().all(|c| c.is_ascii_alphabetic()) && !NOISE.contains(w)
        })
        .collect()
}

/// For each money-in line, the purchase it most likely refunds.
/// `refunds` are money in (positive), `purchases` money out (negative).
pub fn detect(refunds: &[Tx], purchases: &[Tx]) -> Vec<Found> {
    let mut left: Vec<i64> = purchases
        .iter()
        .map(|p| -p.amount_minor - p.refunded_minor)
        .collect();
    let mut out = Vec::new();
    for r in refunds.iter().filter(|r| r.amount_minor > 0) {
        let rk = text_key(&r.text);
        let rw = words(&rk);
        if rw.is_empty() {
            continue;
        }
        let refund_word = says_refund(&rk);
        let best = purchases
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                p.amount_minor < 0
                    && left[*i] >= r.amount_minor
                    && (0..=WINDOW_DAYS).contains(&p.day.days_until(r.day))
            })
            .filter_map(|(i, p)| {
                let pk = text_key(&p.text);
                let shared = words(&pk).iter().any(|w| rw.contains(w));
                let exact = -p.amount_minor == r.amount_minor;
                // A shared merchant word, plus a refund word or the exact amount.
                if !shared || !(refund_word || exact) {
                    return None;
                }
                let certainty = 1 + u8::from(refund_word) + u8::from(exact);
                Some((i, certainty, r.day.days_until(p.day).abs()))
            })
            // Surest first, then the nearest purchase.
            .min_by_key(|(_, c, d)| (std::cmp::Reverse(*c), *d));
        if let Some((i, certainty, _)) = best {
            left[i] -= r.amount_minor;
            out.push(Found {
                refund_id: r.id.clone(),
                purchase_id: purchases[i].id.clone(),
                certainty,
            });
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::inconsistent_digit_grouping)] // amounts are written as rupees_paise
mod tests {
    use super::*;

    fn t(id: &str, day: &str, amt: i64, text: &str) -> Tx {
        Tx {
            id: id.into(),
            day: Date::parse(day).unwrap(),
            amount_minor: amt,
            text: text.into(),
            refunded_minor: 0,
        }
    }

    #[test]
    fn full_refund_is_surest() {
        let f = detect(
            &[t("r", "2026-12-05", 1_899_00, "UPI REFUND AMAZON PAY")],
            &[
                t("p", "2026-12-01", -1_899_00, "UPI/AMAZON PAY/x"),
                t("q", "2026-12-02", -500_00, "UPI/SWIGGY"),
            ],
        );
        assert_eq!(
            f,
            vec![Found {
                refund_id: "r".into(),
                purchase_id: "p".into(),
                certainty: 3
            }]
        );
    }

    #[test]
    fn partial_refunds_never_exceed_the_purchase() {
        let p = [t("p", "2026-12-01", -1_000_00, "MYNTRA ORDER")];
        let f = detect(
            &[
                t("r1", "2026-12-03", 600_00, "MYNTRA REFUND"),
                t("r2", "2026-12-04", 600_00, "MYNTRA REFUND"),
            ],
            &p,
        );
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].refund_id.as_str(), f[0].certainty), ("r1", 2));
    }

    #[test]
    fn no_shared_word_or_refund_before_purchase_is_nothing() {
        assert!(
            detect(
                &[t("r", "2026-12-05", 500_00, "SALARY ACME")],
                &[t("p", "2026-12-01", -500_00, "ZOMATO")]
            )
            .is_empty()
        );
        assert!(
            detect(
                &[t("r", "2026-12-01", 500_00, "ZOMATO REFUND")],
                &[t("p", "2026-12-05", -500_00, "ZOMATO")]
            )
            .is_empty()
        );
        // Shared word alone, other amount, no refund word: a new order, not a refund.
        assert!(
            detect(
                &[t("r", "2026-12-05", 200_00, "ZOMATO")],
                &[t("p", "2026-12-01", -500_00, "ZOMATO")]
            )
            .is_empty()
        );
    }
}
