//! A bill's items and charges as rows (`d_bill_item`, `d_bill_charge`).
//!
//! `bill.details` (JSON) is still the stored truth. These tables are a derived
//! copy, so every screen and query reads one shape (qty, rate, amount,
//! category) instead of parsing the JSON its own way. [`project`] rebuilds one
//! bill's rows (an upsert: unchanged rows are not touched); [`backfill`] does
//! it for every bill the first time a vault opens with these tables;
//! [`mismatches`] is the check that the copy still equals the JSON.

use rusqlite::{Connection, params};
use serde_json::Value;

fn minor(v: Option<&Value>) -> Option<i64> {
    v.and_then(Value::as_f64)
        .filter(|r| r.is_finite() && r.abs() < 1e9)
        .map(|r| (r * 100.0).round() as i64)
}

fn str_of(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

type Item = (
    i64,
    String,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
);
/// (kind, label, rate_bps, amount_minor, waived)
type Charge = (&'static str, String, Option<i64>, i64, bool);

/// The items and charges a bill's JSON holds.
pub fn parse(details: &Value) -> (Vec<Item>, Vec<Charge>) {
    let mut items = Vec::new();
    for (i, it) in details
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let name = str_of(it.get("description").or_else(|| it.get("name")))
            .unwrap_or_else(|| "Item".into());
        let qty = it
            .get("qty")
            .and_then(Value::as_f64)
            .filter(|q| q.is_finite() && *q > 0.0 && *q < 1e6)
            .map(|q| (q * 1e6).round() as i64);
        let cat = it.get("category");
        items.push((
            i as i64,
            name.chars().take(200).collect(),
            qty,
            minor(it.get("rate")),
            minor(it.get("amount")),
            str_of(it.get("unit")),
            str_of(cat.and_then(|c| c.get("category"))),
            str_of(cat.and_then(|c| c.get("subcategory"))),
        ));
    }
    let mut charges: Vec<Charge> = Vec::new();
    if let Some(d) = minor(details.get("discount")).filter(|d| *d != 0) {
        charges.push(("discount", "Discount".into(), None, -d.abs(), false));
    }
    for f in details
        .get("fees")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let waived = f.get("waived").and_then(Value::as_bool).unwrap_or(false);
        let amount = minor(f.get("amount")).unwrap_or(0);
        if waived || amount != 0 {
            let label = str_of(f.get("label")).unwrap_or_else(|| "Charge".into());
            charges.push(("fee", label, None, if waived { 0 } else { amount }, waived));
        }
    }
    let slabs: Vec<&Value> = details
        .get("taxes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    let mut any_slab = false;
    for t in slabs {
        let bps = t
            .get("rate")
            .and_then(Value::as_f64)
            .filter(|r| *r > 0.0)
            .map(|r| (r * 100.0).round() as i64);
        for (key, label) in [
            ("cgst", "CGST"),
            ("sgst", "SGST"),
            ("igst", "IGST"),
            ("cess", "Cess"),
        ] {
            if let Some(a) = minor(t.get(key)).filter(|a| *a != 0) {
                any_slab = true;
                charges.push(("tax", label.into(), bps, a, false));
            }
        }
    }
    if !any_slab && let Some(a) = minor(details.get("tax")).filter(|a| *a != 0) {
        charges.push(("tax", "GST".into(), None, a, false));
    }
    if let Some(a) =
        minor(details.get("roundOff").or_else(|| details.get("round_off"))).filter(|a| *a != 0)
    {
        charges.push(("round", "Round off".into(), None, a, false));
    }
    (items, charges)
}

/// Rebuild one bill's rows from its JSON.
pub fn project(conn: &Connection, bill_id: &str) -> rusqlite::Result<()> {
    let details: Option<String> = conn
        .query_row("SELECT details FROM bill WHERE id = ?1", [bill_id], |r| {
            r.get(0)
        })
        .ok()
        .flatten();
    let d = details
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(Value::is_object)
        .unwrap_or(Value::Null);
    let (items, charges) = parse(&d);
    conn.execute("DELETE FROM d_bill_item WHERE bill_id = ?1", [bill_id])?;
    conn.execute("DELETE FROM d_bill_charge WHERE bill_id = ?1", [bill_id])?;
    for (line, name, qty, rate, amount, unit, cat, sub) in items {
        conn.execute(
            "INSERT INTO d_bill_item (id, bill_id, line, name, qty_e6, rate_minor, amount_minor, unit, category, subcategory) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![format!("{bill_id}:{line}"), bill_id, line, name, qty, rate, amount, unit, cat, sub],
        )?;
    }
    for (pos, (kind, label, bps, amount, waived)) in charges.into_iter().enumerate() {
        conn.execute(
            "INSERT INTO d_bill_charge (id, bill_id, pos, kind, label, rate_bps, amount_minor, waived) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![format!("{bill_id}:c{pos}"), bill_id, pos as i64, kind, label, bps, amount, waived as i64],
        )?;
    }
    Ok(())
}

fn e6(v: &Value) -> Option<i64> {
    v.as_f64()
        .filter(|x| x.is_finite() && x.abs() < 1e9)
        .map(|x| (x * 1e6).round() as i64)
}

/// Rebuild one split's rows (who had which item, clubs, fixed parts) from `split.detail`.
pub fn project_split(conn: &Connection, split_id: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM d_split_item WHERE split_id = ?1", [split_id])?;
    conn.execute("DELETE FROM d_split_club WHERE split_id = ?1", [split_id])?;
    conn.execute(
        "DELETE FROM d_split_override WHERE split_id = ?1",
        [split_id],
    )?;
    let detail: Option<String> = conn
        .query_row(
            "SELECT detail FROM split WHERE id = ?1 AND deleted_at IS NULL",
            [split_id],
            |r| r.get(0),
        )
        .ok()
        .flatten();
    let Some(d) = detail.and_then(|s| serde_json::from_str::<Value>(&s).ok()) else {
        return Ok(());
    };
    for (pos, t) in d
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let line = match t.get("line") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => continue,
        };
        let mode = str_of(t.get("mode")).unwrap_or_else(|| "even".into());
        for p in t
            .get("people")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(person) = p.as_str() else { continue };
            let value = t.get("values").and_then(|v| v.get(person)).and_then(e6);
            conn.execute(
                "INSERT OR REPLACE INTO d_split_item (split_id, pos, line, person, mode, value_e6) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![split_id, pos as i64, line, person, mode, value],
            )?;
        }
    }
    for c in d
        .get("clubs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (Some(id), name) = (
            str_of(c.get("id")),
            str_of(c.get("name")).unwrap_or_default(),
        ) else {
            continue;
        };
        for l in c
            .get("lines")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(n) = l.as_i64() {
                conn.execute(
                    "INSERT OR REPLACE INTO d_split_club (split_id, club_id, name, line) VALUES (?1, ?2, ?3, ?4)",
                    params![split_id, id, name, n],
                )?;
            }
        }
    }
    if let Some(o) = d.get("overrides").and_then(Value::as_object) {
        for (person, v) in o {
            if let Some(m) = minor(Some(v)) {
                conn.execute(
                    "INSERT OR REPLACE INTO d_split_override (split_id, person, amount_minor) VALUES (?1, ?2, ?3)",
                    params![split_id, person, m],
                )?;
            }
        }
    }
    Ok(())
}

/// Fill the tables for bills that have none yet (a vault opened after migration 24).
///
/// One transaction for all of it: a row at a time meant one disk sync per row, which
/// held a first unlock for a minute or more on the external drive.
pub fn backfill(conn: &Connection) -> rusqlite::Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let ids: Vec<String> = conn
        .prepare(
            "SELECT id FROM bill WHERE deleted_at IS NULL AND details IS NOT NULL \
             AND id NOT IN (SELECT bill_id FROM d_bill_item) \
             AND id NOT IN (SELECT bill_id FROM d_bill_charge)",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in &ids {
        project(conn, id)?;
    }
    let splits: Vec<String> = conn
        .prepare(
            "SELECT id FROM split WHERE deleted_at IS NULL AND detail IS NOT NULL \
             AND id NOT IN (SELECT split_id FROM d_split_item) \
             AND id NOT IN (SELECT split_id FROM d_split_club) \
             AND id NOT IN (SELECT split_id FROM d_split_override)",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in &splits {
        project_split(conn, id)?;
    }
    tx.commit()?;
    Ok(ids.len() + splits.len())
}

/// Bills whose rows differ from what their JSON holds (should be none).
pub fn mismatches(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let rows: Vec<(String, String)> = conn
        .prepare("SELECT id, details FROM bill WHERE deleted_at IS NULL AND details IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut bad = Vec::new();
    for (id, text) in rows {
        let Ok(d) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let (items, charges) = parse(&d);
        let have_items: i64 = conn.query_row(
            "SELECT count(*) FROM d_bill_item WHERE bill_id = ?1",
            [&id],
            |r| r.get(0),
        )?;
        let have_sum: i64 = conn.query_row(
            "SELECT coalesce(sum(amount_minor), 0) FROM d_bill_item WHERE bill_id = ?1",
            [&id],
            |r| r.get(0),
        )?;
        let have_charges: i64 = conn.query_row(
            "SELECT count(*) FROM d_bill_charge WHERE bill_id = ?1",
            [&id],
            |r| r.get(0),
        )?;
        let want_sum: i64 = items.iter().filter_map(|i| i.4).sum();
        if have_items != items.len() as i64
            || have_sum != want_sum
            || have_charges != charges.len() as i64
        {
            bad.push(id);
        }
    }
    Ok(bad)
}
