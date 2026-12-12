//! Goods price history from the bills' items (read only).
//!
//! Two settings change how items group: `goods.merge` ({key: other key}) files
//! one item name under another, and `goods.category` ({key: category}) is the
//! category the user picked for an item.

use crate::Result;
use pennywise_core::goods::{name_key, unit_price};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Serialize)]
pub struct Price {
    pub bill_id: String,
    pub date: Option<String>,
    pub shop: Option<String>,
    pub unit_minor: i64,
    pub unit: String,
    pub qty: Option<f64>,
    pub amount_minor: Option<i64>,
    pub printed: String,
}

#[derive(Debug, Serialize)]
pub struct Good {
    pub key: String,
    pub name: String,
    pub category: Option<String>,
    /// Oldest first.
    pub prices: Vec<Price>,
    pub spent_minor: i64,
}

fn rupees(v: &Value) -> Option<i64> {
    v.as_f64().map(|r| (r * 100.0).round() as i64)
}

fn setting_map(conn: &Connection, key: &str) -> Result<BTreeMap<String, String>> {
    let v: Option<String> = conn
        .query_row(
            "SELECT value FROM setting WHERE key = ?1 AND deleted_at IS NULL",
            [key],
            |r| r.get(0),
        )
        .ok();
    let v: Value = v
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    Ok(v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
        .collect())
}

/// The key an item name groups under, after the user's merges (a chain of
/// merges is followed; a loop stops where it started).
fn merged(map: &BTreeMap<String, String>, key: String) -> String {
    let mut k = key;
    for _ in 0..8 {
        match map.get(&k) {
            Some(n) if *n != k => k = n.clone(),
            _ => break,
        }
    }
    k
}

/// Every good with a price, most bought first.
pub fn list(conn: &Connection) -> Result<Vec<Good>> {
    let merges = setting_map(conn, "goods.merge")?;
    let picked = setting_map(conn, "goods.category")?;
    let mut st = conn.prepare(
        "SELECT id, bill_on, merchant, details FROM bill \
         WHERE deleted_at IS NULL AND details IS NOT NULL ORDER BY bill_on, created_at",
    )?;
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    let mut goods: BTreeMap<String, Good> = BTreeMap::new();
    for row in rows {
        let (id, date, shop, details) = row?;
        let Ok(d) = serde_json::from_str::<Value>(&details) else {
            continue;
        };
        let Some(items) = d.get("items").and_then(Value::as_array) else {
            continue;
        };
        for it in items {
            let printed = it
                .get("description")
                .or_else(|| it.get("name"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let key = merged(&merges, name_key(&printed));
            if key.is_empty() {
                continue;
            }
            let amount = it.get("amount").and_then(rupees);
            let qty = it.get("qty").and_then(Value::as_f64);
            let rate = it.get("rate").and_then(rupees);
            let unit = it.get("unit").and_then(Value::as_str).unwrap_or_default();
            let (Some(p), base) = unit_price(amount, qty, rate, unit) else {
                continue;
            };
            if p <= 0 {
                continue;
            }
            let cat = it
                .get("category")
                .and_then(|c| {
                    c.get("subcategory")
                        .filter(|s| s.as_str() != Some(""))
                        .or(c.get("category"))
                })
                .and_then(Value::as_str)
                .map(str::to_string);
            let g = goods.entry(key.clone()).or_insert_with(|| Good {
                key,
                name: printed.clone(),
                category: None,
                prices: Vec::new(),
                spent_minor: 0,
            });
            if g.category.is_none() {
                g.category = cat;
            }
            g.spent_minor += amount.unwrap_or(p);
            g.prices.push(Price {
                bill_id: id.clone(),
                date: date.clone(),
                shop: shop.clone(),
                unit_minor: p,
                unit: base,
                qty,
                amount_minor: amount,
                printed,
            });
        }
    }
    for g in goods.values_mut() {
        if let Some(c) = picked.get(&g.key) {
            g.category = (!c.is_empty()).then(|| c.clone());
        }
    }
    let mut out: Vec<Good> = goods.into_values().collect();
    out.sort_by(|a, b| {
        b.prices
            .len()
            .cmp(&a.prices.len())
            .then(b.spent_minor.cmp(&a.spent_minor))
    });
    Ok(out)
}
