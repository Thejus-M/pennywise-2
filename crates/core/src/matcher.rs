//! Which bank lines in a read are new, and which the ledger already has.
//!
//! Pure and deterministic: no ids are made here. The store hands in the
//! account's existing bank payments from the first day of the read onwards
//! (never older ones, so a moved date cannot reach outside the read),
//! and the lines of the read; the plan says, for each line, link it to an
//! existing payment, make a new payment, or hold it for the user.
//!
//! The rule (docs/PLAN.md, Phase 2):
//! - Lines group by (day, amount, text key). In a group, the first `min(k, e)`
//!   lines link to the `e` existing payments and the rest are new. So a read
//!   that overlaps the last one adds nothing, and `k` equal lines on one day
//!   are `k` payments, never one.
//! - A line with another text but the same amount and the same running balance
//!   after it, within ±3 days, is the same bank line: a bank words a payment
//!   in one way on its page and in another way in its statement file.
//! - A line with no exact match takes an unclaimed existing payment with the
//!   same amount and text key within ±3 days, when there is exactly one (a
//!   bank that moved a posting date). Two or more candidates: held for review,
//!   never guessed.

use crate::calendar::Date;
use std::collections::BTreeMap;

/// Days a posting date may move between reads.
pub const SLACK_DAYS: i64 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Existing {
    pub id: String,
    pub day: Date,
    pub amount_minor: i64,
    pub text: String,
    /// The running balances the bank showed after it, in any read.
    pub balances: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub day: Date,
    pub amount_minor: i64,
    pub text: String,
    /// The running balance after it, when the bank shows one.
    pub balance: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// The ledger has it: this payment id.
    Link(String),
    /// A payment the ledger does not have yet.
    New,
    /// More than one payment could be this line; the user decides.
    Hold(Vec<String>),
}

/// The narration reduced to what identifies it: upper case, letters and
/// digits only, single spaces. "UPI/DR/123/Shop " and "upi/dr/123/shop" match.
pub fn text_key(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_alphanumeric() {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.extend(c.to_uppercase());
        } else {
            space = true;
        }
    }
    out
}

type Key = (Date, i64, String);

/// One decision per line, in the order of `lines`.
pub fn plan(existing: &[Existing], lines: &[Line]) -> Vec<Decision> {
    // Existing payments by exact key, oldest id first (ids are time-ordered).
    let mut by_key: BTreeMap<Key, Vec<&Existing>> = BTreeMap::new();
    for e in existing {
        by_key
            .entry((e.day, e.amount_minor, text_key(&e.text)))
            .or_default()
            .push(e);
    }
    for v in by_key.values_mut() {
        v.sort_by(|a, b| a.id.cmp(&b.id));
    }
    let mut taken: std::collections::BTreeSet<&str> = Default::default();
    let mut out = vec![Decision::New; lines.len()];
    let mut unmatched = Vec::new();

    // Pass 1: exact groups.
    for (i, l) in lines.iter().enumerate() {
        let key = (l.day, l.amount_minor, text_key(&l.text));
        let free = by_key
            .get(&key)
            .and_then(|v| v.iter().find(|e| !taken.contains(e.id.as_str())));
        match free {
            Some(e) => {
                taken.insert(e.id.as_str());
                out[i] = Decision::Link(e.id.clone());
            }
            None => unmatched.push(i),
        }
    }

    // The running balance: same day first, then a moved date.
    for slack in [0, SLACK_DAYS] {
        unmatched.retain(|&i| {
            let l = &lines[i];
            let same: Vec<&Existing> = existing
                .iter()
                .filter(|e| {
                    !taken.contains(e.id.as_str())
                        && e.amount_minor == l.amount_minor
                        && e.day.days_until(l.day).abs() <= slack
                        && l.balance.is_some_and(|b| e.balances.contains(&b))
                        && !other_ref(&e.text, &l.text)
                })
                .collect();
            let [one] = same.as_slice() else {
                return true;
            };
            taken.insert(one.id.as_str());
            out[i] = Decision::Link(one.id.clone());
            false
        });
    }

    // Pass 2: a moved posting date, only when exactly one payment fits.
    for i in unmatched {
        let l = &lines[i];
        let key = text_key(&l.text);
        let candidates: Vec<&Existing> = existing
            .iter()
            .filter(|e| {
                !taken.contains(e.id.as_str())
                    && e.amount_minor == l.amount_minor
                    && e.day != l.day
                    && e.day.days_until(l.day).abs() <= SLACK_DAYS
                    && text_key(&e.text) == key
            })
            .collect();
        out[i] = match candidates.as_slice() {
            [] => {
                let d = similar_one(existing, &taken, l);
                if let Decision::Link(id) = &d
                    && let Some(e) = existing.iter().find(|e| &e.id == id)
                {
                    taken.insert(e.id.as_str());
                }
                d
            }
            [one] => {
                taken.insert(one.id.as_str());
                Decision::Link(one.id.clone())
            }
            many => {
                let mut ids: Vec<String> = many.iter().map(|e| e.id.clone()).collect();
                ids.sort();
                Decision::Hold(ids)
            }
        };
    }
    out
}

/// Pass 3: the same payment with another text (a full read can word it
/// differently: "FLIPKART INTERNET PVT L -BANGALORE" vs "Flipkart Internet
/// Pvt"). Links only when exactly one unclaimed payment has the same amount,
/// a day within the slack and a similar text; two or more: held.
fn similar_one(
    existing: &[Existing],
    taken: &std::collections::BTreeSet<&str>,
    l: &Line,
) -> Decision {
    let many: Vec<&Existing> = existing
        .iter()
        .filter(|e| {
            !taken.contains(e.id.as_str())
                && e.amount_minor == l.amount_minor
                && e.day.days_until(l.day).abs() <= SLACK_DAYS
                && similar_text(&e.text, &l.text)
        })
        .collect();
    match many.as_slice() {
        [] => Decision::New,
        [one] => Decision::Link(one.id.clone()),
        _ => {
            let mut ids: Vec<String> = many.iter().map(|e| e.id.clone()).collect();
            ids.sort();
            Decision::Hold(ids)
        }
    }
}

/// Both texts carry a 12-digit UPI reference, and not the same one: two
/// payments, whatever else agrees.
pub fn other_ref(a: &str, b: &str) -> bool {
    match (crate::transfer::upi_ref(a), crate::transfer::upi_ref(b)) {
        (Some(x), Some(y)) => x != y,
        _ => false,
    }
}

/// Two narrations name the same shop: the same first word (3+ letters), or
/// at least half of the shorter one's words are in the other.
pub fn similar_text(a: &str, b: &str) -> bool {
    let (ka, kb) = (text_key(a), text_key(b));
    // Payment-channel words name the rail, not the shop: "UPI-Ramesh K" and
    // "UPI-Lunco Ventures" are different payees.
    const CHANNEL: &[&str] = &[
        "UPI", "NEFT", "IMPS", "RTGS", "POS", "ATM", "ECOM", "ACH", "NACH", "BIL", "MMT", "IB",
        "INF", "CMS", "BY", "TO", "FROM", "TRANSFER", "TRF", "DR", "CR", "PAYMENT", "INB", "VPS",
        "VIN",
    ];
    let keep =
        |w: &&str| !w.is_empty() && !CHANNEL.contains(w) && !w.chars().all(|c| c.is_ascii_digit());
    let wa: Vec<&str> = ka.split(' ').filter(keep).collect();
    let wb: Vec<&str> = kb.split(' ').filter(keep).collect();
    if wa.is_empty() || wb.is_empty() {
        return false;
    }
    if wa[0] == wb[0] && wa[0].chars().count() >= 3 {
        return true;
    }
    let (short, long) = if wa.len() <= wb.len() {
        (&wa, &wb)
    } else {
        (&wb, &wa)
    };
    let shared = short.iter().filter(|w| long.contains(w)).count();
    shared * 2 >= short.len() && shared > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_shop_in_other_words_links() {
        let e = |id: &str, t: &str, a: i64| Existing {
            id: id.into(),
            day: d("2026-11-12"),
            amount_minor: a,
            text: t.into(),
            balances: Vec::new(),
        };
        let l = |t: &str, a: i64| Line {
            day: d("2026-11-12"),
            amount_minor: a,
            text: t.into(),
            balance: None,
        };
        let saved = [
            e("a", "Flipkart Internet Pvt Ltd Bangalore", 381600),
            e("b", "LE GRAND MANDI", -324700),
        ];
        let got = plan(
            &saved,
            &[
                l("FLIPKART INTERNET PVT L -BANGALORE", 381600),
                l("LE GRAND MANDI -OLDTOWNXY", -324700),
            ],
        );
        assert_eq!(
            got,
            vec![Decision::Link("a".into()), Decision::Link("b".into())]
        );
        assert!(!similar_text(
            "UPI-Ramesh K",
            "UPI-Lunco Ventures PrivLimited"
        ));
        // Another shop with the same amount stays a new payment.
        let got = plan(
            &[e("s", "SWIGGY BANGALORE", -20000)],
            &[l("ZOMATO GURGAON", -20000)],
        );
        assert_eq!(got, vec![Decision::New]);
        // Two that fit: the user decides.
        let two = [
            e("x", "AMAZON PAY IN GROCERY", -10000),
            e("y", "AMAZON PAY IN UTILITY", -10000),
        ];
        assert_eq!(
            plan(&two, &[l("AMAZON PAY INDIA", -10000)]),
            vec![Decision::Hold(vec!["x".into(), "y".into()])]
        );
    }
    use proptest::prelude::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }
    fn line(day: &str, amt: i64, text: &str) -> Line {
        Line {
            day: d(day),
            amount_minor: amt,
            text: text.into(),
            balance: None,
        }
    }
    /// Apply a plan the way the store does: it hands in the payments from the
    /// read's first day on, and new lines become payments.
    fn apply(existing: &mut Vec<Existing>, lines: &[Line]) -> usize {
        let from = lines.iter().map(|l| l.day).min();
        let window: Vec<Existing> = existing
            .iter()
            .filter(|e| from.is_some_and(|f| e.day >= f))
            .cloned()
            .collect();
        let plan = plan(&window, lines);
        let mut added = 0;
        for (l, p) in lines.iter().zip(plan) {
            if p == Decision::New {
                added += 1;
                existing.push(Existing {
                    id: format!("t{:06}", existing.len()),
                    day: l.day,
                    amount_minor: l.amount_minor,
                    text: l.text.clone(),
                    balances: Vec::new(),
                });
            }
        }
        added
    }

    #[test]
    fn text_key_ignores_case_and_punctuation() {
        assert_eq!(text_key(" upi/DR/123//Shop  "), "UPI DR 123 SHOP");
        assert_eq!(text_key("UPI-DR-123-SHOP"), text_key("upi dr 123 shop"));
    }

    #[test]
    fn overlap_day_adds_nothing_and_new_lines_are_new() {
        let mut have = vec![];
        let first = [
            line("2026-12-09", -100, "tea"),
            line("2026-12-10", -250, "lunch"),
        ];
        assert_eq!(apply(&mut have, &first), 2);
        // The next read starts on the last saved day and has one new line.
        let second = [
            line("2026-12-10", -250, "lunch"),
            line("2026-12-11", -90, "bus"),
        ];
        assert_eq!(apply(&mut have, &second), 1);
        assert_eq!(have.len(), 3);
    }

    #[test]
    fn equal_lines_on_one_day_are_separate_payments() {
        let mut have = vec![];
        let two = [
            line("2026-12-10", -20, "chai"),
            line("2026-12-10", -20, "chai"),
        ];
        assert_eq!(apply(&mut have, &two), 2);
        let three = [two[0].clone(), two[0].clone(), two[0].clone()];
        assert_eq!(apply(&mut have, &three), 1);
        assert_eq!(apply(&mut have, &three), 0);
    }

    #[test]
    fn a_moved_date_links_when_only_one_fits() {
        let mut have = vec![];
        apply(&mut have, &[line("2026-12-10", -500, "card shop")]);
        let p = plan(&have, &[line("2026-12-12", -500, "CARD SHOP")]);
        assert_eq!(p, vec![Decision::Link(have[0].id.clone())]);
    }

    #[test]
    fn two_candidates_are_held_not_guessed() {
        let mut have = vec![];
        apply(
            &mut have,
            &[
                line("2026-12-09", -500, "shop"),
                line("2026-12-11", -500, "shop"),
            ],
        );
        let p = plan(&have, &[line("2026-12-10", -500, "shop")]);
        assert!(matches!(p[0], Decision::Hold(ref ids) if ids.len() == 2));
    }

    fn arb_lines() -> impl Strategy<Value = Vec<Line>> {
        prop::collection::vec(
            (
                0i64..6,
                prop::sample::select(vec![-100i64, -250, 500]),
                0usize..3,
            ),
            0..30,
        )
        .prop_map(|v| {
            v.into_iter()
                .map(|(day, amt, t)| Line {
                    day: d("2026-12-01").add_days(day).unwrap(),
                    amount_minor: amt,
                    text: ["tea", "rent", "salary"][t].into(),
                    balance: None,
                })
                .collect()
        })
    }

    proptest! {
        #[test]
        fn a_second_identical_read_adds_nothing(lines in arb_lines()) {
            let mut have = vec![];
            apply(&mut have, &lines);
            let n = have.len();
            prop_assert_eq!(apply(&mut have, &lines), 0);
            prop_assert_eq!(have.len(), n);
        }

        #[test]
        fn line_order_does_not_change_what_is_new(lines in arb_lines(), seed in any::<u64>()) {
            let mut shuffled = lines.clone();
            // A deterministic shuffle from the seed.
            let mut s = seed;
            for i in (1..shuffled.len()).rev() {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                shuffled.swap(i, (s >> 33) as usize % (i + 1));
            }
            let (mut a, mut b) = (vec![], vec![]);
            prop_assert_eq!(apply(&mut a, &lines), apply(&mut b, &shuffled));
        }

        #[test]
        fn overlapping_reads_give_the_union(lines in arb_lines(), cut in 0usize..30) {
            // Two reads that share a middle part add up to one read of all of it.
            let mut sorted = lines.clone();
            sorted.sort_by_key(|l| l.day);
            let cut = cut.min(sorted.len());
            let day = sorted.get(cut).map(|l| l.day);
            let first: Vec<Line> = sorted[..cut].to_vec();
            // The second read starts on the last day of the first, in full.
            let from = first.last().map(|l| l.day).or(day);
            let second: Vec<Line> = sorted.iter().filter(|l| from.is_none_or(|f| l.day >= f)).cloned().collect();
            let mut have = vec![];
            apply(&mut have, &first);
            apply(&mut have, &second);
            let mut once = vec![];
            apply(&mut once, &sorted);
            prop_assert_eq!(have.len(), once.len());
        }
    }

    #[test]
    fn the_running_balance_tells_one_payment_from_another_text() {
        let e = |id: &str, day: &str, t: &str, b: i64| Existing {
            id: id.into(),
            day: d(day),
            amount_minor: -10_000,
            text: t.into(),
            balances: vec![b],
        };
        let l = |day: &str, t: &str, b: i64| Line {
            day: d(day),
            amount_minor: -10_000,
            text: t.into(),
            balance: Some(b),
        };
        // Paid, paid back and paid again: the balance after both is the same,
        // and only one is saved. The other is new.
        let saved = [e("a", "2026-11-12", "ONLINE BILL", 5_000)];
        let got = plan(
            &saved,
            &[
                l("2026-11-10", "IB BILLPAY 77", 5_000),
                l("2026-11-12", "IB BILLPAY 78", 5_000),
            ],
        );
        assert_eq!(got, vec![Decision::New, Decision::Link("a".into())]);
        // Another balance, or another UPI reference: another payment.
        for line in [
            l("2026-11-12", "IB BILLPAY 78", 4_000),
            l("2026-11-12", "UPI/DR/222222222222/Q", 5_000),
        ] {
            let saved = [e("a", "2026-11-12", "UPI-111111111111-K", 5_000)];
            assert_eq!(plan(&saved, &[line]), vec![Decision::New]);
        }
    }

    #[test]
    fn an_old_copy_and_a_later_read_link_in_both_orders() {
        let day = d("2026-12-19");
        let saved = |t: &str| {
            [Existing {
                id: "a".into(),
                day,
                amount_minor: -67700,
                text: t.into(),
                balances: Vec::new(),
            }]
        };
        let line = |t: &str| Line {
            day,
            amount_minor: -67700,
            text: t.into(),
            balance: None,
        };
        assert_eq!(
            plan(&saved("KHYMA"), &[line("KHYMA -THIRUVANANTHA")]),
            vec![Decision::Link("a".into())]
        );
        assert_eq!(
            plan(&saved("KHYMA -THIRUVANANTHA"), &[line("KHYMA")]),
            vec![Decision::Link("a".into())]
        );
        // Another same-amount payment of a similar shop: held, never guessed.
        let two = [
            Existing {
                id: "a".into(),
                day,
                amount_minor: -67700,
                text: "KHYMA".into(),
                balances: Vec::new(),
            },
            Existing {
                id: "b".into(),
                day,
                amount_minor: -67700,
                text: "KHYMA FOODS".into(),
                balances: Vec::new(),
            },
        ];
        assert!(matches!(
            plan(&two, &[line("KHYMA -THIRUVANANTHA")])[0],
            Decision::Hold(_)
        ));
    }
}
