//! "Received it?" for things bought online.
//!
//! A purchase from a shop that ships, or one whose bill is an order to be
//! delivered, waits for its delivery: until the date the bill prints, else a
//! week. This is only the guess and the date; the user's answer is stored
//! apart and wins. The rules are those of the first Pennywise's `received.py`.

use crate::calendar::Date;
use regex::Regex;
use std::sync::LazyLock;

/// How long to wait when the bill prints no date.
pub const DEFAULT_DAYS: i64 = 7;
/// Only purchases this new are guessed, so old history never fills the list.
pub const GUESS_DAYS: i64 = 30;
/// "Not yet" asks again after this many days.
pub const SNOOZE_DAYS: i64 = 2;

fn re(p: &str) -> Regex {
    Regex::new(p).expect("valid")
}

/// Shops that deliver days later (the bank's text, the bill's shop or platform).
static SHIPS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(amazon|amzn|flipkart|myntra|meesho|ajio|nykaa|tata ?cliq|croma|decathlon|firstcry|lenskart|pepperfry|urban ?ladder|snapdeal|shopsy|jiomart|reliance ?digital|vijay ?sales|boat ?lifestyle|mamaearth|purplle|bewakoof|souled ?store|limeroad|ikea|apple ?india|samsung ?shop|oneplus|xiaomi|mi ?store|noise|ebay|aliexpress|etsy|temu|shein)\b",
    )
});
/// Not goods: top-ups, bill payments, a shop card's own bill, video, groceries.
static NOT_GOODS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)amazon ?pay in (utility|grocery|recharge|bill)|amazon ?pay credit|amazonpayc|credit ?car|prime ?video|amazon ?prime|amazon ?web ?services|\baws\b|fresh|grocery|recharge|wallet|bill ?pay|bbps",
    )
});
/// Apps that deliver the same day: nothing to wait for.
static SAME_DAY: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(swiggy|zomato|zepto|blinkit|instamart|bigbasket|dunzo|eatsure|magicpin|uber|ola|rapido|bookmyshow|irctc|makemytrip|redbus)\b",
    )
});
/// A bill line that only a shipped order has (food apps say "delivery fee").
static SHIPPING: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(shipping|courier)\b"));

/// What a bill says about its delivery.
#[derive(Debug, Clone, Default)]
pub struct Bill {
    pub merchant: String,
    pub platform: String,
    pub has_order_id: bool,
    pub delivery_on: Option<Date>,
    pub fee_labels: Vec<String>,
}

impl Bill {
    fn shop(&self) -> String {
        format!("{} {}", self.platform, self.merchant)
    }

    /// An online order to be delivered. Never one from a same-day app.
    pub fn is_order(&self) -> bool {
        let shop = self.shop();
        !SAME_DAY.is_match(&shop)
            && (self.delivery_on.is_some()
                || self.fee_labels.iter().any(|l| SHIPPING.is_match(l))
                || SHIPS.is_match(&shop)
                || (self.has_order_id && !self.platform.trim().is_empty()))
    }
}

/// Does this payment wait for a delivery? The bill's own evidence wins over
/// the bank's text ("AMAZON PAY IN GROCERY" for a shipped order).
pub fn looks_online(bank_text: &str, bill: Option<&Bill>) -> bool {
    let shop = bill.map(Bill::shop).unwrap_or_default();
    if SAME_DAY.is_match(bank_text) || SAME_DAY.is_match(&shop) {
        return false;
    }
    bill.is_some_and(Bill::is_order)
        || (SHIPS.is_match(bank_text) && !NOT_GOODS.is_match(bank_text))
}

/// When to ask "Received it?": the date set by hand, else the bill's delivery
/// date, else a week after the purchase. "Not yet" can only move it later.
pub fn due_on(
    bought: Date,
    on_bill: Option<Date>,
    by_hand: Option<Date>,
    snooze_until: Option<Date>,
) -> Date {
    let due = by_hand
        .or(on_bill)
        .or_else(|| bought.add_days(DEFAULT_DAYS))
        .unwrap_or(bought);
    snooze_until.map_or(due, |s| s.max(due))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    #[test]
    fn the_guess_from_the_banks_words() {
        assert!(looks_online("UPI/DR/1/AMAZON INDIA/x", None));
        assert!(looks_online("FLIPKART INTERNET", None));
        for t in [
            "AMAZON PAY IN GROCERY",
            "AMAZON PRIME",
            "ZOMATO",
            "DEMO KIRANA",
            "UBER INDIA",
            "AMAZON PAY CREDIT CARD",
        ] {
            assert!(!looks_online(t, None), "{t}");
        }
    }

    #[test]
    fn the_guess_from_the_bill() {
        let b = Bill {
            merchant: "Demo Shop".into(),
            ..Bill::default()
        };
        assert!(!b.is_order());
        assert!(
            Bill {
                delivery_on: Some(d("2026-12-03")),
                ..b.clone()
            }
            .is_order()
        );
        assert!(
            Bill {
                fee_labels: vec!["Shipping fee".into()],
                ..b.clone()
            }
            .is_order()
        );
        assert!(
            !Bill {
                fee_labels: vec!["Delivery fee".into()],
                ..b.clone()
            }
            .is_order()
        );
        assert!(
            !Bill {
                has_order_id: true,
                ..b.clone()
            }
            .is_order()
        );
        let app = Bill {
            has_order_id: true,
            platform: "Demo App".into(),
            ..b
        };
        assert!(app.is_order());
        assert!(looks_online("AMAZON PAY IN GROCERY", Some(&app)));
        let food = Bill {
            platform: "Swiggy".into(),
            delivery_on: Some(d("2026-12-03")),
            ..app
        };
        assert!(!food.is_order());
        assert!(!looks_online("SOME SHOP", Some(&food)));
    }

    #[test]
    fn the_date_to_ask_on() {
        let day = d("2026-12-01");
        assert_eq!(due_on(day, None, None, None), d("2026-12-08"));
        assert_eq!(
            due_on(day, Some(d("2026-12-03")), None, None),
            d("2026-12-03")
        );
        assert_eq!(
            due_on(day, Some(d("2026-12-03")), Some(d("2026-12-05")), None),
            d("2026-12-05")
        );
        assert_eq!(
            due_on(day, None, None, Some(d("2026-12-10"))),
            d("2026-12-10")
        );
        // An old "not yet" never brings the date nearer.
        assert_eq!(
            due_on(day, None, None, Some(d("2026-12-02"))),
            d("2026-12-08")
        );
    }
}
