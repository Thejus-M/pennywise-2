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
    /// The account's bank ([`crate::display::bank_code`]): how its text is read.
    pub bank: &'a str,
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

/// A condition that a payment does not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Miss {
    Account,
    Direction,
    Amount,
    Rail,
    /// Saved before the rule was made to work on new payments only.
    Old,
    Day,
    /// It has a note of the user or a remark.
    Note,
    Payee,
    Text,
}

impl Miss {
    /// In the order they are looked at: the cheap ones first.
    const ALL: [Miss; 9] = [
        Miss::Account,
        Miss::Direction,
        Miss::Amount,
        Miss::Rail,
        Miss::Old,
        Miss::Day,
        Miss::Note,
        Miss::Payee,
        Miss::Text,
    ];
}

/// Any letter case; two spaces are one.
fn plain(s: &str) -> String {
    let lines = s
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
    lines.collect::<Vec<_>>().join("\n").to_lowercase()
}

/// A name with its dots as spaces and with no dots: "A.K. Rao" is "A K Rao" and "AK Rao".
fn dotless(s: &str) -> [String; 2] {
    [plain(&s.replace('.', " ")), plain(&s.replace('.', ""))]
}

fn has_name(names: &str, words: &[String]) -> bool {
    let hay = dotless(names);
    words.iter().any(|w| {
        let w = dotless(w);
        (0..2).any(|i| !w[i].is_empty() && hay[i].contains(&w[i]))
    })
}

fn has_text(text: &str, words: &[String]) -> bool {
    let hay = plain(text);
    words.iter().any(|w| hay.contains(&plain(w)))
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
        if c.payee_contains.iter().any(|w| dotless(w)[1].is_empty()) {
            return Err("A name to look for has only dots.");
        }
        if words.into_iter().any(|w| w.chars().count() > 60) {
            return Err("A word to look for is too long.");
        }
        Ok(())
    }

    /// Does a payment fit every condition?
    pub fn matches(&self, f: &Facts) -> bool {
        self.misses(f).next().is_none()
    }

    /// The conditions that a payment does not fit, worked out one by one.
    pub fn misses<'a>(&'a self, f: &'a Facts) -> impl Iterator<Item = Miss> + 'a {
        Miss::ALL.into_iter().filter(|m| self.fails(*m, f))
    }

    /// The one condition that keeps this rule off a payment, when it nearly fits. None when it
    /// fits, when more than one stops it, or when it is about something else: a rule on other
    /// names, or on the other direction, is near only when one of its words was found.
    pub fn near(&self, f: &Facts) -> Option<Miss> {
        let mut all = self.misses(f);
        let (one, more) = (all.next()?, all.next());
        if more.is_some() {
            return None;
        }
        let c = &self.cond;
        let word_found = (one != Miss::Payee && !c.payee_contains.is_empty())
            || (one != Miss::Text && !c.text_contains.is_empty());
        let close = matches!(one, Miss::Amount | Miss::Old | Miss::Day | Miss::Note);
        (close || word_found).then_some(one)
    }

    fn fails(&self, m: Miss, f: &Facts) -> bool {
        let c = &self.cond;
        let size = f.amount_minor.abs();
        match m {
            Miss::Account => {
                !c.account_ids.is_empty() && !c.account_ids.iter().any(|a| a == f.account_id)
            }
            Miss::Direction => match c.direction.as_deref() {
                Some("in") => f.amount_minor <= 0,
                Some("out") => f.amount_minor >= 0,
                _ => false,
            },
            Miss::Amount => {
                c.amount_min.is_some_and(|m| size < m) || c.amount_max.is_some_and(|m| size > m)
            }
            Miss::Rail => {
                !c.rails.is_empty() && !c.rails.iter().any(|r| r.eq_ignore_ascii_case(f.rail))
            }
            Miss::Old => c.added_after.as_deref().is_some_and(|t| f.added_at < t),
            Miss::Day => {
                c.day_from.as_deref().is_some_and(|d| f.date < d)
                    || c.day_to.as_deref().is_some_and(|d| f.date > d)
            }
            Miss::Note => {
                c.no_note
                    && (!f.note.trim().is_empty()
                        || !crate::display::typed(f.bank, f.text).is_empty())
            }
            Miss::Payee => !c.payee_contains.is_empty() && !has_name(f.payee, &c.payee_contains),
            Miss::Text => !c.text_contains.is_empty() && !has_text(f.text, &c.text_contains),
        }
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
            bank: "SBI",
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
        f.bank = "HDFC";
        f.text = "UPI-RAVI-r@okhdfc-HDFC0001-412345678901-UPI";
        assert!(r.matches(&f));
        f.note = "dinner";
        assert!(!r.matches(&f));
        f.note = "";
        f.text = "UPI-RAVI-r@okhdfc-HDFC0001-412345678901-DINNER";
        assert!(!r.matches(&f));
        f.text = "UPI-RAVI-r@okhdfc-HDFC0001-412345678901-NO REMARK";
        assert!(r.matches(&f));
        // A hyphen in the UPI id, and what an app writes by itself.
        f.text = "UPI-RAVI-ravi-1@okhdfc-HDFC0001234-412345678901-UPI";
        assert!(r.matches(&f));
        f.text = "UPI-RAVI-r@okhdfc-HDFC0001234-412345678901-SENT USING PAYTM U";
        assert!(r.matches(&f));
    }

    #[test]
    fn a_name_ignores_case_spaces_and_dots() {
        let r = |w: &str| {
            rule(Cond {
                payee_contains: vec![w.into()],
                ..Cond::default()
            })
        };
        let mut f = facts();
        f.payee = "Dr.Asha  K. Nair";
        for w in ["dr asha", "DR. ASHA", "asha k nair", "Asha K.  Nair"] {
            assert!(r(w).matches(&f), "{w}");
        }
        f.payee = "A.K. Rao";
        assert!(r("ak rao").matches(&f) && r("a k rao").matches(&f));
        assert!(!r("ravi").matches(&f));
        // Only dots would find every name.
        assert!(!r(".").matches(&f));
        assert!(r(".").check().is_err());
    }

    #[test]
    fn near_names_the_one_condition_that_stops_a_rule() {
        let near = |c: Cond, f: &Facts| rule(c).near(f);
        // Account wide, money in, no note: only the note stops it.
        let wide = Cond {
            account_ids: vec!["sbi".into()],
            direction: Some("in".into()),
            no_note: true,
            ..Cond::default()
        };
        let mut f = facts();
        f.note = "dinner";
        assert_eq!(near(wide.clone(), &f), Some(Miss::Note));
        // Two reasons, or another account: not near.
        f.amount_minor = -1;
        assert_eq!(near(wide.clone(), &f), None);
        f = facts();
        f.text = "NO REMARK";
        assert_eq!(near(wide.clone(), &f), None); // fits
        f.account_id = "hdfc";
        assert_eq!(near(wide, &f), None);
        // Other words: every payment misses those.
        let word = |p: &str, t: &str| Cond {
            direction: Some("in".into()),
            payee_contains: vec![p.into()],
            text_contains: vec![t.into()],
            ..Cond::default()
        };
        assert_eq!(near(word("ravi", "rent"), &facts()), Some(Miss::Text));
        assert_eq!(near(word("asha", "rent"), &facts()), None);
        let mut only = word("asha", "");
        only.text_contains.clear();
        assert_eq!(near(only, &facts()), None);
        let mut out = word("ravi", "gift");
        out.direction = Some("out".into());
        assert_eq!(near(out, &facts()), Some(Miss::Direction));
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
