//! Petrol paid by card. The pump's bank adds 1% (some add tax on it: 1.18%),
//! and the card gives the 1% back days or weeks later as a line of its own.
//! [`returns`] finds the payment each of those lines belongs to.

use crate::calendar::Date;

/// The most days from the petrol payment to its return.
pub const RETURN_DAYS: i64 = 40;
/// Paise that rounding can move.
const NEAR: i64 = 2;
/// What the card took for each 100.00 of petrol, in paise.
const RATES: [i64; 2] = [10_100, 10_118];

fn has(words: &str, any: &[&str]) -> bool {
    words
        .to_uppercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| any.contains(&w))
}

/// "PETRO SURCHARGE WAIVER", "FUEL SURCHARGES", "Fuel Cashback Rebates".
pub fn says_return(text: &str) -> bool {
    has(text, &["PETRO", "PETROL", "FUEL"])
        && has(
            text,
            &[
                "SURCHARGE",
                "SURCHARGES",
                "SURCHRG",
                "WAIVER",
                "CASHBACK",
                "REBATE",
                "REBATES",
            ],
        )
}

/// A line for the surcharge itself, not for petrol.
pub fn says_surcharge(text: &str) -> bool {
    has(text, &["SURCHARGE", "SURCHARGES", "SURCHRG"])
}

/// The words of a pump or of an oil company.
pub fn sells(text: &str) -> bool {
    has(
        text,
        &[
            "PETROL",
            "PETROLEUM",
            "PETROLEUMS",
            "FUEL",
            "FUELS",
            "HPCL",
            "BPCL",
            "IOCL",
            "FILLING",
        ],
    ) && !says_surcharge(text)
}

/// `paid` is this pump bill with the card's surcharge on it.
pub fn with_surcharge(paid: i64, bill: i64) -> bool {
    bill > 0
        && RATES
            .iter()
            .any(|r| (paid - div(bill * r, 10_000)).abs() <= NEAR)
}

fn div(a: i64, b: i64) -> i64 {
    (a + b / 2) / b
}

/// `back` is the 1% of this payment (`bill` = the pump's own total, if known).
pub fn is_part(back: i64, paid: i64, bill: Option<i64>) -> bool {
    match bill.filter(|b| with_surcharge(paid, *b)) {
        Some(b) => (back - div(b, 100)).abs() <= NEAR,
        None => RATES
            .iter()
            .any(|r| (back - div(paid * 100, *r)).abs() <= NEAR),
    }
}

/// A petrol payment with no return yet.
#[derive(Debug, Clone)]
pub struct Paid {
    pub id: String,
    pub account: String,
    pub day: Date,
    /// Positive.
    pub paid_minor: i64,
    pub bill_minor: Option<i64>,
    /// Its category, its shop or its bill says that it is petrol.
    pub fuel: bool,
    pub vehicle: Option<String>,
    /// The user is asked about a return for it already.
    pub asked: bool,
}

/// Money in whose text [`says_return`].
#[derive(Debug, Clone)]
pub struct Back {
    pub id: String,
    pub account: String,
    pub day: Date,
    pub amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub back_id: String,
    pub paid_id: String,
    /// Else the user is asked.
    pub sure: bool,
}

/// For each return, its payment. Payments that are alike (same amount, same
/// vehicle) are used up oldest first. Where different payments fit, or nothing
/// says that the payment is petrol, the answer is only a question. A question
/// uses nothing up: it never makes the next answer sure.
pub fn returns(backs: &[Back], paid: &[Paid]) -> Vec<Found> {
    let mut backs: Vec<&Back> = backs.iter().collect();
    backs.sort_by(|a, b| (a.day, &a.id).cmp(&(b.day, &b.id)));
    let mut free: Vec<&Paid> = paid.iter().collect();
    free.sort_by(|a, b| (a.day, &a.id).cmp(&(b.day, &b.id)));
    let mut asked: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for b in backs {
        let fits = |fuel: bool| -> Vec<usize> {
            (0..free.len())
                .filter(|i| {
                    let p = free[*i];
                    p.fuel == fuel
                        && p.account == b.account
                        && (0..=RETURN_DAYS).contains(&p.day.days_until(b.day))
                        && is_part(b.amount_minor, p.paid_minor, p.bill_minor)
                })
                .collect()
        };
        let (hits, fuel) = match fits(true) {
            v if v.is_empty() => (fits(false), false),
            v => (v, true),
        };
        let open = |i: &&usize| !free[**i].asked && !asked.contains(&free[**i].id);
        let Some(first) = hits.iter().find(open).copied() else {
            continue;
        };
        let alike = hits.iter().all(|i| {
            free[*i].paid_minor == free[first].paid_minor && free[*i].vehicle == free[first].vehicle
        });
        out.push(Found {
            back_id: b.id.clone(),
            paid_id: free[first].id.clone(),
            sure: fuel && alike,
        });
        if fuel && alike {
            free.remove(first);
        } else {
            asked.push(free[first].id.clone());
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::inconsistent_digit_grouping)] // amounts are written as rupees_paise
mod tests {
    use super::*;

    fn paid(id: &str, day: &str, amount: i64) -> Paid {
        Paid {
            id: id.into(),
            account: "card".into(),
            day: Date::parse(day).unwrap(),
            paid_minor: amount,
            bill_minor: None,
            fuel: true,
            vehicle: None,
            asked: false,
        }
    }
    fn back(id: &str, day: &str, amount: i64) -> Back {
        Back {
            id: id.into(),
            account: "card".into(),
            day: Date::parse(day).unwrap(),
            amount_minor: amount,
        }
    }
    fn one(b: &Back, p: &Paid) -> Option<bool> {
        returns(std::slice::from_ref(b), std::slice::from_ref(p))
            .first()
            .map(|f| f.sure)
    }

    #[test]
    fn words_of_a_return() {
        for t in [
            "PETRO SURCHARGE WAIVER",
            "FUEL SURCHARGES",
            "Fuel Cashback Rebates",
        ] {
            assert!(says_return(t), "{t}");
        }
        for t in ["CASHBACK CREDIT", "FUEL CITY PUMP", "INTEREST PAID"] {
            assert!(!says_return(t), "{t}");
        }
        assert!(sells("HP PETROL PUMP") && !sells("Fuel Surcharge for trxn dated 01-JAN-2026"));
    }

    #[test]
    fn both_rates_within_two_paise() {
        // 500.00 of petrol: 505.00 paid, or 505.90 with tax; 5.00 comes back.
        // Which rate it was is not known, so each amount fits a little wider on one side.
        for (p, least, most) in [(505_00, 4_97, 5_02), (505_90, 4_98, 5_03)] {
            let p = paid("p", "2026-01-01", p);
            for (amount, ok) in [
                (least - 1, false),
                (least, true),
                (5_00, true),
                (most, true),
                (most + 1, false),
            ] {
                assert_eq!(
                    one(&back("b", "2026-01-09", amount), &p).is_some(),
                    ok,
                    "{amount}"
                );
            }
        }
        assert!(with_surcharge(505_00, 500_00) && with_surcharge(505_92, 500_00));
        assert!(!with_surcharge(500_00, 500_00) && !with_surcharge(505_93, 500_00));
    }

    #[test]
    fn forty_days_and_the_same_card() {
        let p = paid("p", "2026-01-01", 505_00);
        assert_eq!(one(&back("b", "2026-02-10", 5_00), &p), Some(true));
        assert_eq!(one(&back("b", "2026-02-11", 5_00), &p), None);
        assert_eq!(one(&back("b", "2025-12-31", 5_00), &p), None);
        let mut b = back("b", "2026-01-02", 5_00);
        b.account = "other".into();
        assert_eq!(one(&b, &p), None);
    }

    #[test]
    fn alike_payments_go_oldest_first_and_unlike_ones_ask() {
        let two = [
            paid("late", "2026-01-05", 505_00),
            paid("early", "2026-01-01", 505_00),
        ];
        let b = [
            back("b1", "2026-01-10", 5_00),
            back("b2", "2026-01-11", 5_00),
            back("b3", "2026-01-12", 5_00),
        ];
        let f = returns(&b, &two);
        let got: Vec<_> = f
            .iter()
            .map(|f| (&*f.back_id, &*f.paid_id, f.sure))
            .collect();
        assert_eq!(got, [("b1", "early", true), ("b2", "late", true)]);
        // 506.00 fits the same return too: which one it was is not sure.
        let unlike = [
            paid("a", "2026-01-01", 505_00),
            paid("b", "2026-01-02", 506_00),
        ];
        assert!(!returns(&b[..1], &unlike)[0].sure);
        // Two returns for two unlike payments: both are questions, each about another payment.
        let f = returns(&b[..2], &unlike);
        assert_eq!(
            f.iter().map(|f| (&*f.paid_id, f.sure)).collect::<Vec<_>>(),
            [("a", false), ("b", false)]
        );
        // The car or the scooter: not sure.
        let mut cars = two.clone();
        cars[0].vehicle = Some("car".into());
        assert!(!returns(&b[..1], &cars)[0].sure);
    }

    #[test]
    fn a_payment_that_nothing_calls_petrol_is_only_a_question() {
        let mut p = paid("p", "2026-01-01", 505_00);
        p.fuel = false;
        assert_eq!(one(&back("b", "2026-01-03", 5_00), &p), Some(false));
        // A payment known as petrol goes first.
        let f = returns(
            &[back("b", "2026-01-03", 5_00)],
            &[p, paid("q", "2026-01-02", 505_00)],
        );
        assert_eq!((&*f[0].paid_id, f[0].sure), ("q", true));
    }
}
