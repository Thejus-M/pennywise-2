//! The user's own rules: "when a payment looks like this, do that".
//!
//! A rule has conditions (all must hold; each is optional) and actions. This module is pure:
//! it checks a rule's shape and tells whether a payment's facts match. The store loads the
//! rules, orders them, and applies the actions. A rule never changes an amount.

use serde::{Deserialize, Serialize};

/// What a payment looks like to a rule.
#[derive(Debug, Clone, Default)]
pub struct Facts<'a> {
    pub account_id: &'a str,
    /// Signed: money in is positive.
    pub amount_minor: i64,
    /// The narration as the bank wrote it.
    pub text: &'a str,
    /// Every name the payee has, one on each line: the one on the screen, the user's, the narration's.
    pub payee: &'a str,
    /// upi, neft, imps, card_pos, atm, cheque, ...
    pub rail: &'a str,
    /// `YYYY-MM-DD`.
    pub date: &'a str,
    /// When Pennywise first saved the payment (`YYYY-MM-DDTHH:MM:SS…Z`); empty when unknown.
    pub added_at: &'a str,
    /// The note the user wrote on the payment (empty when none).
    pub note: &'a str,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cond {
    pub account_ids: Vec<String>,
    /// `"in"` or `"out"`.
    pub direction: Option<String>,
    /// Any of these words in the payee's name (case ignored).
    pub payee_contains: Vec<String>,
    /// Any of these words in the narration (case ignored).
    pub text_contains: Vec<String>,
    /// Smallest and largest size in paise (sign ignored).
    pub amount_min: Option<i64>,
    pub amount_max: Option<i64>,
    pub rails: Vec<String>,
    pub day_from: Option<String>,
    pub day_to: Option<String>,
    /// Only payments Pennywise saved after this moment ("from now on"). Set by the server.
    pub added_after: Option<String>,
    /// Only payments with no note of the user and no remark in the bank text.
    pub no_note: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Act {
    pub category_id: Option<String>,
    pub trip_id: Option<String>,
    pub flow: Option<String>,
    pub income_source_id: Option<String>,
    /// Skip the review queue.
    pub reviewed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub cond: Cond,
    pub act: Act,
}

impl Cond {
    /// No condition at all would match every payment.
    pub fn is_empty(&self) -> bool {
        *self == Cond::default()
    }
}

impl Act {
    pub fn is_empty(&self) -> bool {
        *self == Act::default()
    }
}

/// The bank text carries a remark the payer typed. HDFC UPI text is
/// `UPI-<name>-<vpa>-<ifsc>-<ref>-<remark>`; "NO REMARK" and "UPI" mean none.
pub fn has_remark(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    if parts.len() <= 5 {
        return false;
    }
    let r = parts[5..].join("-");
    let r = r.trim();
    !(r.is_empty() || r.eq_ignore_ascii_case("no remark") || r.eq_ignore_ascii_case("upi"))
}

fn day_ok(s: &Option<String>) -> bool {
    s.as_deref()
        .is_none_or(|d| crate::calendar::Date::parse(d).is_some())
}

impl Rule {
    /// Why this rule cannot be saved, in plain words.
    pub fn check(&self) -> Result<(), &'static str> {
        let (c, a) = (&self.cond, &self.act);
        if c.is_empty() {
            return Err("Add at least one condition, or the rule would match every payment.");
        }
        if a.is_empty() {
            return Err("Choose what the rule does.");
        }
        if !matches!(c.direction.as_deref(), None | Some("in" | "out")) {
            return Err("Direction is money in or money out.");
        }
        if let (Some(lo), Some(hi)) = (c.amount_min, c.amount_max)
            && lo > hi
        {
            return Err("The smallest amount is above the largest.");
        }
        if c.amount_min.is_some_and(|v| v < 0) || c.amount_max.is_some_and(|v| v < 0) {
            return Err("Amounts are not negative; use money in or out.");
        }
        if !day_ok(&c.day_from) || !day_ok(&c.day_to) {
            return Err("Dates are written YYYY-MM-DD.");
        }
        if let (Some(a), Some(b)) = (&c.day_from, &c.day_to)
            && a > b
        {
            return Err("The first date is after the last.");
        }
        let words = c.payee_contains.iter().chain(&c.text_contains);
        if words.clone().any(|w| w.trim().is_empty()) {
            return Err("A word to look for is empty.");
        }
        if words.into_iter().any(|w| w.chars().count() > 60) {
            return Err("A word to look for is too long.");
        }
        Ok(())
    }

    /// Does a payment fit every condition?
    pub fn matches(&self, f: &Facts) -> bool {
        let c = &self.cond;
        if !c.account_ids.is_empty() && !c.account_ids.iter().any(|a| a == f.account_id) {
            return false;
        }
        match c.direction.as_deref() {
            Some("in") if f.amount_minor <= 0 => return false,
            Some("out") if f.amount_minor >= 0 => return false,
            _ => {}
        }
        let size = f.amount_minor.abs();
        if c.amount_min.is_some_and(|m| size < m) || c.amount_max.is_some_and(|m| size > m) {
            return false;
        }
        // Any letter case; two spaces are one.
        let plain = |s: &str| {
            let lines = s
                .lines()
                .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
            lines.collect::<Vec<_>>().join("\n").to_lowercase()
        };
        let has = |hay: &str, words: &[String]| {
            if words.is_empty() {
                return true;
            }
            let hay = plain(hay);
            words.iter().any(|w| hay.contains(&plain(w.trim())))
        };
        if !has(f.payee, &c.payee_contains) || !has(f.text, &c.text_contains) {
            return false;
        }
        if !c.rails.is_empty() && !c.rails.iter().any(|r| r.eq_ignore_ascii_case(f.rail)) {
            return false;
        }
        if c.no_note && (!f.note.trim().is_empty() || has_remark(f.text)) {
            return false;
        }
        if c.added_after.as_deref().is_some_and(|t| f.added_at < t) {
            return false;
        }
        if c.day_from.as_deref().is_some_and(|d| f.date < d)
            || c.day_to.as_deref().is_some_and(|d| f.date > d)
        {
            return false;
        }
        true
    }
}

/// What the user's rules (in their order) do to a payment, and the place of the rule that decides.
/// The first rule that says what the payment is (a category, a kind, an income source) ends the search.
/// A rule above it that only adds a trip or marks it as reviewed does so and stops nothing.
pub fn decide<'r>(rules: impl IntoIterator<Item = &'r Rule>, f: &Facts) -> Option<(usize, Act)> {
    let mut out: Option<(usize, Act)> = None;
    for (i, r) in rules.into_iter().enumerate().filter(|(_, r)| r.matches(f)) {
        let ends =
            r.act.category_id.is_some() || r.act.flow.is_some() || r.act.income_source_id.is_some();
        let (first, act) = out.take().unwrap_or_default();
        let had = !act.is_empty();
        out = Some((
            if ends || !had { i } else { first },
            Act {
                trip_id: act.trip_id.or_else(|| r.act.trip_id.clone()),
                reviewed: act.reviewed || r.act.reviewed,
                ..r.act.clone()
            },
        ));
        if ends {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts<'a>() -> Facts<'a> {
        Facts {
            account_id: "sbi",
            amount_minor: 50_000,
            text: "UPI/CR/123/RAVI KUMAR/YESB/ravi@ybl/gift",
            payee: "Ravi Kumar",
            rail: "upi",
            date: "2026-12-10",
            added_at: "2026-12-11T00:00:00Z",
            note: "",
        }
    }

    fn rule(cond: Cond) -> Rule {
        Rule {
            cond,
            act: Act {
                category_id: Some("c".into()),
                ..Act::default()
            },
        }
    }

    #[test]
    fn all_conditions_must_hold() {
        let r = rule(Cond {
            account_ids: vec!["sbi".into()],
            direction: Some("in".into()),
            payee_contains: vec!["ravi".into()],
            ..Cond::default()
        });
        assert!(r.matches(&facts()));
        let mut f = facts();
        f.account_id = "hdfc";
        assert!(!r.matches(&f));
        let mut f = facts();
        f.amount_minor = -50_000;
        assert!(!r.matches(&f));
        let mut f = facts();
        f.payee = "Asha";
        assert!(!r.matches(&f));
    }

    #[test]
    fn size_ignores_sign_and_words_are_any_of() {
        let r = rule(Cond {
            amount_min: Some(10_000),
            amount_max: Some(60_000),
            text_contains: vec!["salary".into(), "GIFT".into()],
            ..Cond::default()
        });
        assert!(r.matches(&facts()));
        let mut f = facts();
        f.amount_minor = -50_000;
        assert!(r.matches(&f));
        f.amount_minor = 70_000;
        assert!(!r.matches(&f));
    }

    #[test]
    fn rails_and_days() {
        let r = rule(Cond {
            rails: vec!["UPI".into()],
            day_from: Some("2026-12-01".into()),
            day_to: Some("2026-12-10".into()),
            ..Cond::default()
        });
        assert!(r.matches(&facts()));
        let mut f = facts();
        f.date = "2026-12-11";
        assert!(!r.matches(&f));
        f.date = "2026-12-05";
        f.rail = "neft";
        assert!(!r.matches(&f));
    }

    #[test]
    fn no_note_skips_a_note_or_a_remark() {
        let r = rule(Cond {
            no_note: true,
            ..Cond::default()
        });
        let mut f = facts();
        assert!(r.matches(&f));
        f.note = "dinner";
        assert!(!r.matches(&f));
        f.note = "";
        f.text = "UPI-RAVI-r@okhdfc-HDFC0001-4123-DINNER";
        assert!(!r.matches(&f));
        f.text = "UPI-RAVI-r@okhdfc-HDFC0001-4123-NO REMARK";
        assert!(r.matches(&f));
    }

    #[test]
    fn from_now_on_skips_payments_saved_before() {
        let r = rule(Cond {
            direction: Some("in".into()),
            added_after: Some("2026-12-12T00:00:00Z".into()),
            ..Cond::default()
        });
        assert!(!r.matches(&facts()));
        let mut f = facts();
        f.added_at = "2026-12-13T00:00:00Z";
        assert!(r.matches(&f));
    }

    #[test]
    fn first_rule_in_order_wins() {
        let mut a = rule(Cond {
            direction: Some("in".into()),
            ..Cond::default()
        });
        let mut b = a.clone();
        b.act.category_id = Some("other".into());
        let (i, act) = decide(&[a.clone(), b.clone()], &facts()).unwrap();
        assert_eq!((i, act.category_id.as_deref()), (0, Some("c")));
        // A rule above that only adds a trip does so, and the next one still gives the category.
        a.act = Act {
            trip_id: Some("t".into()),
            ..Act::default()
        };
        b.act.reviewed = true;
        let (i, act) = decide(&[a, b], &facts()).unwrap();
        assert_eq!(i, 1);
        assert_eq!(act.trip_id.as_deref(), Some("t"));
        assert_eq!(act.category_id.as_deref(), Some("other"));
        assert!(act.reviewed);
    }

    #[test]
    fn a_rule_must_say_when_and_what() {
        assert!(Rule::default().check().is_err());
        let when_only = Rule {
            cond: Cond {
                direction: Some("in".into()),
                ..Cond::default()
            },
            act: Act::default(),
        };
        assert!(when_only.check().is_err());
        assert!(
            rule(Cond {
                direction: Some("in".into()),
                ..Cond::default()
            })
            .check()
            .is_ok()
        );
        assert!(
            rule(Cond {
                direction: Some("sideways".into()),
                ..Cond::default()
            })
            .check()
            .is_err()
        );
        assert!(
            rule(Cond {
                amount_min: Some(9),
                amount_max: Some(3),
                ..Cond::default()
            })
            .check()
            .is_err()
        );
        assert!(
            rule(Cond {
                day_from: Some("soon".into()),
                ..Cond::default()
            })
            .check()
            .is_err()
        );
        assert!(
            rule(Cond {
                text_contains: vec![" ".into()],
                ..Cond::default()
            })
            .check()
            .is_err()
        );
    }
}
