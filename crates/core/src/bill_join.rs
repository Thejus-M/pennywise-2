//! Several screenshots of one order as one bill.
//!
//! One bill is the main one; the others are its pages. A page adds what the
//! main bill lacks: a header field it has no value for, and the lines it does
//! not have yet. The rules are those of the first Pennywise's `clubs.py`, with
//! one change: a line printed twice on a page counts twice, and only as many
//! copies as the main bill already has are left out.

use std::collections::{HashMap, HashSet};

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

/// Which lines of the page (by position) the main bill does not have yet.
pub fn missing(main: &[Line], page: &[Line]) -> Vec<usize> {
    let mut have: HashMap<&Line, usize> = HashMap::new();
    for l in main {
        *have.entry(l).or_default() += 1;
    }
    page.iter()
        .enumerate()
        .filter(|(_, l)| match have.get_mut(l) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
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
                if other_order
                    || !near
                    || !same_shop
                    || a.day.is_none()
                    || a.day != b.day
                    || !(a.partial() || b.partial())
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
    found.sort_by_key(|p| !p.same_id);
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
        assert_eq!(missing(&main, &page), vec![2, 3, 4]);
        assert!(missing(&main, &main).is_empty());
        assert_eq!(missing(&[], &main), vec![0, 1]);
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
