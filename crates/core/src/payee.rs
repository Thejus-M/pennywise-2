//! Payees from bank narrations (build step 8, `docs/FEATURES.md`).
//!
//! [`parse`] turns a narration into a payee key and a display name: the
//! UPI name or the merchant, never the UPI id (the id changes between apps
//! and is personal data). Two narrations with the same key are the same payee.
//!
//! Supported shapes (SBI and most Indian banks):
//! - `TO TRANSFER-UPI/DR/412345678901/RAMESH K/SBIN/ramesh@oksbi/UPI--`
//! - `UPI/CR/412345678901/ACME LTD/HDFC/acme@hdfcbank/salary`
//! - `BY TRANSFER-NEFT*HDFC0000123*N123456789*ACME LTD--`
//! - `IMPS/P2A/412345678901/RAVI KUMAR/...`
//! - anything else: its first merchant words (`SWIGGY BANGALORE` -> `SWIGGY`).

use crate::matcher::text_key;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payee {
    /// Upper case words, at most three: what identifies the payee.
    pub key: String,
    /// The same words in title case, for the screen.
    pub name: String,
}

/// Words that never name a payee.
const NOISE: &[&str] = &[
    "TO",
    "BY",
    "TRANSFER",
    "UPI",
    "DR",
    "CR",
    "NEFT",
    "IMPS",
    "RTGS",
    "P2A",
    "P2M",
    "P2P",
    "MMT",
    "INB",
    "ACH",
    "ACHDR",
    "ACHCR",
    "DEBIT",
    "CREDIT",
    "PAYMENT",
    "POS",
    "ECOM",
    "ONLINE",
    "REF",
    "NO",
    "THE",
    "FOR",
    "OF",
    "FROM",
    "VIA",
    "AND",
    "SBIN",
    "HDFC",
    "ICIC",
    "UTIB",
    "KKBK",
    "YESB",
    "PYTM",
    "BARB",
    "PUNB",
    "CNRB",
    "IDIB",
    "UBIN",
    "IBKL",
    "INDB",
    "FDRL",
    "AIRP",
    "SENT",
    "RECEIVED",
    "COLLECT",
    "REQUEST",
    "TXN",
    "TRF",
    "RS",
    "INR",
    "REFUND",
    "RFND",
    "REV",
    "REVERSAL",
    "REVERSED",
    "CHARGEBACK",
];

fn title(word: &str) -> String {
    let mut c = word.chars();
    match c.next() {
        Some(f) => f
            .to_uppercase()
            .chain(c.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

/// Merchant words: letters (a word with digits is a reference or an id).
fn good(w: &str) -> bool {
    w.len() >= 2 && w.chars().all(|c| c.is_alphabetic() || c == '&') && !NOISE.contains(&w)
}

fn from_words<'a>(words: impl Iterator<Item = &'a str>) -> Option<Payee> {
    let w: Vec<&str> = words.filter(|w| good(w)).take(3).collect();
    if w.is_empty() {
        return None;
    }
    Some(Payee {
        key: w.join(" "),
        name: w.iter().map(|w| title(w)).collect::<Vec<_>>().join(" "),
    })
}

/// The payee of a narration, if one can be read.
pub fn parse(text: &str) -> Option<Payee> {
    let up = text.to_uppercase();
    // Fields split by '/', '*' or '-': UPI and IMPS keep the name after the
    // reference number; NEFT keeps it after the IFSC and the UTR.
    let fields: Vec<&str> = up
        .split(['/', '*'])
        .map(|f| f.trim().trim_end_matches('-').trim())
        .collect();
    let at = |name: &str| fields.iter().position(|f| f.ends_with(name));
    if let Some(i) = at("UPI").or_else(|| at("IMPS")) {
        // UPI/DR/<ref>/<name>/...: the first field after a digit reference.
        if let Some(name) = fields[i + 1..]
            .iter()
            .skip_while(|f| !f.chars().any(|c| c.is_ascii_digit()))
            .nth(1)
        {
            // Only a UPI id, no name: no payee (the rest of the line would
            // give a made-up one from the bank code and the other UPI id).
            if name.contains('@') {
                return None;
            }
            let k = text_key(name);
            if let Some(p) = from_words(k.split(' ')) {
                return Some(p);
            }
        }
    }
    if let Some(i) = at("NEFT").or_else(|| at("RTGS")) {
        // NEFT*<ifsc>*<utr>*<name>
        if let Some(name) = fields.get(i + 3) {
            let k = text_key(name);
            if let Some(p) = from_words(k.split(' ')) {
                return Some(p);
            }
        }
    }
    let k = text_key(&up);
    from_words(k.split(' '))
}

// ------------------------------------------------------------ built-in rules

const IN_TOML: &str = include_str!("../../../rules/payees/IN.toml");

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    #[serde(rename = "match")]
    pub pattern: String,
    pub dir: String,
    pub category: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub version: u32,
    pub rule: Vec<Rule>,
}

static RULES: std::sync::LazyLock<Rules> = std::sync::LazyLock::new(|| {
    toml::from_str(IN_TOML).expect("rules/payees/IN.toml is checked by tests")
});

/// Pennywise's own rule for a narration: the category key of the first rule
/// whose words appear in it, for a payment of this sign.
pub fn builtin(text: &str, amount: i64) -> Option<&'static str> {
    let key = format!(" {} ", text_key(text));
    RULES
        .rule
        .iter()
        .find(|r| {
            let dir_ok = match r.dir.as_str() {
                "in" => amount > 0,
                "out" => amount < 0,
                _ => true,
            };
            dir_ok && key.contains(&format!(" {} ", r.pattern))
        })
        .map(|r| r.category.as_str())
}

pub fn rules() -> &'static Rules {
    &RULES
}

#[cfg(test)]
#[allow(clippy::inconsistent_digit_grouping)] // amounts are written as rupees_paise
mod tests {
    use super::*;

    fn key(t: &str) -> Option<String> {
        parse(t).map(|p| p.key)
    }

    #[test]
    fn upi_name_not_id() {
        let p = parse("TO TRANSFER-UPI/DR/412345678901/RAMESH KIRANA/SBIN/rameshk@oksbi/UPI--")
            .unwrap();
        assert_eq!(p.key, "RAMESH KIRANA");
        assert_eq!(p.name, "Ramesh Kirana");
        assert_eq!(
            key("UPI/CR/412345678901/ACME LTD/HDFC/acme@hdfcbank/salary").as_deref(),
            Some("ACME LTD")
        );
        // The same payee from another app and another reference.
        assert_eq!(
            key("UPI/DR/998877665544/RAMESH KIRANA/YESB/ramesh@ybl/x").as_deref(),
            Some("RAMESH KIRANA")
        );
    }

    #[test]
    fn builtin_rules() {
        assert_eq!(
            builtin("UPI/DR/1234/SWIGGY/x", -412_00),
            Some("food_out.delivery")
        );
        assert_eq!(builtin("SWIGGY INSTAMART", -412_00), Some("groceries"));
        assert_eq!(
            builtin("NEFT SALARY ACME", 65_000_00),
            Some("salary.monthly")
        );
        // Direction matters: money out named SALARY is not salary.
        assert_eq!(builtin("SALARY ADVANCE REPAY", -1_000_00), None);
        // Whole words only: OLA is not in COLA.
        assert_eq!(builtin("COCA COLA", -50_00), None);
        assert!(
            rules()
                .rule
                .iter()
                .all(|r| matches!(r.dir.as_str(), "in" | "out" | "any"))
        );
    }

    #[test]
    fn neft_imps_and_plain() {
        assert_eq!(
            key("BY TRANSFER-NEFT*HDFC0000123*N123456789*ACME TECH PVT LTD--").as_deref(),
            Some("ACME TECH PVT")
        );
        assert_eq!(
            key("IMPS/P2A/412345678901/RAVI KUMAR/SBIN").as_deref(),
            Some("RAVI KUMAR")
        );
        assert_eq!(key("SWIGGY").as_deref(), Some("SWIGGY"));
        assert_eq!(key("ATM WDL SBI MG ROAD").as_deref(), Some("ATM WDL SBI"));
        assert_eq!(
            key("UPI- TRANSFER TO 401 UPI/DR/412345678901/9876543210@ybl/SBIN/demo@ybl/"),
            None
        );
        assert_eq!(key("UPI/AMAZON PAY/x").as_deref(), Some("AMAZON PAY"));
        assert_eq!(key("12345 6789"), None);
        // A refund names the merchant it came from.
        assert_eq!(key("UPI REFUND AMAZON PAY").as_deref(), Some("AMAZON PAY"));
    }
}
