//! What a payment row shows: the counterparty's name and the payer's own
//! remark, read from the bank's narration. The names are an exact port of the
//! Omarchy widget's `txdb/keys.py` (`parsed_counterparty`, `display_counterparty`),
//! the same rules as its `Model.js`. Names keep the bank's own case, as the
//! widget shows them. `tools/import/parity.py` checks them against the widget's
//! own code on real rows. [`note`] starts from the widget's `note` and knows more:
//! text an app or a bank writes by itself is no remark of the payer.
//!
//! [`typed`] is the one answer to "did the payer write a remark?": it reads only
//! the text forms it knows. The rules ("has no note") ask it. [`note`] is what the
//! screen shows and the AI reads: for a form that is not known, also the bank's own
//! words after the last long number.
//!
//! Display only: payee keys still come from [`crate::payee::parse`].

use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shown {
    /// The counterparty, when the narration names one.
    pub name: Option<String>,
    /// The payer's remark ("MF AND FD"), empty when it says nothing.
    pub remark: String,
}

fn re(p: &str) -> Regex {
    Regex::new(p).expect("valid pattern")
}

static LONG_DIGITS: LazyLock<Regex> = LazyLock::new(|| re(r"\d{8,}"));
static SBI_UPI: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^UPI- TRANSFER (?:TO|FROM) \d+ UPI/(?:DR|CR)/\d+/([^/]*)(?:/([^/]*))?(?:/[^/]*)?(?:/(.*))?",
    )
});
static SBI_NEFT: LazyLock<Regex> =
    LazyLock::new(|| re(r"^NEFT- TRANSFER (?:TO|FROM) \d+ NEFT\*[^*]*\*[^*]*\*(.+)$"));
static AXIS_UPI: LazyLock<Regex> =
    LazyLock::new(|| re(r"^UPI/P2[AMV]/\d+/([^/]*)/([^/]*)(?:/([^/]*))?"));
static HDFC_UPI: LazyLock<Regex> =
    LazyLock::new(|| re(r"^UPI-([^-]*)-([^-]*)-([^-]*)-(\d+)(?:-(.*))?$"));
static HDFC_LOOSE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^UPI-(?P<name>.+?)-(?P<vpa>\S+@[A-Za-z0-9.]+)-(?P<ifsc>[A-Za-z]{4}0[A-Za-z0-9]{6})-(?P<ref>\d+)(?:-(?P<remark>.*))?$",
    )
});
/// `IMPS-<ref>-<name>-<bank>-<masked account>-<remark>`.
static HDFC_IMPS: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^IMPS-\d+-.*-[A-Z]{4}-[X*\d]+-(.*)$"));
/// A transfer inside HDFC: `<account>-TPT-<remark>-<name>`; without a remark only the name.
static HDFC_TPT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\d{8,}-TPT-(.+)-[^-]+$"));
/// Any bank: `UPI/DR/<ref>/<name>/<bank>/<upi id>/<remark>`.
static SLASH_UPI: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)\bUPI/(?:DR|CR)/\d+/[^/]*/[^/]*/[^/]*(?:/(.*))?"));
/// ICICI savings: `UPI/<name>/<upi id>/<remark>/<bank>/<ref>/...`.
static UPI_ID_THIRD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^UPI/[^/]*/[^/]*@[^/]*/([^/]*)"));
/// ICICI savings, another form: `UPI/<ref>/<remark>/<upi id>/<bank>/...`.
static UPI_REF_FIRST: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^UPI/\d{8,}/([^/]*)/[^/\s]*@[^/]*"));
/// The UPI id and the slash after it, when a slash in the name moved every field.
static ID_FIRST: LazyLock<Regex> = LazyLock::new(|| re(r"^[^/\s@]+@[^/\s@]+(?:/|$)"));
static BANK_NAME: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^(?:[a-z .&]+ bank( of [a-z ]+)?( ltd| limited)?\.?( [a-z]{1,3})?|bank of (?:baroda|india|maharashtra))$",
    )
});
/// The four letters a bank's branch codes start with.
const BANK_CODES: &[&str] = &[
    "AIRP", "AUBL", "BARB", "BDBL", "BKID", "CBIN", "CITI", "CIUB", "CNRB", "CSBK", "DBSS", "DCBL",
    "DLXB", "ESFB", "ESMF", "FDRL", "FINO", "HDFC", "HSBC", "IBKL", "ICIC", "IDFB", "IDIB", "INDB",
    "IOBA", "IPOS", "JAKA", "JIOP", "JSFB", "KARB", "KKBK", "KVBL", "MAHB", "NSPB", "PSIB", "PUNB",
    "PYTM", "RATN", "SBIN", "SCBL", "SIBL", "SRCB", "SVCB", "TJSB", "TMBL", "UBIN", "UCBA", "UJVN",
    "USFB", "UTIB", "YESB",
];

fn is_bank(s: &str) -> bool {
    BANK_CODES.contains(&s) || BANK_NAME.is_match(s)
}

static HDFC_PLAIN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^UPI-(?P<name>[^@]+)$"));

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn g(c: &regex::Captures, i: usize) -> String {
    clean(c.get(i).map_or("", |m| m.as_str()))
}

/// The bank code the rules use (SBI, HDFC, AXIS), from an institution name.
pub fn bank_code(institution: &str) -> &'static str {
    let u = institution.to_uppercase();
    if u.contains("HDFC") {
        "HDFC"
    } else if u.contains("AXIS") {
        "AXIS"
    } else if u.contains("SBI") || u.contains("STATE BANK") {
        "SBI"
    } else if u.contains("ICICI") {
        "ICICI"
    } else {
        ""
    }
}

/// `(name, remark)` for a UPI or NEFT row of SBI, Axis or HDFC.
fn parsed(bank: &str, text: &str) -> Option<(String, String)> {
    match bank {
        "SBI" => {
            if let Some(c) = SBI_UPI.captures(text) {
                return Some((g(&c, 1), g(&c, 3)));
            }
            SBI_NEFT.captures(text).map(|c| (g(&c, 1), String::new()))
        }
        "AXIS" => AXIS_UPI.captures(text).map(|c| (g(&c, 1), g(&c, 3))),
        "HDFC" => HDFC_UPI
            .captures(text)
            .map(|c| (g(&c, 1), g(&c, 5)))
            .filter(|(n, _)| !n.is_empty()),
        _ => None,
    }
}

/// Whole remarks that a payment app writes when the payer typed nothing. Only texts that no
/// person types: "payment", "transfer" or "order" alone stay remarks.
const APP_FILLER: &[&str] = &[
    "UPI",
    "NA",
    "N/A",
    "UPI INTENT",
    "UPIINTENT",
    "ADD MONEY",
    "MANDATEEXECUTE",
    "MANDATEREQUEST",
    "PAID VIA CRED",
    "PAYMENT ON CRED",
    "PAID VIA NAVI UPI",
    "PAID VIA SUPERMONEY",
    "PAYMENT FROM PHONEPE",
    "PAYMENT THROUGH PHONEPE",
    "SENT USING PAYTM",
    "SENT USING PAYTM UPI",
    "PAY TO BHARATPE MERCHANT",
    "GENERATING DYNAMIC QR",
    "NIL",
    // Cut by SBI and Axis after 4 or 6 letters.
    "PAYM",
    "PAYMEN",
    "PAID V",
    "SENT U",
    "UPI PAYMENT",
    "UPI TRANSACTION",
    "IMPS TRANSACTION",
];
/// A bank cuts a long remark (HDFC after 18 letters): from this many letters on, the start of a
/// filler is that filler.
const CUT: usize = 15;

/// A remark that says nothing: empty, only signs (an emoji is a remark), or an app's own words, also when the bank cut
/// it short ("NO RE", "PAYMENT FROM PHONE").
pub fn boilerplate(note: &str) -> bool {
    let n = clean(note).to_uppercase();
    let n = n.trim_end_matches(['.', '-']).trim_end();
    let long = n.chars().count();
    n.chars()
        .all(|c| c.is_ascii_punctuation() || c.is_whitespace())
        || (long >= 4 && "NO REMARKS".starts_with(n))
        || APP_FILLER
            .iter()
            .any(|f| *f == n || (long >= CUT && (f.starts_with(n) || f.replace(' ', "") == n)))
}

/// The remark to show: what the payer typed, else the bank's own words after the last long
/// number. Empty when there is none.
pub fn note(bank: &str, text: &str) -> String {
    let r = known(bank, text).unwrap_or_else(|| tail(bank, text));
    if boilerplate(&r) { String::new() } else { r }
}

/// The remark that the payer typed, empty when there is none or when the text has a form that is
/// not known: the words of a bank must never count as a note of the user.
pub fn typed(bank: &str, text: &str) -> String {
    known(bank, text)
        .filter(|r| !boilerplate(r))
        // SBI cuts "Paid via ..." and "Sent using ..." of an app to one word.
        .filter(|r| bank != "SBI" || !["PAID", "SENT"].contains(&r.to_uppercase().as_str()))
        .unwrap_or_default()
}

/// The remark field of a text form that is known; `None` for any other text.
fn known(bank: &str, text: &str) -> Option<String> {
    if bank == "AXIS"
        && let Some(c) = AXIS_UPI.captures(text)
    {
        // Two forms: `<name>/<bank>/<remark>` and `<name>/<remark>/<bank>`.
        let (a, b) = (g(&c, 2), g(&c, 3));
        return Some(if is_bank(&b) && !is_bank(&a) { a } else { b });
    }
    if let Some((_, r)) = parsed(bank, text) {
        return Some(after_id(&r));
    }
    if bank == "HDFC" {
        // A hyphen in the name or in the UPI id.
        if let Some(c) = HDFC_LOOSE.captures(text) {
            return Some(clean(c.name("remark").map_or("", |m| m.as_str())));
        }
        if let Some(c) = HDFC_IMPS.captures(text).or_else(|| HDFC_TPT.captures(text)) {
            return Some(g(&c, 1));
        }
    }
    if let Some(c) = SLASH_UPI.captures(text) {
        let r = after_id(&g(&c, 1));
        // SBI ends with the remark; another bank can have more fields after it.
        return Some(match r.split_once('/') {
            Some((first, _)) if bank != "SBI" => first.trim().to_string(),
            _ => r,
        });
    }
    UPI_ID_THIRD
        .captures(text)
        .or_else(|| UPI_REF_FIRST.captures(text))
        .map(|c| g(&c, 1))
}

/// A remark without the UPI id before it and the bank's hyphens after it.
fn after_id(r: &str) -> String {
    ID_FIRST
        .replace(r, "")
        .trim_end_matches('-')
        .trim()
        .to_string()
}

/// The bank's own words after the last long number of a text.
fn tail(bank: &str, text: &str) -> String {
    if bank == "HDFC" {
        // What follows the reference is the bank's own text.
        let up = text.to_ascii_uppercase();
        if up.starts_with("NEFT ") || up.starts_with("RTGS ") {
            return String::new();
        }
    }
    // An ICICI card: `UPI-<ref>-<shop>`. The shop is no remark.
    if bank == "ICICI" && text.starts_with("UPI-") {
        return String::new();
    }
    let Some(last) = LONG_DIGITS.find_iter(text).last() else {
        return String::new();
    };
    text[last.end()..]
        .trim_start_matches(|c: char| c == '-' || c.is_whitespace())
        .trim()
        .to_string()
}

/// The widget's `display_counterparty` name.
fn display_name(bank: &str, text: &str) -> Option<String> {
    if let Some((n, _)) = parsed(bank, text) {
        // A UPI id where the name should be ("9876543210@ybl"): never shown.
        return (!n.contains('@')).then_some(n);
    }
    if bank != "HDFC" {
        return None;
    }
    if let Some(c) = HDFC_LOOSE.captures(text) {
        let n = clean(c.name("name").map_or("", |m| m.as_str()));
        if !n.is_empty() {
            return Some(n);
        }
    }
    let ct = clean(text);
    if let Some(c) = HDFC_PLAIN.captures(&ct) {
        let n = clean(c.name("name").map_or("", |m| m.as_str()));
        let mut ch = n.chars();
        if let Some(f) = ch.next() {
            return Some(f.to_uppercase().chain(ch).collect());
        }
    }
    None
}

/// What to show for a narration of this bank (`bank_code`).
pub fn shown(bank: &str, text: &str) -> Shown {
    Shown {
        name: display_name(bank, text).filter(|n| !n.is_empty()),
        remark: note(bank, text),
    }
}

static UPI_ID: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)(?:^|[/\s-])([a-z0-9._]+@[a-z][a-z0-9.]*)(?:[/\s-]|$)"));

/// A UPI payment, by its rail or by the bank's text (most banks give only the text).
pub fn is_upi(rail: &str, text: &str) -> bool {
    static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bUPI\b"));
    rail.starts_with("upi") || text.starts_with("UPI") || WORD.is_match(text)
}

/// The other side's UPI id in small letters. One that the bank hides in part ("****1@ybl") is
/// not told: two people can have it.
pub fn upi_id(text: &str) -> Option<String> {
    if !text.contains('@') {
        return None;
    }
    let whole = HDFC_LOOSE
        .captures(text)
        .and_then(|c| c.name("vpa").map(|m| m.as_str().to_lowercase()));
    match whole {
        Some(v) => (!v.contains('*')).then_some(v),
        None => UPI_ID.captures(text).map(|c| c[1].to_lowercase()),
    }
}

static SHOP_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(pvt|private|priv|ltd|limited|llp|stores?|mart|market|supermarket|hotels?|restaurants?|cafe|bakery|bakers|enterprises?|agenc(y|ies)|services?|traders?|trading|ventures|technolog\w*|medicals?|pharma\w*|hospital\w*|clinic|fuels?|petro\w*|motors|textiles|jewel\w*|foods?|kitchen|bistro|tea|juice|shop|centre|center|solutions|industries|payments?|merchant|razorpay|paytm|bharatpe|phonepe|amazon|swiggy|zomato|flipkart|blinkit|zepto|uber|rapido|cred|club|bank|insurance|finance|college|school|academy|hostel|pg|rent(al|als)?|travels?|tours|recharge|metro|railways?|electricity|upi ?lite|gpay|google|wallet|self|own account|transfer)\b",
    )
    .expect("shop words")
});

/// Whether a payment's shown name is a person's, not a shop's: a friend to split
/// with. Letters and spaces only, no word a business uses, and not a line the bank
/// itself marks as paid to a merchant (P2M).
pub fn is_person(text: &str, name: &str) -> bool {
    let long = name.chars().count();
    (2..=40).contains(&long)
        && name.chars().all(|c| {
            c.is_alphabetic()
                    || c.is_whitespace()
                    || matches!(c, '.' | '\'' | '-')
                    // The vowel signs of Indian scripts are no letters to Unicode.
                    || (!c.is_ascii() && !c.is_numeric() && !c.is_control())
        })
        && !name.eq_ignore_ascii_case("ola")
        && !name.to_lowercase().starts_with("ola cab")
        && !SHOP_WORDS.is_match(name)
        && !text.to_ascii_uppercase().contains("/P2M/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(name: &str, remark: &str) -> Shown {
        Shown {
            name: Some(name.into()),
            remark: remark.into(),
        }
    }

    #[test]
    fn a_person_is_not_a_shop() {
        for n in [
            "ASHA NAIR",
            "Ravi K",
            "Dev M. K",
            "Martina D",
            "Anne-Marie D",
            "कृष्ण",
            "Ola N",
        ] {
            assert!(is_person("UPI/P2A/1/x", n), "{n}");
        }
        for n in [
            "Demo Stores",
            "HILL FUELS",
            "Swiggy",
            "Ola",
            "Self",
            "A1 Traders",
            "x@ybl",
            "",
            "UPI Lite",
        ] {
            assert!(!is_person("UPI/P2A/1/x", n), "{n}");
        }
        assert!(!is_person("UPI/P2M/1/DEMO", "DEMO NAME"));
    }

    #[test]
    fn hdfc_rows() {
        assert_eq!(
            shown(
                "HDFC",
                "UPI-ASHA NAIR-ASHANAIR01@OKICICI-SBIN0001234-612345678901-UPI"
            ),
            s("ASHA NAIR", "")
        );
        assert_eq!(
            shown(
                "HDFC",
                "UPI-RAVI K-9000000001@UPI-UTIB0000001-712345678901-MF AND FD"
            ),
            s("RAVI K", "MF AND FD")
        );
        assert_eq!(
            shown(
                "HDFC",
                "UPI-DEV M K-DEVMK42-1@OKAXIS-SBIN0001234-512345678901-rent"
            ),
            s("DEV M K", "rent")
        );
        assert_eq!(
            shown("HDFC", "Upi-demo Ventures Private Li"),
            s("Demo Ventures Private Li", "")
        );
    }

    #[test]
    fn sbi_and_axis_rows() {
        assert_eq!(
            shown(
                "SBI",
                "UPI- TRANSFER TO 40123456789 UPI/DR/412345678901/RAMESH K/SBIN/ramesh@oksbi/dinner"
            ),
            s("RAMESH K", "dinner")
        );
        assert_eq!(
            shown(
                "SBI",
                "NEFT- TRANSFER FROM 401234 NEFT*HDFC0000123*N123456789*ACME LTD"
            ),
            s("ACME LTD", "")
        );
        assert_eq!(
            shown("AXIS", "UPI/P2M/512345678901/SWIGGY/YESB/food order/"),
            s("SWIGGY", "food order")
        );
        // A UPI id in the name field is never shown as the name.
        assert_eq!(
            shown(
                "SBI",
                "UPI- TRANSFER TO 40123456789 UPI/DR/412345678901/9876543210@ybl/SBIN/x@ybl/"
            )
            .name,
            None
        );
        // An SBI card row is shown as the bank prints it.
        assert_eq!(shown("SBI", "UPI-Lunco Ventures PrivLimited").name, None);
    }

    #[test]
    fn remarks() {
        assert_eq!(note("HDFC", "ACH D- 1234567890-LIC PREMIUM"), "LIC PREMIUM");
        assert!(boilerplate("no re"));
        assert!(!boilerplate("rent"));
    }

    #[test]
    fn text_an_app_writes_is_no_remark() {
        for r in [
            "UPI",
            "upi intent",
            "Paid via CRED",
            "SENT USING PAYTM U",
            "PAYMENT FROM PHONE",
            "Payment  from PhonePe",
            "NA",
            "...",
            "-",
        ] {
            assert!(boilerplate(r), "{r}");
        }
        for r in [
            "payment",
            "order",
            "payment from Asha",
            "sent",
            "cred bill",
            "naan",
            "money",
        ] {
            assert!(!boilerplate(r), "{r}");
        }
    }

    /// Made-up texts of every form, `bank|N or R|text`: R has a remark of the payer, N has none.
    const TEXTS: &str = include_str!("../tests/remarks.txt");

    /// What the rules asked before there was one way to read a remark.
    fn had_remark(text: &str) -> bool {
        let parts: Vec<&str> = text.split('-').collect();
        let r = parts.get(5..).unwrap_or_default().join("-");
        let r = r.trim();
        !(r.is_empty() || r.eq_ignore_ascii_case("no remark") || r.eq_ignore_ascii_case("upi"))
    }

    #[test]
    fn only_a_remark_of_the_payer_stops_a_rule_for_payments_with_no_note() {
        let mut n = 0;
        for l in TEXTS.lines().filter(|l| !l.is_empty()) {
            let p: Vec<&str> = l.splitn(3, '|').collect();
            let [bank, want, text] = p[..] else {
                panic!("{l}")
            };
            n += 1;
            let r = typed(bank, text);
            assert_eq!(want == "R", !r.is_empty(), "{l}: {r:?}");
            // A rule that fitted before still fits, or the payer wrote something.
            assert!(had_remark(text) || r.is_empty() || want == "R", "{l}");
            if !r.is_empty() {
                assert_eq!(note(bank, text), r, "{l}");
            }
        }
        assert!(n > 70);
        let t = |b, x| typed(b, x);
        assert_eq!(
            t("AXIS", "UPI/P2A/512345678901/ASHA NAIR/YESB/food bank"),
            "food bank"
        );
        assert_eq!(t("HDFC", "50100012345678-TPT-RENT DEC-RAVI K"), "RENT DEC");
        assert_eq!(
            t(
                "SBI",
                "TO TRANSFER-UPI/DR/412345678901/RAMESH K/SBIN/ramesh@oksbi/rent/dec--"
            ),
            "rent/dec"
        );
        assert_eq!(
            t(
                "ICICI",
                "UPI/612345678901/rent dec/asha@okaxis/AXIS BANK/ICIabc12"
            ),
            "rent dec"
        );
    }

    #[test]
    fn a_hyphen_in_the_upi_id_is_no_remark() {
        let up = |end: &str| format!("UPI-ASHA NAIR-asha-1@okaxis-SBIN0001234-612345678901{end}");
        assert_eq!(note("HDFC", &up("-UPI")), "");
        assert_eq!(note("HDFC", &up("")), "");
        assert_eq!(note("HDFC", &up("-PAYMENT FROM PHONE")), "");
        assert_eq!(note("HDFC", &up("-dinner - Goa")), "dinner - Goa");
        assert_eq!(note("HDFC", &up("-order 12345678")), "order 12345678");
        assert_eq!(
            note(
                "HDFC",
                "UPI-ANNE-MARIE D-anne@ybl-SBIN0001234-612345678901-UPI"
            ),
            ""
        );
    }

    #[test]
    fn the_upi_id_of_a_text() {
        let id = |t: &str| upi_id(t).unwrap_or_default();
        assert_eq!(
            id("UPI-ASHA NAIR-Asha-1@OKAXIS-SBIN0001234-612345678901-UPI"),
            "asha-1@okaxis"
        );
        assert_eq!(
            id("UPI- TRANSFER TO 40123456789 UPI/DR/412345678901/RAMESH K/SBIN/ramesh@oksbi/UPI"),
            "ramesh@oksbi"
        );
        assert_eq!(id("UPI-ASHA-******12@ybl-SBIN0001234-612345678901-UPI"), "");
        assert_eq!(id("SOME SHOP PUNE"), "");
        assert!(is_upi("unknown", "UPI/P2M/1/x") && is_upi("upi_lite", "x"));
        assert!(!is_upi("unknown", "CUPID STORES"));
    }

    #[test]
    fn remarks_of_other_texts_and_banks() {
        let none = [
            (
                "HDFC",
                "NEFT CR-UTIB0001234-ACME LTD-ASHA NAIR-AXISN12345678901 NETBANK",
            ),
            ("HDFC", "IMPS-612345678901-RAVI K-UTIB-XXXXXXX1234-NA"),
            ("ICICI", "UPI-612345678901-DEMO STORES"),
            (
                "ICICI",
                "UPI/ASHA NAIR/asha@okaxis/UPI/AXIS BANK/612345678901/abc12",
            ),
            (
                "SBI",
                "TO TRANSFER-UPI/DR/412345678901/RAMESH K/SBIN/ramesh@oksbi/UPI--",
            ),
            ("AXIS", "UPI/P2A/512345678901/ASHA NAIR/UPI/HDFC BANK LTD"),
            ("", "SOME SHOP PUNE"),
        ];
        for (b, t) in none {
            assert_eq!(note(b, t), "", "{t}");
        }
        let some = [
            ("HDFC", "IMPS-612345678901-RAVI K-UTIB-XXXXXXX1234-RENT DEC"),
            (
                "ICICI",
                "UPI/ASHA NAIR/asha@okaxis/RENT DEC/AXIS BANK/612345678901/abc12",
            ),
            (
                "SBI",
                "TO TRANSFER-UPI/DR/412345678901/RAMESH K/SBIN/ramesh@oksbi/RENT DEC--",
            ),
            (
                "AXIS",
                "UPI/P2A/512345678901/ASHA NAIR/RENT DEC/HDFC BANK LTD",
            ),
            (
                "AXIS",
                "UPI/P2M/512345678901/SWIGGY/YES BANK/RENT DEC//P2V/",
            ),
        ];
        for (b, t) in some {
            assert_eq!(note(b, t), "RENT DEC", "{t}");
        }
    }
}
