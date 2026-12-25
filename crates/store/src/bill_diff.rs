//! What an edit of a bill changed, element by element: shop, date, total, each item
//! (name, quantity, price, category, who it is for), charges and the split.
//!
//! Read from the bill's row before and after the edit. Items have no id, so they are
//! matched by what stayed the same: an item put in the middle is one new item, not a
//! change of every item after it.

use crate::activity::Change;
use pennywise_core::money::format_inr;
use serde_json::{Map, Value};
use std::collections::HashMap;

type Row = Map<String, Value>;

const NONE: &str = "Not set";

#[derive(Debug, Default, Clone, PartialEq)]
struct Line {
    name: String,
    qty: String,
    rate: String,
    amount: String,
    category: String,
    people: String,
}

fn parsed(r: &Row) -> Value {
    match r.get("details") {
        Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::Null),
        Some(v) => v.clone(),
        None => Value::Null,
    }
}

fn number(q: f64) -> String {
    let s = format!("{q:.3}");
    s.trim_end_matches('0').trim_end_matches('.').into()
}

fn rupees(m: Option<i64>) -> String {
    m.map(format_inr).unwrap_or_default()
}

fn names(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str().map(str::to_string))
        .collect()
}

/// The items of a bill with the picks (category, people) that go by line number.
fn lines(d: &Value, cat: &mut dyn FnMut(&str) -> String) -> Vec<Line> {
    let mut out: Vec<Line> = crate::items::parse(d)
        .0
        .into_iter()
        .map(|(_, name, qty, rate, amount, unit, c, sub)| {
            let qty = qty.map(|q| number(q as f64 / 1e6)).unwrap_or_default();
            Line {
                name,
                qty: match unit {
                    Some(u) if !qty.is_empty() => format!("{qty} {u}"),
                    _ => qty,
                },
                rate: rupees(rate),
                amount: rupees(amount),
                category: match (c, sub) {
                    (Some(c), Some(s)) => format!("{c} › {s}"),
                    (Some(c), None) => c,
                    _ => String::new(),
                },
                people: "You".into(),
            }
        })
        .collect();
    for p in d["assign"].as_array().into_iter().flatten() {
        let Some(l) = p["line"].as_u64().and_then(|i| out.get_mut(i as usize)) else {
            continue;
        };
        if let Some(id) = p["category_id"].as_str() {
            l.category = cat(id);
        }
        let mut who = names(&p["people"]);
        if p["me"].as_bool() != Some(false) {
            who.insert(0, "You".into());
        }
        l.people = who.join(", ");
    }
    out
}

/// Pairs of (old, new) places. What has no partner was removed or added.
fn matched(a: &[Line], b: &[Line]) -> Vec<(Option<usize>, Option<usize>)> {
    let mut of_b: Vec<Option<usize>> = vec![None; b.len()];
    let mut used = vec![false; a.len()];
    let same: [fn(&Line, &Line) -> bool; 4] = [
        |x, y| x == y,
        |x, y| x.name == y.name && x.amount == y.amount,
        |x, y| x.name == y.name,
        |x, y| !x.amount.is_empty() && x.amount == y.amount,
    ];
    for test in same {
        for (j, y) in b.iter().enumerate() {
            if of_b[j].is_none()
                && let Some(i) = (0..a.len()).find(|&i| !used[i] && test(&a[i], y))
            {
                of_b[j] = Some(i);
                used[i] = true;
            }
        }
    }
    // Name and amount both changed: the same place is the best guess, when no item came or went.
    if a.len() == b.len() {
        for j in 0..b.len() {
            if of_b[j].is_none() && !used[j] {
                of_b[j] = Some(j);
                used[j] = true;
            }
        }
    }
    let mut out: Vec<_> = of_b
        .into_iter()
        .enumerate()
        .map(|(j, i)| (i, Some(j)))
        .collect();
    out.extend(
        used.iter()
            .enumerate()
            .filter(|(_, u)| !**u)
            .map(|(i, _)| (Some(i), None)),
    );
    out
}

fn or_none(s: &str) -> String {
    if s.is_empty() { NONE.into() } else { s.into() }
}

fn pair(out: &mut Vec<Change>, item: Option<&str>, label: &str, a: &str, b: &str) {
    if a != b {
        let mut c = Change::pair(label, or_none(a), or_none(b));
        c.item = item.map(str::to_string);
        out.push(c);
    }
}

/// "Discount", "CGST 9%": the amount of each charge. A second one with the same name keeps its own line.
fn charges(d: &Value) -> Vec<(String, String)> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    crate::items::parse(d)
        .1
        .into_iter()
        .map(|(_, label, bps, amount, waived)| {
            let label = match bps {
                Some(r) => format!("{label} {}%", number(r as f64 / 100.0)),
                None => label,
            };
            let n = seen.entry(label.clone()).or_default();
            *n += 1;
            let label = if *n > 1 {
                format!("{label} ({n})")
            } else {
                label
            };
            let amount = if waived {
                "waived".into()
            } else {
                format_inr(amount)
            };
            (label, amount)
        })
        .collect()
}

/// "Equal: You, Asha", "Percent: You 40, Asha 60".
fn whole(d: &Value) -> String {
    let w = &d["assign_whole"];
    let Some(mode) = w["mode"].as_str() else {
        return String::new();
    };
    let who: Vec<String> = names(&w["people"])
        .into_iter()
        .map(|p| match w["values"][&p].as_f64() {
            Some(v) if mode != "equal" => format!("{p} {}", number(v)),
            _ => p,
        })
        .collect();
    let mut m = mode.to_string();
    if let Some(c) = m.get_mut(0..1) {
        c.make_ascii_uppercase();
    }
    format!("{m}: {}", who.join(", "))
}

/// Everything readable that differs. Empty: only inner data changed.
pub(crate) fn changes(
    o: &Row,
    n: &Row,
    day: fn(&str) -> String,
    cat: &mut dyn FnMut(&str) -> String,
) -> Vec<Change> {
    let mut out = Vec::new();
    let text = |r: &Row, k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let sum = |r: &Row, k: &str| rupees(r.get(k).and_then(Value::as_i64));
    let on = |r: &Row| match text(r, "bill_on") {
        d if d.is_empty() => d,
        d => day(&d),
    };
    let (od, nd) = (parsed(o), parsed(n));
    let (a, b) = (lines(&od, cat), lines(&nd, cat));
    // The first reading: it says what was found, not that each thing "changed".
    if a.is_empty() && text(o, "merchant").is_empty() && sum(o, "total_minor").is_empty() {
        let mut said: Vec<String> = [text(n, "merchant"), sum(n, "total_minor"), on(n)]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        match b.len() {
            0 => {}
            1 => said.push("1 item".into()),
            k => said.push(format!("{k} items")),
        }
        if !said.is_empty() {
            out.push(Change::text("Bill", said.join(", ")));
        }
        return out;
    }
    pair(
        &mut out,
        None,
        "Shop",
        &text(o, "merchant"),
        &text(n, "merchant"),
    );
    pair(&mut out, None, "Bill date", &on(o), &on(n));
    pair(
        &mut out,
        None,
        "Total",
        &sum(o, "total_minor"),
        &sum(n, "total_minor"),
    );
    pair(
        &mut out,
        None,
        "Tax",
        &sum(o, "tax_minor"),
        &sum(n, "tax_minor"),
    );
    for m in matched(&a, &b) {
        match m {
            (Some(i), Some(j)) => {
                let (x, y) = (&a[i], &b[j]);
                let it = Some(y.name.as_str());
                pair(&mut out, it, "Name", &x.name, &y.name);
                pair(&mut out, it, "Quantity", &x.qty, &y.qty);
                pair(&mut out, it, "Rate", &x.rate, &y.rate);
                pair(&mut out, it, "Price", &x.amount, &y.amount);
                pair(&mut out, it, "Category", &x.category, &y.category);
                pair(&mut out, it, "For", &x.people, &y.people);
            }
            (one, two) => {
                let (l, verb) = match (one, two) {
                    (_, Some(j)) => (&b[j], "Added"),
                    (Some(i), _) => (&a[i], "Removed"),
                    _ => continue,
                };
                let mut c = Change::text("Item", format!("{verb} {}", l.amount).trim().into());
                c.item = Some(l.name.clone());
                out.push(c);
            }
        }
    }
    let (ca, cb) = (charges(&od), charges(&nd));
    let find = |v: &[(String, String)], k: &str| {
        v.iter()
            .find(|c| c.0 == k)
            .map(|c| c.1.clone())
            .unwrap_or_default()
    };
    for (k, v) in &cb {
        pair(&mut out, None, k, &find(&ca, k), v);
    }
    for (k, v) in ca.iter().filter(|(k, _)| !cb.iter().any(|c| c.0 == *k)) {
        pair(&mut out, None, k, v, "");
    }
    pair(&mut out, None, "Whole bill split", &whole(&od), &whole(&nd));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(details: Value) -> Row {
        json!({ "merchant": "Demo Mart", "total_minor": 10000, "bill_on": "2026-12-01", "details": details.to_string() })
            .as_object()
            .unwrap()
            .clone()
    }
    fn said(o: &Row, n: &Row) -> Vec<String> {
        changes(o, n, |d| d.into(), &mut |id| format!("cat {id}"))
            .into_iter()
            .map(|c| {
                let what = c
                    .text
                    .unwrap_or_else(|| format!("{} > {}", c.from.unwrap(), c.to.unwrap()));
                format!("{}|{}|{what}", c.item.unwrap_or_default(), c.label)
            })
            .collect()
    }
    fn item(name: &str, amount: f64) -> Value {
        json!({ "description": name, "qty": 1, "amount": amount })
    }

    #[test]
    fn an_item_in_the_middle_is_one_new_item_and_picks_follow_their_items() {
        let o = row(json!({ "items": [item("Dal", 20.0), item("Soap", 30.0)],
            "assign": [{ "line": 1, "people": ["Asha"], "me": false }] }));
        let n = row(
            json!({ "items": [item("Dal", 20.0), item("Tea", 50.0), item("Soap", 30.0)],
            "assign": [{ "line": 2, "people": ["Asha"], "me": false }] }),
        );
        assert_eq!(said(&o, &n), ["Tea|Item|Added ₹50.00"]);
        assert_eq!(said(&n, &o), ["Tea|Item|Removed ₹50.00"]);
    }

    #[test]
    fn each_element_of_an_item_shows_before_and_after() {
        let o = row(json!({ "items": [item("Dal", 20.0), item("Soap", 30.0)] }));
        let n = row(json!({ "items": [
                { "description": "Dal", "qty": 2, "amount": 40.0 }, item("Bath soap", 30.0)],
            "assign": [{ "line": 0, "category_id": "g" }, { "line": 1, "category_id": "g", "people": ["Asha"] }],
            "discount": 5 }));
        assert_eq!(
            said(&o, &n),
            [
                "Dal|Quantity|1 > 2",
                "Dal|Price|₹20.00 > ₹40.00",
                "Dal|Category|Not set > cat g",
                "Bath soap|Name|Soap > Bath soap",
                "Bath soap|Category|Not set > cat g",
                "Bath soap|For|You > You, Asha",
                "|Discount|Not set > -₹5.00",
            ]
        );
    }

    #[test]
    fn inner_data_alone_is_no_change_and_the_first_reading_is_one_line() {
        let o = row(json!({ "items": [item("Dal", 20.0)] }));
        let n = row(json!({ "items": [item("Dal", 20.0)], "edited": ["date"] }));
        assert_eq!(said(&o, &n), Vec::<String>::new());
        assert_eq!(
            said(&Row::new(), &n),
            ["|Bill|Demo Mart, ₹100.00, 2026-12-01, 1 item"]
        );
    }
}
