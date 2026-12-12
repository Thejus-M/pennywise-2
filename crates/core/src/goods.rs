//! Goods: the same item across bills ("TOMATO 1KG" and "Tomato 500 gm" are
//! both "tomato"), with a price per base unit (kg, l or each), so prices can
//! be compared over time and between shops. Port of the widget's txdb/goods.py.

use regex::Regex;
use std::sync::LazyLock;

static QUANTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b\d+(?:[.,]\d+)?\s*(?:kgs?|gms?|grams?|g|ml|ltrs?|litres?|l|pcs?|pc|pack|nos?)\b",
    )
    .expect("valid")
});
static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d+(?:[.,]\d+)*\b").expect("valid"));
static PUNCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\w\s]|_").expect("valid"));

/// The good a bill line is: lower case, without quantities, numbers or marks.
pub fn name_key(description: &str) -> String {
    let s = description.to_lowercase();
    let s = QUANTITY.replace_all(&s, " ");
    let s = NUMBER.replace_all(&s, " ");
    let s = PUNCT.replace_all(&s, " ");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn to_base(u: &str) -> Option<(&'static str, f64)> {
    match u {
        "g" | "gm" | "gms" | "gram" | "grams" => Some(("kg", 1000.0)),
        "ml" | "ltr" | "litre" | "liter" => Some(("l", 1000.0)),
        _ => None,
    }
}

fn alias(u: &str) -> &str {
    match u {
        "kgs" | "kilo" => "kg",
        "litres" | "liters" => "l",
        "pcs" | "pc" | "piece" | "pieces" | "nos" | "no" | "each" => "each",
        other => other,
    }
}

/// Price per base unit (paise) and that unit. The line amount over the
/// quantity is the true price; the printed rate is the fallback.
pub fn unit_price(
    amount_minor: Option<i64>,
    qty: Option<f64>,
    rate_minor: Option<i64>,
    unit: &str,
) -> (Option<i64>, String) {
    let u = unit.trim().to_lowercase();
    let u = u.trim_end_matches('.');
    if let (Some(q), Some(a)) = (qty.filter(|q| *q > 0.0), amount_minor)
        && !u.is_empty()
    {
        if let Some((base, f)) = to_base(u) {
            return (Some((a as f64 / (q / f)).round() as i64), base.to_string());
        }
        return (Some((a as f64 / q).round() as i64), alias(u).to_string());
    }
    let base = if u.is_empty() { "each" } else { alias(u) };
    (rate_minor, base.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_prices() {
        assert_eq!(name_key("TOMATO 1KG"), "tomato");
        assert_eq!(name_key("Tomato 500 gm"), "tomato");
        assert_eq!(
            unit_price(Some(3000), Some(500.0), None, "gm"),
            (Some(6000), "kg".into())
        );
        assert_eq!(
            unit_price(Some(9000), Some(3.0), None, "pcs"),
            (Some(3000), "each".into())
        );
        assert_eq!(
            unit_price(Some(9000), None, Some(4500), ""),
            (Some(4500), "each".into())
        );
    }
}
