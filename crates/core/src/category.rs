//! The built-in category tree, read from versioned rule data
//! (`rules/categories/IN.toml`, `docs/DATA-MODEL.md` R8).

use crate::flow::Flow;
use serde::Deserialize;
use std::sync::LazyLock;

str_enum! {
    /// Must the user spend this, or is it a choice? Expense categories only.
    pub enum Nature {
        Essential = "essential",
        Discretionary = "discretionary",
    }
}

str_enum! {
    /// Is the amount about the same each time? Expense categories only.
    pub enum Fixity {
        Fixed = "fixed",
        Variable = "variable",
    }
}

/// One category of the seed tree, with inherited values filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedCategory {
    /// Stable key, for example `food.groceries`; a child is `<parent>.<key>`.
    pub key: String,
    pub parent: Option<String>,
    pub name: String,
    pub flow: Flow,
    pub nature: Option<Nature>,
    pub fixity: Option<Fixity>,
    pub group: String,
    pub color: Option<String>,
    pub sort: i64,
    /// The name an earlier seed version gave it (renamed only if the vault still has it).
    pub was: Option<String>,
    /// Not offered in pickers: seeded archived.
    pub hidden: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    category: Vec<Top>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Top {
    key: String,
    name: String,
    flow: Flow,
    nature: Option<Nature>,
    fixity: Option<Fixity>,
    group: String,
    color: Option<String>,
    #[serde(default)]
    was: Option<String>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    children: Vec<Child>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Child {
    key: String,
    name: String,
    flow: Option<Flow>,
    nature: Option<Nature>,
    fixity: Option<Fixity>,
    #[serde(default)]
    was: Option<String>,
    #[serde(default)]
    hidden: bool,
}

const IN_TOML: &str = include_str!("../../../rules/categories/IN.toml");

pub struct Seed {
    pub version: u32,
    pub categories: Vec<SeedCategory>,
}

fn load(text: &str) -> Result<Seed, String> {
    let f: File = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut sort = 0;
    for t in f.category {
        sort += 10;
        out.push(SeedCategory {
            key: t.key.clone(),
            parent: None,
            name: t.name,
            flow: t.flow,
            nature: t.nature,
            fixity: t.fixity,
            group: t.group.clone(),
            color: t.color.clone(),
            sort,
            was: t.was.clone(),
            hidden: t.hidden,
        });
        for (i, c) in t.children.into_iter().enumerate() {
            let flow = c.flow.unwrap_or(t.flow);
            let spend = flow == Flow::Expense;
            out.push(SeedCategory {
                key: format!("{}.{}", t.key, c.key),
                parent: Some(t.key.clone()),
                name: c.name,
                flow,
                nature: if spend { c.nature.or(t.nature) } else { None },
                fixity: if spend { c.fixity.or(t.fixity) } else { None },
                group: t.group.clone(),
                color: t.color.clone(),
                sort: i as i64 + 1,
                was: c.was,
                hidden: t.hidden || c.hidden,
            });
        }
    }
    Ok(Seed {
        version: f.version,
        categories: out,
    })
}

static IN: LazyLock<Seed> =
    LazyLock::new(|| load(IN_TOML).expect("rules/categories/IN.toml is checked by tests"));

/// The Indian seed tree (parents before their children).
pub fn seed_in() -> &'static Seed {
    &IN
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn seed_is_valid() {
        let seed = load(IN_TOML).unwrap();
        assert!(seed.version >= 1);
        let mut keys = BTreeSet::new();
        for c in &seed.categories {
            assert!(keys.insert(c.key.clone()), "duplicate key {}", c.key);
            assert!(
                c.key.bytes().all(|b| b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || b == b'.'
                    || b == b'_'),
                "{}",
                c.key
            );
            if let Some(p) = &c.parent {
                assert!(keys.contains(p), "{} before its parent", c.key);
            }
            let spend = c.flow == Flow::Expense;
            assert_eq!(spend, c.nature.is_some(), "{}: nature", c.key);
            assert_eq!(spend, c.fixity.is_some(), "{}: fixity", c.key);
            assert!(!c.name.is_empty() && c.name.len() <= 40, "{}", c.key);
        }
        assert!(seed.categories.len() > 60);
    }

    /// The categories a picker offers are Pennywise 1's, in its order.
    #[test]
    fn offered_list_is_pennywise_1s() {
        let seed = load(IN_TOML).unwrap();
        let tops: Vec<&str> = seed
            .categories
            .iter()
            .filter(|c| c.parent.is_none() && !c.hidden)
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(
            tops,
            [
                "Salary",
                "Rent Received",
                "Returns & Interest",
                "Cashback & Rewards",
                "Housing",
                "Bills & Utilities",
                "Subscriptions",
                "Groceries",
                "Transport",
                "Vehicle",
                "Health",
                "Food Out",
                "Personal Care",
                "Fitness",
                "Shopping",
                "Entertainment",
                "Gifts & Giving",
                "Travel",
                "Education",
                "Investments",
                "Bank & Card Fees",
                "Loans & EMI",
                "Friend Settlement",
                "Flatmates",
                "Balance Correction",
                "Uncategorized",
            ]
        );
        let subs = |parent: &str| -> Vec<&str> {
            seed.categories
                .iter()
                .filter(|c| c.parent.as_deref() == Some(parent) && !c.hidden)
                .map(|c| c.name.as_str())
                .collect()
        };
        assert_eq!(
            subs("food_out"),
            [
                "Breakfast",
                "Brunch",
                "Delivery",
                "Dinner",
                "Lunch",
                "Others",
                "Sweets"
            ]
        );
        assert_eq!(subs("rewards"), ["App", "ATM Card", "Refund", "UPI"]);
        // A hidden top category hides its children too.
        assert!(
            seed.categories
                .iter()
                .filter(|c| c.parent.as_deref() == Some("transfer"))
                .all(|c| c.hidden)
        );
    }
}
