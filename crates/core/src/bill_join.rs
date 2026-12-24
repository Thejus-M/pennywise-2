//! Several screenshots of one order as one bill.
//!
//! One bill is the main one; the others are its pages. A page adds what the
//! main bill lacks: a header field it has no value for, and the lines it does
//! not have yet. The rules are those of the first Pennywise's `clubs.py`, with
//! one change: a line printed twice on a page counts twice, and only as many
//! copies as the main bill already has are left out.

use std::collections::HashSet;

/// The words of a name, to compare it: lower case, single spaces.
pub fn key(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A bill line as the join compares it (a tax line: its rate, and no amount).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Line {
    pub name: String,
    pub amount_minor: Option<i64>,
}

impl Line {
    pub fn new(name: &str, amount_minor: Option<i64>) -> Self {
        Self {
            name: key(name),
            amount_minor,
        }
    }
}

/// What a line of the page is to the main bill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// The bill has it already.
    Same,
    /// The bill lacks it.
    New,
    /// The amount is the same and the names look alike, but not alike enough:
    /// two readings of one line, or two things of one price.
    Unsure,
}

/// How alike two names are, 0 to 1 (pairs of letters they share).
fn alike(a: &str, b: &str) -> f64 {
    let pairs = |s: &str| -> Vec<(char, char)> {
        let c: Vec<char> = s.chars().filter(|c| c.is_alphanumeric()).collect();
        c.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let (pa, mut pb) = (pairs(a), pairs(b));
    let n = pa.len() + pb.len();
    if n == 0 {
        return f64::from(u8::from(a == b));
    }
    let both = pa
        .iter()
        .filter(|x| {
            pb.iter()
                .position(|y| y == *x)
                .map(|i| pb.remove(i))
                .is_some()
        })
        .count();
    2.0 * both as f64 / n as f64
}

/// Two readings of one name: the same letters in the same order, but for the
/// letters a photo mixes up (`l` and `i`, `rn` and `m`, a letter doubled) and
/// the spaces. Any other difference, however small, can be another thing of one
/// price (Salted and Unsalted, Cola and Cola Zero).
fn one_name(a: &str, b: &str) -> bool {
    let fold = |s: &str| -> String {
        let mut out = String::new();
        for w in s.split(|c: char| !c.is_alphanumeric()) {
            // A size or a part ("XL", "AAA", "XVIII") has no letter to spare.
            let short = w.chars().count() < 4 || w.chars().all(|c| "ivxlcdm".contains(c));
            if short || w.chars().any(|c| c.is_ascii_digit()) {
                out.push_str(w);
                continue;
            }
            let from = out.len();
            for c in w.replace("rn", "m").replace('l', "i").chars() {
                if out.len() == from || !out.ends_with(c) {
                    out.push(c);
                }
            }
        }
        out
    };
    let a = fold(a);
    !a.is_empty() && a == fold(b)
}

/// What each line of the page is to the main bill. A line printed twice counts twice.
pub fn compare(main: &[Line], page: &[Line]) -> Vec<Fit> {
    let mut left: Vec<Option<&Line>> = main.iter().map(Some).collect();
    let mut out = vec![Fit::New; page.len()];
    let mut pass = |fit: Fit, test: &dyn Fn(&Line, &Line) -> bool| {
        for (i, l) in page.iter().enumerate() {
            if out[i] != Fit::New {
                continue;
            }
            if let Some(m) = left.iter_mut().find(|m| m.is_some_and(|m| test(m, l))) {
                *m = None;
                out[i] = fit;
            }
        }
    };
    let price = |a: &Line, b: &Line| a.amount_minor.is_some() && a.amount_minor == b.amount_minor;
    pass(Fit::Same, &|a, b| a == b);
    pass(Fit::Same, &|a, b| price(a, b) && one_name(&a.name, &b.name));
    pass(Fit::Unsure, &|a, b| {
        price(a, b) && alike(&a.name, &b.name) >= 0.3
    });
    out
}

/// Which lines of the page (by position) the main bill does not have yet.
/// `same`: the names (by [`key`]) of unsure lines that are known to be on it.
/// `full`: its lines add up to its total, so an unsure line is one of them.
pub fn missing(main: &[Line], page: &[Line], same: &[String], full: bool) -> Vec<usize> {
    compare(main, page)
        .into_iter()
        .enumerate()
        .filter(|(i, f)| match f {
            Fit::Same => false,
            Fit::New => true,
            Fit::Unsure => !full && !same.contains(&page[*i].name),
        })
        .map(|(i, _)| i)
        .collect()
}

/// Bills added further apart than this are not two screenshots of one order.
pub const SUGGEST_SECONDS: i64 = 15 * 60;

/// What the "Same order?" question looks at on a bill.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    pub id: String,
    /// The bill's own date.
    pub day: Option<String>,
    /// The platform, else the shop; empty when neither was read.
    pub shop: String,
    pub order_id: Option<String>,
    pub has_total: bool,
    pub total_minor: Option<i64>,
    pub items: usize,
    /// The payment it is linked to.
    pub txn_id: Option<String>,
    /// The time printed on it.
    pub time: String,
    /// When it was added, in seconds. None: an import added it, so that says nothing.
    pub added: Option<i64>,
}

impl Seen {
    fn partial(&self) -> bool {
        !self.has_total || self.items == 0
    }
    /// Only a picture was read, no bill.
    fn blank(&self) -> bool {
        !self.has_total && self.items == 0
    }
    /// The main bill is the linked one, else the one with a total, else the one with more items.
    fn rank(&self) -> (bool, bool, usize) {
        (self.txn_id.is_some(), self.has_total, self.items)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    pub main: String,
    pub page: String,
    /// The same order number is on both (else: the same time, or added minutes apart).
    pub same_id: bool,
}

/// The two ids in one order, so a pair has one name.
pub fn pair_key(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.into(), b.into())
    } else {
        (b.into(), a.into())
    }
}

/// Pairs of bills that look like one order. `not_same`: pairs (by [`pair_key`])
/// the user said are not. Each bill is in one pair at most, the surest first.
pub fn suggest(bills: &[Seen], not_same: &HashSet<(String, String)>) -> Vec<Pair> {
    let mut found = Vec::new();
    for (i, a) in bills.iter().enumerate() {
        for b in &bills[i + 1..] {
            if a.txn_id.is_some() && b.txn_id.is_some() && a.txn_id != b.txn_id {
                continue;
            }
            let order = |s: &Seen| s.order_id.as_deref().map(key).filter(|k| !k.is_empty());
            let (oa, ob) = (order(a), order(b));
            let same_id = oa.is_some() && oa == ob;
            if !same_id {
                let (sa, sb) = (key(&a.shop), key(&b.shop));
                let same_shop = sa.is_empty() || sb.is_empty() || sa == sb;
                let near = (!key(&a.time).is_empty() && key(&a.time) == key(&b.time))
                    || a.added
                        .zip(b.added)
                        .is_some_and(|(x, y)| (x - y).abs() <= SUGGEST_SECONDS);
                // Two different order numbers are two orders.
                let other_order = oa.is_some() && ob.is_some();
                let same_day = a.day.is_some() && a.day == b.day;
                // A picture has no day of its own to compare.
                let picture = (a.blank() || b.blank()) && (a.day.is_none() || b.day.is_none());
                // One bill photographed twice, at any time.
                let twice = same_day
                    && !sa.is_empty()
                    && sa == sb
                    && a.total_minor.is_some()
                    && a.total_minor == b.total_minor;
                if other_order
                    || !(near || twice)
                    || !same_shop
                    || !(same_day || picture)
                    || !(a.partial() || b.partial() || twice)
                {
                    continue;
                }
            }
            if not_same.contains(&pair_key(&a.id, &b.id)) {
                continue;
            }
            let (main, page) = if a.rank() >= b.rank() { (a, b) } else { (b, a) };
            found.push(Pair {
                main: main.id.clone(),
                page: page.id.clone(),
                same_id,
            });
        }
    }
    // Two bills before a bill and a picture; a picture goes to the bill with a total.
    let of = |id: &str| bills.iter().find(|b| b.id == id);
    found.sort_by_key(|p| {
        (
            !p.same_id,
            of(&p.page).is_some_and(Seen::blank),
            !of(&p.main).is_some_and(|m| m.has_total),
        )
    });
    let mut used: HashSet<String> = HashSet::new();
    found.retain(|p| {
        if used.contains(&p.main) || used.contains(&p.page) {
            return false;
        }
        used.insert(p.main.clone());
        used.insert(p.page.clone());
        true
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(n: &str, a: i64) -> Line {
        Line::new(n, Some(a))
    }

    #[test]
    fn a_page_adds_only_the_lines_the_bill_lacks() {
        let main = [l("Rice  1kg", 6000), l("Soap", 4000)];
        let page = [
            l("rice 1KG", 6000),
            l("Soap", 4000),
            l("Soap", 4000),
            l("Tea", 9000),
            l("Rice 1kg", 7000),
        ];
        // The second soap is a second soap; the dearer rice is another line.
        assert_eq!(missing(&main, &page, &[], false), vec![2, 3, 4]);
        assert!(missing(&main, &main, &[], false).is_empty());
        assert_eq!(missing(&[], &main, &[], false), vec![0, 1]);
    }

    #[test]
    fn two_readings_of_one_line_are_not_two_items() {
        let fit = |a: &str, b: &str| compare(&[l(a, 100)], &[l(b, 100)])[0];
        for (a, b) in [
            ("Demo Toned Milk 1L", "Demo Tonned Milk 1L"),
            ("Demo Lemon", "Demo Iemon"),
            ("Demo Corn Flour", "DemoCom Flour"),
        ] {
            assert_eq!(fit(a, b), Fit::Same, "{a} / {b}");
        }
        for (a, b) in [
            ("Demo Wheat Bread", "DEMO WHEAT BREAD 400 g"),
            ("Demo Red Tomat0", "Demo Red Tomato"),
            ("Demo Butter Salted 100 g", "Demo Butter Unsalted 100 g"),
            ("Veg Roll", "Non Veg Roll"),
            ("Demo Cola", "Demo Cola Zero"),
            ("Paneer Roll", "Paneer Egg Roll"),
            ("Demo Coffee Gold", "Demo Coffee Cold"),
            ("Demo Shirt Male", "Demo Shirt Female"),
            ("Demo Butter", "Demo Batter"),
            ("Mango Juice", "Mangosteen Juice"),
            ("Demo Milk 500 ml", "Demo Milk"),
            ("Demo Tee XL", "Demo Tee XXL"),
            ("Demo Cells AA", "Demo Cells AAA"),
            ("Demo Novel Part I", "Demo Novel Part II"),
        ] {
            assert_eq!(fit(a, b), Fit::Unsure, "{a} / {b}");
        }
        // One price, maybe two things: never dropped without a look.
        assert_eq!(fit("Demo Chips Red", "Demo Chips Green"), Fit::Unsure);
        assert_eq!(fit("Demo Milk 500 ml", "Demo Milk 200 ml"), Fit::Unsure);
        assert_eq!(fit("Milk", "Milk Chocolate Bar"), Fit::Unsure);
        assert_eq!(fit("Demo Soap", "Rice"), Fit::New);
        // Another price is another line.
        assert_eq!(
            compare(&[l("Demo Soap", 1)], &[l("Demo Soap", 2)]),
            [Fit::New]
        );
        let (m, p) = ([l("Demo Chips Red", 100)], [l("Demo Chips Green", 100)]);
        assert_eq!(missing(&m, &p, &[], false), [0]);
        assert!(missing(&m, &p, &[key("Demo Chips Green")], false).is_empty());
        assert!(
            missing(&m, &p, &[], true).is_empty(),
            "the bill is complete"
        );
    }

    #[test]
    fn a_bill_photographed_twice_and_a_picture_are_asked_about() {
        let full = |id: &str, added: i64| Seen {
            id: id.into(),
            day: Some("2026-12-09".into()),
            shop: "Demo Mart".into(),
            has_total: true,
            total_minor: Some(5000),
            items: 2,
            added: Some(added),
            ..Seen::default()
        };
        let none = HashSet::new();
        assert_eq!(suggest(&[full("a", 0), full("b", 90_000)], &none).len(), 1);
        let other = Seen {
            total_minor: Some(5100),
            ..full("b", 10)
        };
        assert!(suggest(&[full("a", 0), other], &none).is_empty());
        let picture = |added| Seen {
            id: "p".into(),
            added: Some(added),
            ..Seen::default()
        };
        assert_eq!(suggest(&[picture(60), full("a", 0)], &none)[0].page, "p");
        assert!(suggest(&[picture(9_000), full("a", 0)], &none).is_empty());
        // The two halves of a bill are asked about before the picture beside them.
        let half = Seen {
            has_total: false,
            total_minor: None,
            ..full("b", 20)
        };
        let p = suggest(&[picture(60), half, full("a", 0)], &none);
        assert_eq!((p[0].main.as_str(), p[0].page.as_str()), ("a", "b"));
    }

    fn seen(id: &str, shop: &str, total: bool, items: usize) -> Seen {
        Seen {
            id: id.into(),
            day: Some("2026-12-01".into()),
            shop: shop.into(),
            has_total: total,
            items,
            added: Some(0),
            ..Seen::default()
        }
    }

    #[test]
    fn looks_like_one_order() {
        let none = HashSet::new();
        let a = seen("a", "Demo App", false, 4);
        let b = seen("b", "demo app", true, 0);
        let p = suggest(&[a.clone(), b.clone()], &none);
        assert_eq!(
            (p[0].main.as_str(), p[0].page.as_str(), p[0].same_id),
            ("b", "a", false)
        );
        // Never asked again after "not the same".
        assert!(
            suggest(
                &[a.clone(), b.clone()],
                &HashSet::from([pair_key("b", "a")])
            )
            .is_empty()
        );
        // Two whole bills, another shop, another day, too long apart, two order numbers.
        let no = |x: Seen, y: Seen| assert!(suggest(&[x, y], &none).is_empty());
        no(seen("a", "S", true, 2), seen("b", "S", true, 3));
        no(
            a.clone(),
            Seen {
                shop: "Other".into(),
                ..b.clone()
            },
        );
        no(
            a.clone(),
            Seen {
                day: Some("2026-12-02".into()),
                ..b.clone()
            },
        );
        no(
            a.clone(),
            Seen {
                added: Some(SUGGEST_SECONDS + 1),
                ..b.clone()
            },
        );
        // Imported bills were all added at once: only the printed time counts.
        let import = |s: &Seen, t: &str| Seen {
            added: None,
            time: t.into(),
            ..s.clone()
        };
        no(import(&a, ""), import(&b, ""));
        no(import(&a, "6:42 PM"), import(&b, "9:10 AM"));
        assert_eq!(
            suggest(&[import(&a, "6:42 PM"), import(&b, "6:42 pm")], &none).len(),
            1
        );
        no(
            Seen {
                order_id: Some("1".into()),
                ..a.clone()
            },
            Seen {
                order_id: Some("2".into()),
                ..b.clone()
            },
        );
        // No shop on one of them is still a match.
        assert_eq!(
            suggest(
                &[
                    a,
                    Seen {
                        shop: String::new(),
                        ..b
                    }
                ],
                &none
            )
            .len(),
            1
        );
    }

    #[test]
    fn the_same_order_number_comes_first_and_the_linked_bill_is_the_main_one() {
        let none = HashSet::new();
        let id = |s: Seen| Seen {
            order_id: Some("OD-1".into()),
            added: Some(9_999_999),
            ..s
        };
        let a = seen("a", "S", false, 2);
        let b = id(seen("b", "S", true, 5));
        let c = Seen {
            txn_id: Some("t".into()),
            added: Some(0),
            ..id(seen("c", "S", false, 0))
        };
        let p = suggest(&[a, b.clone(), c.clone()], &none);
        assert_eq!(p.len(), 1);
        assert_eq!(
            (p[0].main.as_str(), p[0].page.as_str(), p[0].same_id),
            ("c", "b", true)
        );
        // Two different payments are two orders.
        assert!(
            suggest(
                &[
                    Seen {
                        txn_id: Some("u".into()),
                        ..b
                    },
                    c
                ],
                &none
            )
            .is_empty()
        );
    }
}
