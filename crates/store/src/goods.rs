//! Goods price history from the bills' items (read only).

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

/// Every good with a price, most bought first.
pub fn list(conn: &Connection) -> Result<Vec<Good>> {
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
            let key = name_key(&printed);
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
    let mut out: Vec<Good> = goods.into_values().collect();
    out.sort_by(|a, b| {
        b.prices
            .len()
            .cmp(&a.prices.len())
            .then(b.spent_minor.cmp(&a.spent_minor))
    });
    Ok(out)
}
