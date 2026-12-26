//! Transfers: money that only moves, so it is never income or spending
//! (build step 5, `docs/FEATURES.md`).
//!
//! [`detect`] gives the same answer as the Omarchy widget
//! (`txdb/transfers.py`), over all payments: a shared UPI reference, a card
//! bill, the user's own name, a failed payment and its reversal. A category
//! does not hide a payment from these rules. Then, for payments nobody decided
//! about:
//!
//! - the narration says "self" or names the other account, and one equal
//!   payment fits;
//! - a payment the user put in "Between my accounts" or "Credit card bill";
//! - **upi_lite**: a top-up of the UPI Lite wallet;
//! - **card_bill** by its text alone, with the card not in the data.
//!
//! An equal amount alone is never a transfer. Each finding has a certainty: the
//! store links 3 at once and shows 2 (a card app such as CRED) as a suggestion.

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
    /// What the user wrote about it.
    pub note: String,
    /// The account's bank in lower case (`sbi`, `hdfc`, ...), when known.
    pub bank: Option<String>,
    /// The account is a credit card.
    pub credit: bool,
    /// The user put it in "Between my accounts" or "Credit card bill".
    pub marked: Option<Kind>,
    /// The user decided about it in another way (a category, a flow, lines):
    /// only the widget's rules look at it.
    pub decided: bool,
}

/// A credit card of the user, and the bills it asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub account_id: String,
    pub bank: Option<String>,
    pub last4: Option<String>,
    /// First day, last day and amount of each bill: a payment in these days can be for it.
    pub bills: Vec<(Date, Date, i64)>,
}

/// Apps and pages where people pay a card bill. Their name alone proves nothing: they sell and
/// recharge too.
const BILL_APPS: &[&str] = &[
    "AMAZON",
    "AMAZONPAY",
    "BILLPAY",
    "BILLDESK",
    "BBPS",
    "CRED",
    "CREDCLUB",
    "PHONEPE",
    "PAYTM",
    "GPAY",
    "GOOGLE",
    "GOOGLEPAY",
    "MOBIKWIK",
    "FREECHARGE",
    "CHEQ",
];
/// Paid to one of these apps. A shop's own UPI address ("paytm.s1x@pty") names the app too: it does not count.
fn by_app(text: &str) -> bool {
    let words: Vec<&str> = text.split(['/', '-', ' ']).collect();
    // "PAYTM-78234@PTYBL" is one address with a dash in it.
    let of_address = |i: usize| {
        words.get(i + 1).is_some_and(|w| {
            w.split_once('@')
                .is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
    };
    let named: Vec<&str> = words
        .iter()
        .enumerate()
        .filter(|(i, w)| {
            !w.contains('@')
                && !(w.contains('.') && w.bytes().any(|b| b.is_ascii_digit()))
                && !of_address(*i)
        })
        .map(|(_, w)| *w)
        .collect();
    text_key(&named.join(" "))
        .split(' ')
        .any(|w| BILL_APPS.contains(&w))
}

/// Cards that have no bill: the word that stands right before "card".
const OTHER_CARDS: &[&str] = &[
    "GIFT",
    "SIM",
    "METRO",
    "DEBIT",
    "BIRTHDAY",
    "GREETING",
    "WEDDING",
    "INVITATION",
    "ID",
    "IDENTITY",
    "PAN",
    "AADHAAR",
    "RATION",
    "LIBRARY",
    "VISITING",
    "MEMORY",
    "SD",
    "PREPAID",
    "FOREX",
    "BUS",
    "MEMBERSHIP",
    "FASTAG",
    "GAME",
    "REPORT",
];

/// Does the note say that a card bill was paid? 3: it says so. 2: it only names a credit card.
fn note_says(note: &str, app: bool) -> Option<u8> {
    let key = text_key(note);
    let has = |l: &[&str]| key.split(' ').any(|w| l.contains(&w));
    let card = key.contains("CREDIT CARD") || has(&["CC", "CREDITCARD"]);
    let bill = has(&[
        "BILL",
        "BILLS",
        "PAYMENT",
        "REPAYMENT",
        "DUE",
        "DUES",
        "OUTSTANDING",
    ]);
    // A plain "card" can be a gift card or a SIM card: then the bank or the app must say more.
    // The word right before it tells which card it is.
    let bank = bank_in(note).is_some();
    let words: Vec<&str> = key.split(' ').collect();
    let other = words.windows(2).any(|w| {
        w[1] == "CARD"
            && (OTHER_CARDS.contains(&w[0])
                || (!(bank && bill) && ["BUSINESS", "TRAVEL"].contains(&w[0])))
    });
    let some = card || (has(&["CARD"]) && !other && (app || bank));
    match (some, bill) {
        (true, true) => Some(3),
        _ if card => Some(if app { 3 } else { 2 }),
        _ => None,
    }
}

pub fn note_names_a_card(note: &str) -> bool {
    note_says(note, true).is_some()
}

/// The bank that a note names.
fn bank_in(note: &str) -> Option<&'static str> {
    let key = text_key(note);
    let has = |w: &str| key.split(' ').any(|x| x == w);
    [
        ("HDFC", "hdfc"),
        ("SBI", "sbi"),
        ("AXIS", "axis"),
        ("ICICI", "icici"),
    ]
    .into_iter()
    .find(|(w, _)| has(w))
    .map(|(_, b)| b)
}

/// This payment is a bill of the card to the paisa, or rounded up to the next rupee.
fn pays(c: &Card, day: Date, out_minor: i64) -> bool {
    c.bills.iter().any(|(from, to, bill)| {
        *bill >= 10_000 && day >= *from && day <= *to && (0..100).contains(&(out_minor - bill))
    })
}

/// "XX9002", "552260XXXXXX9002": a card number with its middle hidden.
fn masks(word: &str, last4: &str) -> bool {
    word.strip_suffix(last4)
        .is_some_and(|m| m.ends_with('X') && m.bytes().all(|b| b == b'X' || b.is_ascii_digit()))
}

/// The card a bill payment went to, when the payment tells it: its last digits, the bank in the
/// user's note, or the amount of a bill. `None` when two could be it.
pub fn card_of<'a>(
    text: &str,
    note: &str,
    day: Date,
    amount_minor: i64,
    cards: &'a [Card],
) -> Option<&'a Card> {
    let only = |l: Vec<&'a Card>| (l.len() == 1).then(|| l[0]);
    let words = text_key(&format!("{text} {note}"));
    let named = |c: &&Card| {
        c.last4
            .as_deref()
            .is_some_and(|l| l.len() == 4 && words.split(' ').any(|w| w == l || masks(w, l)))
    };
    let hit = only(cards.iter().filter(named).collect());
    if hit.is_some() {
        return hit;
    }
    let of_bank: Vec<&Card> = match bank_in(note) {
        Some(b) => cards
            .iter()
            .filter(|c| c.bank.as_deref() == Some(b))
            .collect(),
        None => cards.iter().collect(),
    };
    if bank_in(note).is_some() && of_bank.len() == 1 {
        return only(of_bank);
    }
    only(
        of_bank
            .into_iter()
            .filter(|c| pays(c, day, -amount_minor))
            .collect(),
    )
}
/// The bank of the card, when the note names it and no card here is it.
pub fn card_bank(note: &str) -> Option<&'static str> {
    bank_in(note)
}

/// The payment names the card of a bank ("ICICI CARD"), in the narration or in the note.
pub fn names_another_bank(text: &str, note: &str, bank: Option<&str>) -> bool {
    let key = text_key(text);
    let said = [
        ("HDFC CARD", "hdfc"),
        ("SBI CARD", "sbi"),
        ("SBICARD", "sbi"),
        ("ICICI CARD", "icici"),
        ("AXIS CARD", "axis"),
        ("AMEX", "amex"),
    ]
    .into_iter()
    .find(|(w, _)| key.contains(w))
    .map(|(_, b)| b);
    [bank_in(note), said]
        .into_iter()
        .flatten()
        .any(|b| Some(b) != bank)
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
        // Paid to CRED, not a shop "PAID VIA CRED" or a "@yescred" id.
        "CRED CLUB",
        "CREDCLUB",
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
    } else if LIKELY.iter().any(|s| key.contains(s)) {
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

fn is_reversal(text: &str) -> bool {
    let t = text.trim_start().as_bytes();
    t.len() > 3
        && t[..3].eq_ignore_ascii_case(b"REV")
        && (t[3] == b'-' || t[3].is_ascii_whitespace())
}

fn has_card_words(text: &str) -> bool {
    let k = text_key(text);
    let padded = format!(" {k} ");
    CARD_WORDS
        .iter()
        .any(|w| padded.contains(&format!(" {w} ")))
}

/// Letters only, so "ARJUN M", "ARJUNM" and "arjunm7" are one name. Only UPI,
/// NEFT and IMPS rows name a person.
fn norm_name(text: &str) -> Option<String> {
    let up = text.trim().to_uppercase();
    if !["UPI", "NEFT", "IMPS"].iter().any(|w| up.contains(w)) {
        return None; // a deposit of one's own ("MOB-TD/926.../NAME") is not a move
    }
    let letters = |n: &str| {
        let n: String = n
            .chars()
            .map(|c| if c == '0' { 'O' } else { c })
            .filter(char::is_ascii_alphabetic)
            .collect();
        (!n.is_empty()).then_some(n)
    };
    // UPI/DR/<ref>/<name>/... : the field after the reference.
    let mut fields = up.split('/');
    if fields.any(|f| f.len() >= 6 && f.bytes().all(|b| b.is_ascii_digit())) {
        let name = fields.next()?;
        return if name.contains('@') {
            None
        } else {
            letters(name)
        };
    }
    // UPI-<name>-<vpa>-<ifsc>-<ref>-<remark>
    if let Some(rest) = up.strip_prefix("UPI-") {
        return letters(rest.split('-').next()?);
    }
    letters(&crate::payee::parse(text)?.key)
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
        kind: if fee.is_some() {
            Kind::FeeOnly
        } else if i.is_some_and(|i| i.credit) {
            Kind::CardBill
        } else {
            kind
        },
        fee_minor: fee,
        certainty: 3,
    });
}

fn detect_sure(
    txns: &[Tx],
    ruled: &HashSet<String>,
    out: &mut Vec<Found>,
    used: &mut HashSet<String>,
) {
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
        // A failed payment and the bank's "REV-UPI-..." that gives it back: a
        // move from the account to itself, not a refund.
        if o.account_id == i.account_id && i.amount_minor == -o.amount_minor && is_reversal(&i.text)
        {
            sure(out, used, o, Some(i), Kind::Own);
            continue;
        }
        if o.account_id == i.account_id
            || (i.amount_minor != -o.amount_minor && !ref_fee_ok(o.amount_minor, i.amount_minor))
        {
            continue;
        }
        sure(out, used, o, Some(i), Kind::Own);
        ref_pairs.push((o, i));
    }

    // 2. A card bill: bank debit and card credit.
    let debits: Vec<&Tx> = txns
        .iter()
        .filter(|t| !used.contains(&t.id) && t.amount_minor < 0 && !t.credit)
        .filter(|t| !ruled.contains(&t.id))
        .collect();
    let credits: Vec<&Tx> = txns
        .iter()
        .filter(|t| !used.contains(&t.id) && t.amount_minor > 0 && t.credit)
        .filter(|t| !ruled.contains(&t.id))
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
    detect_with(txns, &[], &Ruled::default())
}

/// What the user decided already.
#[derive(Debug, Clone, Default)]
pub struct Ruled {
    /// Payments with an answer of the user: they are not looked at again, and they take no bill
    /// and no line of a card from the payment that really paid it.
    pub ids: HashSet<String>,
    /// Bills that are paid: the card, the day and the amount (more than 0) of each payment.
    pub paid: Vec<(String, Date, i64)>,
}

/// [`detect`], with the user's cards: a payment to a bill app of exactly an open bill's amount
/// is that bill.
pub fn detect_with(txns: &[Tx], cards: &[Card], ruled: &Ruled) -> Vec<Found> {
    let mut out = Vec::new();
    let mut used = HashSet::new();
    detect_sure(txns, &ruled.ids, &mut out, &mut used);
    // One bill is paid by one payment: also by one whose card side is here already.
    let mut paid: HashSet<(usize, usize)> = HashSet::new();
    // The open bills that a payment fits: of one card, when the payment names it.
    let open_bills = |paid: &HashSet<(usize, usize)>, day: Date, out: i64, of: Option<&str>| {
        let mut fit = Vec::new();
        for (n, c) in cards.iter().enumerate() {
            for (k, (from, to, bill)) in c.bills.iter().enumerate() {
                if of.is_none_or(|a| a == c.account_id)
                    && !paid.contains(&(n, k))
                    && *bill >= 10_000
                    && day >= *from
                    && day <= *to
                    && (0..100).contains(&(out - bill))
                {
                    fit.push(((n, k), *to, *bill));
                }
            }
        }
        fit
    };
    // It pays one of them, the oldest. What the bank's page calls the last payment (a few days
    // long) is the same bill once more.
    let claim = |paid: &mut HashSet<(usize, usize)>, fit: &[((usize, usize), Date, i64)]| {
        let short = |(n, k): (usize, usize)| {
            let (from, to, _) = cards[n].bills[k];
            from.days_until(to) <= 5
        };
        if let Some((one, ..)) = fit.iter().min_by_key(|(k, to, _)| (short(*k), *to, *k)) {
            paid.insert(*one);
            paid.extend(
                fit.iter()
                    .map(|f| f.0)
                    .filter(|k| k.0 == one.0 && short(*k)),
            );
        }
    };
    let names = |t: &Tx| {
        card_of(&t.text, &t.note, t.day, t.amount_minor, cards).map(|c| c.account_id.as_str())
    };
    let lines = txns
        .iter()
        .filter(|t| t.credit && t.amount_minor > 0 && used.contains(&t.id))
        .map(|t| (t.account_id.as_str(), t.day, t.amount_minor));
    let mut settled: Vec<(&str, Date, i64)> = ruled
        .paid
        .iter()
        .map(|(c, d, m)| (c.as_str(), *d, *m))
        .chain(lines)
        .collect();
    settled.sort_by_key(|(_, day, _)| *day);
    for (card, day, out) in settled {
        let fit = open_bills(&paid, day, out, Some(card));
        // A bill that an earlier payment of its own pays is left to that one, if there is another.
        let own = |(n, k): (usize, usize)| {
            let (from, to, bill) = cards[n].bills[k];
            txns.iter().any(|t| {
                let bill_words = || card_bill(&text_key(&t.text)) == Some(3);
                t.day < day
                    && t.day >= from
                    && t.day <= to
                    && (0..100).contains(&(-t.amount_minor - bill))
                    && !t.credit
                    && !t.decided
                    && !used.contains(&t.id)
                    && !ruled.ids.contains(&t.id)
                    && (by_app(&t.text) || bill_words())
                    && names(t).is_none_or(|a| a == cards[n].account_id)
            })
        };
        let free: Vec<_> = fit.iter().filter(|f| !own(f.0)).copied().collect();
        claim(&mut paid, if free.is_empty() { &fit } else { &free });
    }

    // The narration or the user says it is a move: exactly one equal payment in
    // another account must fit, and fit only this one.
    let open = |t: &&Tx| !t.decided || t.marked.is_some();
    let outs: Vec<&Tx> = txns
        .iter()
        .filter(|t| t.amount_minor < 0)
        .filter(open)
        .collect();
    let ins: Vec<&Tx> = txns
        .iter()
        .filter(|t| t.amount_minor > 0)
        .filter(open)
        .collect();
    let fits = |o: &Tx, i: &Tx| {
        i.amount_minor == -o.amount_minor
            && o.account_id != i.account_id
            && o.day.days_until(i.day).abs() <= WINDOW_DAYS
    };
    for o in &outs {
        if used.contains(&o.id) {
            continue;
        }
        let mut cands = ins.iter().filter(|i| !used.contains(&i.id) && fits(o, i));
        let (Some(i), None) = (cands.next(), cands.next()) else {
            continue;
        };
        let rivals = outs
            .iter()
            .any(|o2| o2.id != o.id && !used.contains(&o2.id) && fits(o2, i));
        let own = o.marked.is_some()
            || i.marked.is_some()
            || says_own(&text_key(&o.text), i.last4.as_deref())
            || says_own(&text_key(&i.text), o.last4.as_deref());
        if own && !rivals {
            sure(&mut out, &mut used, o, Some(i), Kind::Own);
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

    // A payment that an older category still calls a purchase, when it is clearly a card bill: the
    // user's own note says so, or it is the amount of a bill to the paisa, not a round sum.
    for o in txns {
        if o.amount_minor >= 0
            || !o.decided
            || o.credit
            || used.contains(&o.id)
            || ruled.ids.contains(&o.id)
        {
            continue;
        }
        let app = by_app(&o.text);
        let free = open_bills(&paid, o.day, -o.amount_minor, names(o));
        let exact = app
            && free
                .iter()
                .any(|(_, _, b)| *b == -o.amount_minor && *b >= 100_000 && b % 1_000 != 0);
        if exact || note_says(&o.note, app) == Some(3) {
            claim(&mut paid, &free);
            sure(&mut out, &mut used, o, None, Kind::CardBill);
        }
    }

    // One-sided: UPI Lite top-ups and card bills paid from a bank account.
    for o in outs {
        if used.contains(&o.id) || o.credit || ruled.ids.contains(&o.id) {
            continue;
        }
        let key = text_key(&o.text);
        let found = if is_upi_lite(&key) {
            Some((Kind::UpiLite, 3))
        } else {
            let app = by_app(&o.text);
            let free = if app {
                open_bills(&paid, o.day, -o.amount_minor, names(o))
            } else {
                Vec::new()
            };
            // A round sum can be anything: then the bill is only a suggestion.
            let due = free
                .iter()
                .map(|(_, _, b)| if b % 1_000 == 0 { 2 } else { 3 })
                .max();
            // "BILLPAY" alone says nothing: it is a power bill now and then.
            let sure = [card_bill(&key), note_says(&o.note, app), due]
                .into_iter()
                .flatten()
                .max();
            if sure == Some(3) {
                claim(&mut paid, &free);
            }
            sure.map(|c| (Kind::CardBill, c))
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
            note: String::new(),
            bank: None,
            credit: false,
            marked: None,
            decided: false,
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
        // Two that could be it: none is picked, the marked one keeps one side.
        let o2 = t("o2", "hdfc", "2026-11-29", -5_000_00, "IMPS P2A 99");
        let f = detect(&[o, o2, i.clone()]);
        assert!(f.len() == 1 && f[0].in_id.is_none(), "{f:?}");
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
    fn amount_alone_is_never_a_transfer() {
        let f = detect(&[
            t("o", "sbi", "2026-12-01", -5_000_00, "UPI/RAVI/OKAXIS"),
            t("i", "hdfc", "2026-12-01", 5_000_00, "NEFT ACME"),
        ]);
        assert!(f.is_empty(), "{f:?}");
        // Nor with a small difference.
        let f = detect(&[
            t("o", "sbi", "2026-12-01", -10_000_00, "NEFT"),
            t("i", "hdfc", "2026-12-01", 9_990_00, "NEFT"),
        ]);
        assert!(f.is_empty(), "{f:?}");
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
    fn a_purchase_is_not_a_card_bill() {
        let day = |d: &str| Date::parse(d).unwrap();
        let cards = [Card {
            account_id: "c".into(),
            bank: Some("hdfc".into()),
            last4: Some("2222".into()),
            bills: vec![
                (day("2026-12-01"), day("2026-12-30"), 500_00),
                (day("2026-12-01"), day("2026-12-30"), 4_320_40),
            ],
        }];
        let app = "UPI/DR/123456789012/AMAZON PAY/YESB/x";
        let mut gift = t("g", "sbi", "2026-12-08", -1_000_00, app);
        gift.note = "Gift card payment".into();
        gift.decided = true;
        assert!(detect_with(&[gift], &cards, &Ruled::default()).is_empty());
        // A round sum is only a suggestion, and a shop's address is not the app.
        let round = t("r", "sbi", "2026-12-08", -500_00, app);
        let shop = t(
            "s",
            "sbi",
            "2026-12-10",
            -500_00,
            "UPI/DR/123456789013/TEA STALL/YESB/paytm.s1x9",
        );
        let f = detect_with(&[round, shop], &cards, &Ruled::default());
        assert_eq!((f.len(), f[0].out_id.as_str(), f[0].certainty), (1, "r", 2));
        // One bill is paid once.
        let bill = |id: &str, d: &str| t(id, "sbi", d, -4_321_00, app);
        let f = detect_with(
            &[bill("a", "2026-12-08"), bill("b", "2026-12-10")],
            &cards,
            &Ruled::default(),
        );
        assert_eq!((f.len(), f[0].out_id.as_str(), f[0].certainty), (1, "a", 3));
    }

    #[test]
    fn a_card_bill_paid_through_an_app() {
        let day = |d: &str| Date::parse(d).unwrap();
        let card = |id: &str, bank: &str, last4: &str, bill: i64| Card {
            account_id: id.into(),
            bank: Some(bank.into()),
            last4: Some(last4.into()),
            bills: vec![(day("2026-12-05"), day("2027-01-05"), bill)],
        };
        let cards = [
            card("h", "hdfc", "1111", 4_320_40),
            card("i", "icici", "2222", 900_00),
        ];
        let app = "UPI/DR/123456789012/AMAZON PAY/YESB/x/y";
        let one = |amt: i64, text: &str, note: &str| {
            let mut p = t("a", "sbi", "2026-12-20", amt, text);
            p.note = note.into();
            let c = card_of(text, note, p.day, amt, &cards).map(|c| c.account_id.clone());
            (
                detect_with(&[p], &cards, &Ruled::default())
                    .first()
                    .map(|f| (f.kind, f.certainty)),
                c,
            )
        };
        let sure = Some((Kind::CardBill, 3));
        // The bill to the paisa, or rounded up to the rupee.
        assert_eq!(one(-4_320_40, app, ""), (sure, Some("h".into())));
        assert_eq!(one(-4_321_00, app, ""), (sure, Some("h".into())));
        // Shopping stays shopping, and the amount alone at a shop proves nothing.
        assert_eq!(one(-4_322_00, app, "new shoes"), (None, None));
        assert_eq!(one(-900_00, "UPI/DR/1/RAVI STORES/SBIN/x", "").0, None);
        // The user's own words, with the bank or without it.
        assert_eq!(
            one(-50_00, app, "ICICI card bill"),
            (sure, Some("i".into()))
        );
        assert_eq!(one(-50_00, app, "credit card"), (sure, None));
        assert_eq!(
            one(-50_00, "UPI/DR/1/RAVI/SBIN/x", "birthday card bill").0,
            None
        );
        assert_eq!(
            one(-50_00, "UPI/DR/1/RAVI/SBIN/x", "cc bill 2222"),
            (sure, Some("i".into()))
        );
        // A bill page alone can be a power bill.
        assert_eq!(
            one(-1_500_00, "UPI/DR/1/AXIS B/UTIB/BILLPAY.a/x", "").0,
            None
        );
        // An old category does not hide a bill paid to the paisa; a round sum stays as it is.
        let mut p = t("a", "sbi", "2026-12-20", -4_320_40, app);
        p.decided = true;
        assert_eq!(
            detect_with(&[p.clone()], &cards, &Ruled::default()).len(),
            1
        );
        p.amount_minor = -900_00;
        assert!(detect_with(&[p], &cards, &Ruled::default()).is_empty());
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
    fn a_decided_payment_is_only_for_the_sure_rules() {
        let dec = |mut x: Tx| {
            x.decided = true;
            x
        };
        // The same bill paid twice, one of the two in the wrong category.
        let card = |id: &str| {
            tb(
                id,
                "card",
                "icici",
                true,
                "2026-11-30",
                100_00,
                "BBPS Payment received",
            )
        };
        let pay = |id: &str, r: &str| {
            let t = format!("UPI- TRANSFER TO 1 UPI/DR/{r}/Axis Bank/UTIB/billpay.ax/NO R");
            tb(id, "a", "sbi", false, "2026-11-30", -100_00, &t)
        };
        let f = detect(&[
            pay("o1", "111111111111"),
            dec(pay("o2", "222222222222")),
            card("i1"),
            card("i2"),
        ]);
        let mut got: Vec<_> = f
            .iter()
            .map(|x| (x.out_id.as_str(), x.in_id.as_deref(), x.kind, x.certainty))
            .collect();
        got.sort();
        assert_eq!(
            got,
            [
                ("o1", Some("i1"), Kind::CardBill, 3),
                ("o2", Some("i2"), Kind::CardBill, 3)
            ]
        );
        // The text rules leave it to the user.
        assert!(
            detect(&[dec(t(
                "a",
                "sbi",
                "2026-12-01",
                -50_00,
                "CREDIT CARD PAYMENT"
            ))])
            .is_empty()
        );
    }

    #[test]
    fn a_failed_payment_and_its_reversal_net_to_zero() {
        let o = t(
            "o",
            "hdfc",
            "2026-03-02",
            -100_00,
            "UPI-RAVI-R@OK-HDFC0000001-100000000011-X",
        );
        let i = t(
            "i",
            "hdfc",
            "2026-03-02",
            100_00,
            "REV-UPI-501-R@OK-100000000011-X",
        );
        let f = detect(&[o.clone(), i]);
        assert_eq!((f.len(), f[0].in_id.as_deref()), (1, Some("i")));
        // Money back from the same person is not a reversal.
        let i = t(
            "i",
            "hdfc",
            "2026-03-02",
            100_00,
            "UPI-RAVI-R@OK-HDFC0000001-100000000011-X",
        );
        assert!(detect(&[o, i]).is_empty());
    }

    #[test]
    fn names_are_letters_only() {
        for x in [
            "UPI- TRANSFER TO 40123 UPI/DR/400000000021/arjunm7/HDFC/arj-/UPI",
            "UPI-ARJUN M-ARJ@OK-SBIN0001000-200000000031-X",
            "UPI/P2A/200000000031/ARJUN M/HDFC BANK/x",
        ] {
            assert_eq!(norm_name(x).as_deref(), Some("ARJUNM"), "{x}");
        }
        assert_eq!(norm_name("UPI/DR/400000000021/a@ok/HDFC"), None);
        assert_eq!(norm_name("ATM CASH ARJUN"), None);
        assert_eq!(norm_name("MOB-TD/900000000000009/ARJUN M"), None);
    }

    #[test]
    fn one_sided_kinds() {
        let f = detect(&[
            t("a", "sbi", "2026-12-01", -2_000_00, "UPI/LITE TOPUP/123"),
            t("b", "sbi", "2026-12-01", -8_240_00, "SBI CARD PAYMENT 7001"),
            t("c", "sbi", "2026-12-01", -1_000_00, "UPI/CRED CLUB/xyz"),
            t("d", "sbi", "2026-12-01", -60_00, "DELHI METRO RAIL"),
            t(
                "e",
                "sbi",
                "2026-12-01",
                -90_00,
                "UPI-FUELS-Q@YBL-YESB0-1-PAID VIA CRED",
            ),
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
