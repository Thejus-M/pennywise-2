//! Transfers: money that only moves, so it is never income or spending
//! (build step 5, `docs/FEATURES.md`).
//!
//! [`detect`] looks at payments that have no transfer decision yet and finds:
//!
//! - **own**: money out of one of the user's accounts and the same amount into
//!   another, within [`WINDOW_DAYS`];
//! - **fee_only**: the same, but the money in is a little less (a bank fee);
//!   only the fee is spending;
//! - **upi_lite**: a top-up of the UPI Lite wallet;
//! - **card_bill**: a credit card bill paid from a bank account.
//!
//! Each finding has a certainty from 1 to 3. The store links 3 at once and
//! shows 1 and 2 to the user as suggestions.

use crate::calendar::Date;
use crate::matcher::text_key;
use std::collections::HashSet;

/// The most days between the money out and the money in of one transfer.
pub const WINDOW_DAYS: i64 = 3;

str_enum! {
    pub enum Kind {
        Own = "own",
        FeeOnly = "fee_only",
        UpiLite = "upi_lite",
        CardBill = "card_bill",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tx {
    pub id: String,
    pub account_id: String,
    /// The last four digits of the account, when known.
    pub last4: Option<String>,
    pub day: Date,
    pub amount_minor: i64,
    pub text: String,
    /// The account's bank in lower case (`sbi`, `hdfc`, ...), when known.
    pub bank: Option<String>,
    /// The account is a credit card.
    pub credit: bool,
    /// Known to be a move already, with the other side still missing: the user
    /// put it in "Between my accounts" or "Credit card bill", or an earlier scan
    /// read the user's own name on it.
    pub marked: Option<Kind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub out_id: String,
    pub in_id: Option<String>,
    pub kind: Kind,
    /// For `fee_only`: what the bank kept (positive).
    pub fee_minor: Option<i64>,
    pub certainty: u8,
}

/// The largest fee that still reads as a transfer: 1 % of the amount, at most ₹50.
fn max_fee(amount: i64) -> i64 {
    (amount / 100).min(50_00)
}

/// The narration says the money goes to or comes from the user's own
/// account, or names the other account's last four digits.
fn says_own(key: &str, other_last4: Option<&str>) -> bool {
    key.split(' ').any(|w| w == "SELF")
        || key.contains("OWN AC")
        || key.contains("OWN A C")
        || key.contains("OWN ACCOUNT")
        || other_last4.is_some_and(|l| key.contains(l))
}

/// Narrations that name a UPI Lite top-up.
fn is_upi_lite(key: &str) -> bool {
    key.contains("UPI LITE")
        || key.contains("UPILITE")
        || key.contains("LITE TOPUP")
        || key.contains("LITE TOP UP")
}

/// A card bill payment, with how sure the narration makes it.
fn card_bill(key: &str) -> Option<u8> {
    // Only narrations that say "card payment" are sure: a card name alone can be
    // a debit card or a shop paid by card.
    const SURE: &[&str] = &[
        "CREDIT CARD PAYMENT",
        "CC PAYMENT",
        "CCPAYMENT",
        "CARD BILL PAYMENT",
        "SBI CARD PAYMENT",
        "SBICARD PAYMENT",
        "CARDS PAYMENT",
    ];
    const LIKELY: &[&str] = &[
        "CRED CLUB",
        "CREDCLUB",
        "CRED ",
        "CREDIT CARD",
        "BILLDESK CARD",
        "CARD BILL",
        "SBI CARD",
        "SBICARD",
        "HDFC CARD",
        "ICICI CARD",
        "AXIS CARD",
        "AMEX",
    ];
    if SURE.iter().any(|s| key.contains(s)) {
        Some(3)
    } else if LIKELY.iter().any(|s| key.contains(s)) || key.ends_with(" CRED") {
        Some(2)
    } else {
        None
    }
}

// ------------------------------------------------- sure rules (the widget's)
//
// Ported from the Omarchy widget's txdb/transfers.py, read off real
// statements. An amount and a date alone are never enough: a ₹1,000 SIP debit
// and an unrelated ₹1,000 credit the same day are not a transfer. These rules
// need something more, and every one is sure (certainty 3):
//
// 1. "ref": two rows in two accounts that share the 12-digit UPI reference
//    (RRN), equal and opposite (or a small bank fee on ₹1,000 or more).
// 2. "card": a debit on a bank account and the same amount into a credit card
//    within CARD_WINDOW_DAYS, with payment wording on either, unambiguous both
//    ways (or the same bill paid n times and n credits that could each be any).
// 3. "self": the names the user appears under are learned from the "ref"
//    pairs; two rows with that name in two accounts, equal and opposite, within
//    a day, each naming (if at all) the other's bank, unambiguous both ways.
// 4. "self" one-sided: a bank row with the user's own name whose other side
//    is not fetched (yet) is still a transfer.

const CARD_WINDOW_DAYS: i64 = 3;
const CARD_WORDS: &[&str] = &[
    "CC PAYMENT",
    "CC PYMT",
    "CC BILL",
    "CREDIT CARD",
    "BPPY",
    "BBPS",
    "CARD PAYMENT",
    "PAYMENT RECEIVED",
    "BILLPAY",
    "BILL PAY",
    "PYMT",
];
const BANK_WORDS: &[(&str, &str)] = &[
    ("HDFC", "hdfc"),
    ("SBIN", "sbi"),
    ("STATE BANK", "sbi"),
    ("UTIB", "axis"),
    ("AXIS", "axis"),
    ("ICIC", "icici"),
];

/// The 12-digit UPI reference in a narration (a run of exactly 12 digits).
pub fn upi_ref(text: &str) -> Option<&str> {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i - start == 12 {
                return Some(&text[start..i]);
            }
        } else {
            i += 1;
        }
    }
    None
}

/// A bank charge on a transfer: ₹25 or 1 % (whichever is more, at most
/// ₹100), only on ₹1,000 or more, and only with a shared reference.
fn ref_fee_ok(out_minor: i64, in_minor: i64) -> bool {
    let fee = -out_minor - in_minor;
    in_minor >= 100_000 && fee > 0 && fee <= (in_minor / 100).clamp(2_500, 10_000)
}

fn has_card_words(text: &str) -> bool {
    let k = text_key(text);
    let padded = format!(" {k} ");
    CARD_WORDS
        .iter()
        .any(|w| padded.contains(&format!(" {w} ")))
}

/// Letters only, so "ARJUN M" and "ARJUNM" are one name.
fn norm_name(text: &str) -> Option<String> {
    let p = crate::payee::parse(text)?;
    let n: String = p.key.chars().filter(char::is_ascii_alphabetic).collect();
    (!n.is_empty()).then_some(n)
}

/// Equal, or one a bank's cut of the other (a prefix of 7 letters or more).
fn same_person(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    short.len() >= 7 && long.starts_with(short)
}

/// The bank on the other side, read off the narration.
fn other_bank_hint(own: Option<&str>, text: &str) -> Option<&'static str> {
    let up = text.to_uppercase();
    BANK_WORDS
        .iter()
        .find(|(w, b)| up.contains(w) && Some(*b) != own)
        .map(|(_, b)| *b)
}

fn sure(out: &mut Vec<Found>, used: &mut HashSet<String>, o: &Tx, i: Option<&Tx>, kind: Kind) {
    used.insert(o.id.clone());
    let fee = i
        .map(|i| -o.amount_minor - i.amount_minor)
        .filter(|f| *f > 0);
    if let Some(i) = i {
        used.insert(i.id.clone());
    }
    out.push(Found {
        out_id: o.id.clone(),
        in_id: i.map(|i| i.id.clone()),
        kind: if fee.is_some() { Kind::FeeOnly } else { kind },
        fee_minor: fee,
        certainty: 3,
    });
}

fn detect_sure(txns: &[Tx], out: &mut Vec<Found>, used: &mut HashSet<String>) {
    // 1. A shared UPI reference.
    let mut by_ref: std::collections::BTreeMap<&str, Vec<&Tx>> = Default::default();
    for t in txns {
        if let Some(r) = upi_ref(&t.text) {
            by_ref.entry(r).or_default().push(t);
        }
    }
    let mut ref_pairs: Vec<(&Tx, &Tx)> = Vec::new();
    for group in by_ref.values() {
        let outs: Vec<_> = group.iter().filter(|t| t.amount_minor < 0).collect();
        let ins: Vec<_> = group.iter().filter(|t| t.amount_minor > 0).collect();
        let ([o], [i]) = (outs.as_slice(), ins.as_slice()) else {
            continue;
        };
        if o.account_id == i.account_id
            || (i.amount_minor != -o.amount_minor && !ref_fee_ok(o.amount_minor, i.amount_minor))
        {
            continue;
        }
        sure(
            out,
            used,
            o,
            Some(i),
            if i.credit { Kind::CardBill } else { Kind::Own },
        );
        ref_pairs.push((o, i));
    }

    // 2. A card bill: bank debit and card credit.
    let debits: Vec<&Tx> = txns
        .iter()
        .filter(|t| !used.contains(&t.id) && t.amount_minor < 0 && !t.credit)
        .collect();
    let credits: Vec<&Tx> = txns
        .iter()
        .filter(|t| !used.contains(&t.id) && t.amount_minor > 0 && t.credit)
        .collect();
    let wanted: Vec<Vec<&Tx>> = debits
        .iter()
        .map(|d| {
            credits
                .iter()
                .filter(|c| {
                    c.amount_minor == -d.amount_minor
                        && d.day.days_until(c.day).abs() <= CARD_WINDOW_DAYS
                        && (has_card_words(&c.text) || has_card_words(&d.text))
                })
                .copied()
                .collect()
        })
        .collect();
    let taken = |c: &Tx| {
        wanted
            .iter()
            .filter(|cs| cs.iter().any(|x| x.id == c.id))
            .count()
    };
    for (d, cs) in debits.iter().zip(&wanted) {
        if let [c] = cs.as_slice()
            && taken(c) == 1
        {
            sure(out, used, d, Some(c), Kind::CardBill);
        }
    }
    // The same bill paid n times, and n credits that could each be any of them:
    // pair in date order.
    let mut groups: std::collections::BTreeMap<i64, (Vec<&Tx>, Vec<&Tx>)> = Default::default();
    for (d, cs) in debits.iter().zip(&wanted) {
        let cs: Vec<&Tx> = cs
            .iter()
            .filter(|c| !used.contains(&c.id))
            .copied()
            .collect();
        if used.contains(&d.id) || cs.is_empty() {
            continue;
        }
        let g = groups.entry(-d.amount_minor).or_default();
        g.0.push(d);
        for c in cs {
            if !g.1.iter().any(|x| x.id == c.id) {
                g.1.push(c);
            }
        }
    }
    for (mut ds, mut cs) in groups.into_values() {
        if ds.len() < 2 || ds.len() != cs.len() {
            continue;
        }
        let all = ds.iter().all(|d| {
            let i = debits
                .iter()
                .position(|x| x.id == d.id)
                .unwrap_or(usize::MAX);
            cs.iter().all(|c| {
                wanted
                    .get(i)
                    .is_some_and(|w| w.iter().any(|x| x.id == c.id))
            })
        });
        if !all {
            continue;
        }
        ds.sort_by(|a, b| (a.day, &a.id).cmp(&(b.day, &b.id)));
        cs.sort_by(|a, b| (a.day, &a.id).cmp(&(b.day, &b.id)));
        for (d, c) in ds.into_iter().zip(cs) {
            sure(out, used, d, Some(c), Kind::CardBill);
        }
    }

    // 3 and 4. The user's own name.
    let mut names: Vec<String> = Vec::new();
    for (o, i) in &ref_pairs {
        for t in [o, i] {
            if let Some(n) = norm_name(&t.text)
                && !names.contains(&n)
            {
                names.push(n);
            }
        }
    }
    if names.is_empty() {
        return;
    }
    let hits: Vec<(&Tx, Option<&'static str>)> = txns
        .iter()
        .filter(|t| !used.contains(&t.id) && !t.credit && t.bank.is_some())
        .filter(|t| norm_name(&t.text).is_some_and(|n| names.iter().any(|m| same_person(&n, m))))
        .map(|t| (t, other_bank_hint(t.bank.as_deref(), &t.text)))
        .collect();
    let fits = |(o, oh): &(&Tx, Option<&str>), (i, ih): &(&Tx, Option<&str>)| {
        o.account_id != i.account_id
            && i.amount_minor == -o.amount_minor
            && o.day.days_until(i.day).abs() <= 1
            && oh.is_none_or(|h| i.bank.as_deref() == Some(h))
            && ih.is_none_or(|h| o.bank.as_deref() == Some(h))
    };
    let outs: Vec<_> = hits.iter().filter(|(t, _)| t.amount_minor < 0).collect();
    let ins: Vec<_> = hits.iter().filter(|(t, _)| t.amount_minor > 0).collect();
    for o in &outs {
        let cs: Vec<_> = ins.iter().filter(|i| fits(o, i)).collect();
        if let [i] = cs.as_slice()
            && outs.iter().filter(|o2| fits(o2, i)).count() == 1
        {
            sure(out, used, o.0, Some(i.0), Kind::Own);
        }
    }
    // One-sided: the other bank is not in the data (yet). Stored with the
    // money-out side first, as the store expects; money in alone is kept as the
    // "out" id with no partner.
    for (t, _) in &hits {
        if !used.contains(&t.id) {
            sure(out, used, t, None, Kind::Own);
        }
    }
}

/// Every transfer the payments show. A payment is in at most one finding.
pub fn detect(txns: &[Tx]) -> Vec<Found> {
    let mut out = Vec::new();
    let mut used = HashSet::new();
    detect_sure(txns, &mut out, &mut used);

    // Pairs between two of the user's own accounts. A pair is sure when it is the
    // only money in that fits that money out, and the only money out that fits it.
    let outs: Vec<&Tx> = txns.iter().filter(|t| t.amount_minor < 0).collect();
    let ins: Vec<&Tx> = txns.iter().filter(|t| t.amount_minor > 0).collect();
    let fits = |o: &Tx, i: &Tx, exact: bool| {
        o.account_id != i.account_id
            && o.day.days_until(i.day).abs() <= WINDOW_DAYS
            && if exact {
                i.amount_minor == -o.amount_minor
            } else {
                let fee = -o.amount_minor - i.amount_minor;
                fee > 0 && fee <= max_fee(-o.amount_minor)
            }
    };
    for exact in [true, false] {
        for o in &outs {
            if used.contains(&o.id) {
                continue;
            }
            let cands: Vec<&&Tx> = ins
                .iter()
                .filter(|i| !used.contains(&i.id) && fits(o, i, exact))
                .collect();
            let [i] = cands.as_slice() else {
                if exact && cands.len() > 1 {
                    // More than one could be it: the closest day, as a suggestion.
                    if let Some(i) = cands.iter().min_by_key(|i| o.day.days_until(i.day).abs()) {
                        used.insert(o.id.clone());
                        used.insert(i.id.clone());
                        out.push(Found {
                            out_id: o.id.clone(),
                            in_id: Some(i.id.clone()),
                            kind: Kind::Own,
                            fee_minor: None,
                            certainty: 1,
                        });
                    }
                }
                continue;
            };
            let rivals = outs
                .iter()
                .filter(|o2| o2.id != o.id && !used.contains(&o2.id) && fits(o2, i, exact))
                .count();
            // An amount alone is never sure: a payment to a friend and an
            // unrelated credit can match. The narration must say so.
            let own = says_own(&text_key(&o.text), i.last4.as_deref())
                || says_own(&text_key(&i.text), o.last4.as_deref())
                || o.marked.is_some()
                || i.marked.is_some();
            used.insert(o.id.clone());
            used.insert(i.id.clone());
            out.push(Found {
                out_id: o.id.clone(),
                in_id: Some(i.id.clone()),
                kind: if exact { Kind::Own } else { Kind::FeeOnly },
                fee_minor: (!exact).then(|| -o.amount_minor - i.amount_minor),
                certainty: match (exact, rivals, own) {
                    (true, 0, true) => 3,
                    (true, 0, false) | (true, _, true) | (false, _, true) => 2,
                    _ => 1,
                },
            });
        }
    }

    // One-sided on the user's word: the other account is not in the data (yet).
    for t in txns {
        if let Some(kind) = t.marked
            && !used.contains(&t.id)
        {
            sure(&mut out, &mut used, t, None, kind);
        }
    }

    // One-sided: UPI Lite top-ups and card bills paid from a bank account.
    for o in outs {
        if used.contains(&o.id) {
            continue;
        }
        let key = text_key(&o.text);
        let found = if is_upi_lite(&key) {
            Some((Kind::UpiLite, 3))
        } else {
            card_bill(&key).map(|c| (Kind::CardBill, c))
        };
        if let Some((kind, certainty)) = found {
            used.insert(o.id.clone());
            out.push(Found {
                out_id: o.id.clone(),
                in_id: None,
                kind,
                fee_minor: None,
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

    fn t(id: &str, acc: &str, day: &str, amt: i64, text: &str) -> Tx {
        Tx {
            id: id.into(),
            account_id: acc.into(),
            last4: None,
            day: Date::parse(day).unwrap(),
            amount_minor: amt,
            text: text.into(),
            bank: None,
            credit: false,
            marked: None,
        }
    }

    #[test]
    fn a_payment_the_user_marked_finds_its_other_side() {
        let own = |mut x: Tx| {
            x.marked = Some(Kind::Own);
            x
        };
        let o = t("o", "axis", "2026-11-30", -5_000_00, "IMPS P2A 88");
        let i = own(t("i", "sbi", "2026-11-30", 5_000_00, "DEP TFR"));
        let f = detect(&[o.clone(), i.clone()]);
        assert_eq!(
            (f.len(), f[0].certainty, f[0].in_id.as_deref()),
            (1, 3, Some("i"))
        );
        // Two that could be it: only a suggestion.
        let o2 = t("o2", "hdfc", "2026-11-29", -5_000_00, "IMPS P2A 99");
        let f = detect(&[o, o2, i.clone()]);
        assert!(f.len() == 1 && f[0].certainty < 3, "{f:?}");
        // No other side: a transfer with one side.
        let f = detect(&[i]);
        assert_eq!(
            (f[0].out_id.as_str(), f[0].in_id.as_deref(), f[0].certainty),
            ("i", None, 3)
        );
    }

    #[test]
    fn own_pair_is_sure() {
        let f = detect(&[
            t("o", "sbi", "2026-12-01", -5_000_00, "IMPS TO SELF"),
            t("i", "hdfc", "2026-12-02", 5_000_00, "IMPS FROM SELF"),
        ]);
        assert_eq!(f.len(), 1);
        assert_eq!(
            (f[0].kind, f[0].certainty, f[0].in_id.as_deref()),
            (Kind::Own, 3, Some("i"))
        );
    }

    #[test]
    fn amount_alone_is_only_a_suggestion() {
        let f = detect(&[
            t("o", "sbi", "2026-12-01", -5_000_00, "UPI/RAVI/OKAXIS"),
            t("i", "hdfc", "2026-12-01", 5_000_00, "NEFT ACME"),
        ]);
        assert_eq!((f[0].kind, f[0].certainty), (Kind::Own, 2));
        // The other account's last four digits make it sure.
        let mut i = t("i", "hdfc", "2026-12-01", 5_000_00, "NEFT ACME");
        i.last4 = Some("5678".into());
        let f = detect(&[t("o", "sbi", "2026-12-01", -5_000_00, "IMPS TO AC 5678"), i]);
        assert_eq!(f[0].certainty, 3);
    }

    #[test]
    fn a_card_name_alone_is_not_sure() {
        let f = detect(&[t("a", "sbi", "2026-12-01", -800_00, "POS SBI CARD ZARA")]);
        assert_eq!((f[0].kind, f[0].certainty), (Kind::CardBill, 2));
    }

    #[test]
    fn same_account_or_far_apart_is_not_a_transfer() {
        assert!(
            detect(&[
                t("o", "sbi", "2026-12-01", -500_00, "X"),
                t("i", "sbi", "2026-12-01", 500_00, "Y"),
            ])
            .is_empty()
        );
        assert!(
            detect(&[
                t("o", "sbi", "2026-12-01", -500_00, "X"),
                t("i", "hdfc", "2026-12-09", 500_00, "Y"),
            ])
            .is_empty()
        );
    }

    #[test]
    fn two_candidates_is_only_a_suggestion() {
        let f = detect(&[
            t("o", "sbi", "2026-12-02", -500_00, "X"),
            t("i1", "hdfc", "2026-12-01", 500_00, "Y"),
            t("i2", "axis", "2026-12-04", 500_00, "Z"),
        ]);
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].certainty, f[0].in_id.as_deref()), (1, Some("i1")));
    }

    #[test]
    fn fee_only_counts_the_fee() {
        let f = detect(&[
            t("o", "sbi", "2026-12-01", -10_000_00, "NEFT"),
            t("i", "hdfc", "2026-12-01", 9_990_00, "NEFT"),
        ]);
        assert_eq!((f[0].kind, f[0].fee_minor), (Kind::FeeOnly, Some(10_00)));
        // A gap larger than the fee limit is two unrelated payments.
        assert!(
            detect(&[
                t("o", "sbi", "2026-12-01", -10_000_00, "NEFT"),
                t("i", "hdfc", "2026-12-01", 9_000_00, "NEFT"),
            ])
            .is_empty()
        );
    }

    #[test]
    fn one_sided_kinds() {
        let f = detect(&[
            t("a", "sbi", "2026-12-01", -2_000_00, "UPI/LITE TOPUP/123"),
            t("b", "sbi", "2026-12-01", -8_240_00, "SBI CARD PAYMENT 7001"),
            t("c", "sbi", "2026-12-01", -1_000_00, "UPI/CRED CLUB/xyz"),
            t("d", "sbi", "2026-12-01", -60_00, "DELHI METRO RAIL"),
        ]);
        let k: Vec<(&str, Kind, u8)> = f
            .iter()
            .map(|f| (f.out_id.as_str(), f.kind, f.certainty))
            .collect();
        assert_eq!(
            k,
            vec![
                ("a", Kind::UpiLite, 3),
                ("b", Kind::CardBill, 3),
                ("c", Kind::CardBill, 2)
            ]
        );
    }

    #[test]
    fn money_in_alone_is_never_a_transfer() {
        assert!(detect(&[t("i", "sbi", "2026-12-01", 65_000_00, "SALARY SBI CARD")]).is_empty());
    }

    fn tb(id: &str, acc: &str, bank: &str, credit: bool, day: &str, amt: i64, text: &str) -> Tx {
        Tx {
            bank: Some(bank.into()),
            credit,
            ..t(id, acc, day, amt, text)
        }
    }

    #[test]
    fn shared_upi_reference_is_sure() {
        let f = detect(&[
            tb(
                "o",
                "a",
                "sbi",
                false,
                "2026-12-01",
                -4_000_00,
                "UPI- TRANSFER TO 123 UPI/DR/512345678901/ARJUN M/HDFC/x@ok/",
            ),
            tb(
                "i",
                "b",
                "hdfc",
                false,
                "2026-12-02",
                4_000_00,
                "UPI-ARJUN M MENON-x@ok-SBIN0001-512345678901-PAY",
            ),
            // The same amount, no reference: an unrelated credit stays out.
            tb(
                "z",
                "c",
                "axis",
                false,
                "2026-12-01",
                4_000_00,
                "NEFT SALARY",
            ),
        ]);
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(
            (f[0].out_id.as_str(), f[0].in_id.as_deref(), f[0].certainty),
            ("o", Some("i"), 3)
        );
    }

    #[test]
    fn card_bill_with_payment_words_is_sure_only_when_alone() {
        let f = detect(&[
            tb(
                "o",
                "a",
                "sbi",
                false,
                "2026-12-01",
                -9_876_00,
                "BILLDESK HDFC",
            ),
            tb(
                "i",
                "card",
                "hdfc",
                true,
                "2026-12-02",
                9_876_00,
                "CC PAYMENT RECEIVED THANK YOU",
            ),
        ]);
        assert_eq!(
            (f[0].kind, f[0].certainty, f[0].in_id.as_deref()),
            (Kind::CardBill, 3, Some("i"))
        );
        // Two debits, one credit: not sure.
        let f = detect(&[
            tb(
                "o",
                "a",
                "sbi",
                false,
                "2026-12-01",
                -9_876_00,
                "BILLDESK HDFC",
            ),
            tb(
                "p",
                "b",
                "axis",
                false,
                "2026-12-01",
                -9_876_00,
                "BILLDESK HDFC",
            ),
            tb(
                "i",
                "card",
                "hdfc",
                true,
                "2026-12-02",
                9_876_00,
                "CC PAYMENT RECEIVED",
            ),
        ]);
        assert!(f.iter().all(|x| x.certainty < 3), "{f:?}");
        // The same bill paid twice, two credits: paired in date order.
        let f = detect(&[
            tb("o1", "a", "sbi", false, "2026-12-01", -100_00, "CC BILL"),
            tb("o2", "a", "sbi", false, "2026-12-02", -100_00, "CC BILL"),
            tb(
                "i1",
                "card",
                "icici",
                true,
                "2026-12-01",
                100_00,
                "PAYMENT RECEIVED",
            ),
            tb(
                "i2",
                "card",
                "icici",
                true,
                "2026-12-03",
                100_00,
                "PAYMENT RECEIVED",
            ),
        ]);
        let mut got: Vec<_> = f
            .iter()
            .map(|x| (x.out_id.as_str(), x.in_id.as_deref(), x.certainty))
            .collect();
        got.sort();
        assert_eq!(got, [("o1", Some("i1"), 3), ("o2", Some("i2"), 3)]);
    }

    #[test]
    fn own_name_pairs_and_one_sided_rows() {
        let f = detect(&[
            // Teaches the name.
            tb(
                "r1",
                "a",
                "sbi",
                false,
                "2026-11-01",
                -500_00,
                "UPI/DR/612345678901/ARJUN MENON/HDFC/x@ok",
            ),
            tb(
                "r2",
                "b",
                "hdfc",
                false,
                "2026-11-01",
                500_00,
                "UPI/CR/612345678901/ARJUN MENON/SBIN/x@ok",
            ),
            // No reference, own name both sides, a day apart.
            tb(
                "o",
                "a",
                "sbi",
                false,
                "2026-12-01",
                -2_000_00,
                "UPI/DR/700000000001/ARJUN MENON/HDFC/x@ok",
            ),
            tb(
                "i",
                "b",
                "hdfc",
                false,
                "2026-12-02",
                2_000_00,
                "UPI/CR/700000000002/ARJUN MENON K/SBIN/x@ok",
            ),
            // Own name, the other bank not fetched: one-sided.
            tb(
                "x",
                "a",
                "sbi",
                false,
                "2026-12-05",
                -700_00,
                "UPI/DR/700000000003/ARJUN MENON/UTIB/x@ok",
            ),
            // Someone else: not a transfer.
            tb(
                "y",
                "a",
                "sbi",
                false,
                "2026-12-05",
                -700_00,
                "UPI/DR/700000000004/RAMESH KUMAR/UTIB/r@ok",
            ),
        ]);
        let by = |id: &str| f.iter().find(|x| x.out_id == id);
        assert_eq!(
            by("o").map(|x| (x.in_id.as_deref(), x.certainty)),
            Some((Some("i"), 3)),
            "{f:?}"
        );
        assert_eq!(
            by("x").map(|x| (x.in_id.as_deref(), x.certainty)),
            Some((None, 3)),
            "{f:?}"
        );
        assert!(by("y").is_none(), "{f:?}");
    }
}
