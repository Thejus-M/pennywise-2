//! What a payment row shows: the counterparty's name and the payer's own
//! remark, read from the bank's narration. An exact port of the Omarchy
//! widget's `txdb/keys.py` (`parsed_counterparty`, `display_counterparty`,
//! `note`), the same rules as its `Model.js`. Names keep the bank's own case,
//! as the widget shows them. `tools/import/parity.py` checks this port
//! against the widget's own code on real rows.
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

/// Empty or boilerplate remarks, including ones the bank cut short ("NO RE").
pub fn boilerplate(note: &str) -> bool {
    let n = note.to_uppercase();
    matches!(n.as_str(), "" | "UPI" | "NO REMARK" | "NO REMARKS")
        || (n.chars().count() >= 2 && "NO REMARKS".starts_with(&n))
}

/// The widget's `note`.
pub fn note(bank: &str, text: &str) -> String {
    if let Some((_, r)) = parsed(bank, text) {
        return if boilerplate(&r) { String::new() } else { r };
    }
    let Some(last) = LONG_DIGITS.find_iter(text).last() else {
        return String::new();
    };
    let t = text[last.end()..]
        .trim_start_matches(|c: char| c == '-' || c.is_whitespace())
        .trim()
        .to_string();
    if matches!(
        t.to_uppercase().as_str(),
        "" | "UPI" | "NO REMARK" | "NO REMARKS"
    ) {
        String::new()
    } else {
        t
    }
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
}
