//! The user's vehicles, and which one a petrol payment was for. The app may ask
//! "which vehicle?", but only the user answers: a tag is never guessed.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

type R<T> = Result<T, CmdError>;

fn rejected(m: &str) -> CmdError {
    CmdError::Rejected(m.into())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub plate: Option<String>,
    #[serde(default)]
    pub fuel: Option<String>,
    #[serde(default)]
    pub tank_ml: Option<i64>,
    #[serde(default)]
    pub year: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub id: String,
    #[serde(flatten)]
    pub f: Fields,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Id {
    pub id: String,
}

/// The picture of a vehicle and the text about its model. The server saves the
/// picture first, so this is not a command of the web app.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    pub id: String,
    pub blob_id: Option<String>,
    #[serde(default)]
    pub about: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
}

/// The payments that were for this vehicle; none = for no vehicle again.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tag {
    pub txn_ids: Vec<String>,
    pub vehicle_id: Option<String>,
}

fn text(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn check(tx: &Transaction, f: &Fields, me: Option<&str>) -> R<String> {
    let name = f.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(rejected("give the vehicle a name (up to 60 letters)"));
    }
    if !["car", "bike", "scooter", "other"].contains(&f.kind.as_str()) {
        return Err(rejected("kind: car, bike, scooter or other"));
    }
    if let Some(x) = text(&f.fuel)
        && !["petrol", "diesel", "cng", "electric"].contains(&x)
    {
        return Err(rejected("fuel: petrol, diesel, cng or electric"));
    }
    if text(&f.model).is_some_and(|m| m.chars().count() > 80) {
        return Err(rejected("the model has up to 80 letters"));
    }
    if text(&f.plate).is_some_and(|p| p.chars().count() > 20) {
        return Err(rejected("the number plate has up to 20 letters"));
    }
    if f.tank_ml.is_some_and(|t| !(500..=500_000).contains(&t)) {
        return Err(rejected("the tank holds 0.5 to 500 litres"));
    }
    if f.year.is_some_and(|y| !(1900..=2100).contains(&y)) {
        return Err(rejected("the year is not right"));
    }
    let twin: bool = tx.query_row(
        "SELECT count(*) > 0 FROM vehicle WHERE lower(name) = lower(?1) AND deleted_at IS NULL AND id IS NOT ?2",
        params![name, me],
        |r| r.get(0),
    )?;
    if twin {
        return Err(rejected("you have a vehicle with this name"));
    }
    Ok(name)
}

/// Another live vehicle with the same name (an undo can bring one back). The key is as history has it.
pub(crate) fn has_twin(tx: &Transaction, row_key: &str) -> rusqlite::Result<bool> {
    tx.query_row(
        "SELECT count(*) > 0 FROM vehicle a JOIN vehicle b ON lower(b.name) = lower(a.name) AND b.id <> a.id \
         WHERE a.id = json_extract(?1, '$[0]') AND a.deleted_at IS NULL AND b.deleted_at IS NULL",
        [row_key],
        |r| r.get(0),
    )
}

/// `vehicle.add`.
pub fn add(tx: &Transaction, f: &Fields) -> R<Value> {
    let name = check(tx, f, None)?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO vehicle (id, name, kind, model, plate, fuel, tank_ml, year, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, name, f.kind, text(&f.model), text(&f.plate), text(&f.fuel), f.tank_ml, f.year],
    )?;
    Ok(json!({ "id": id }))
}

/// `vehicle.update`. The picture and its text stay as they are.
pub fn update(tx: &Transaction, a: &Update) -> R<Value> {
    let name = check(tx, &a.f, Some(&a.id))?;
    let f = &a.f;
    changed(tx.execute(
        &format!(
            "UPDATE vehicle SET name = ?2, kind = ?3, model = ?4, plate = ?5, fuel = ?6, tank_ml = ?7, year = ?8, \
             updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"
        ),
        params![a.id, name, f.kind, text(&f.model), text(&f.plate), text(&f.fuel), f.tank_ml, f.year],
    )?)?;
    Ok(json!({ "id": a.id }))
}

/// `vehicle.picture`.
pub fn picture(tx: &Transaction, a: &Picture) -> R<Value> {
    changed(tx.execute(
        &format!(
            "UPDATE vehicle SET blob_id = ?2, about = ?3, source_url = ?4, updated_at = {NOW_SQL} \
             WHERE id = ?1 AND deleted_at IS NULL"
        ),
        params![a.id, a.blob_id, text(&a.about), text(&a.source_url)],
    )?)?;
    Ok(json!({ "id": a.id }))
}

/// `vehicle.remove`. Its payments stay; undo brings the vehicle and its tags back.
pub fn remove(tx: &Transaction, a: &Id) -> R<Value> {
    tx.execute(
        &format!("UPDATE txn_vehicle SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE vehicle_id = ?1 AND deleted_at IS NULL"),
        [&a.id],
    )?;
    changed(tx.execute(
        &format!("UPDATE vehicle SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        [&a.id],
    )?)?;
    Ok(json!({ "id": a.id }))
}

fn changed(n: usize) -> R<()> {
    if n == 0 {
        return Err(rejected("no such vehicle"));
    }
    Ok(())
}

/// `vehicle.tag`.
pub fn tag(tx: &Transaction, a: &Tag) -> R<Value> {
    if a.txn_ids.is_empty() || a.txn_ids.len() > 500 {
        return Err(rejected("pick 1 to 500 payments"));
    }
    if let Some(v) = &a.vehicle_id {
        let live = tx
            .query_row(
                "SELECT 1 FROM vehicle WHERE id = ?1 AND deleted_at IS NULL",
                [v],
                |_| Ok(()),
            )
            .optional()?;
        if live.is_none() {
            return Err(rejected("no such vehicle"));
        }
    }
    for t in &a.txn_ids {
        let live = tx
            .query_row(
                "SELECT 1 FROM txn WHERE id = ?1 AND deleted_at IS NULL",
                [t],
                |_| Ok(()),
            )
            .optional()?;
        if live.is_none() {
            return Err(rejected("no such payment"));
        }
        match &a.vehicle_id {
            Some(v) => tx.execute(
                &format!(
                    "INSERT INTO txn_vehicle (txn_id, vehicle_id, created_at, updated_at) VALUES (?1, ?2, {NOW_SQL}, {NOW_SQL}) \
                     ON CONFLICT (txn_id) DO UPDATE SET vehicle_id = excluded.vehicle_id, updated_at = excluded.updated_at, deleted_at = NULL"
                ),
                params![t, v],
            )?,
            None => tx.execute(
                &format!("UPDATE txn_vehicle SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE txn_id = ?1 AND deleted_at IS NULL"),
                [t],
            )?,
        };
    }
    Ok(json!({ "payments": a.txn_ids.len() }))
}

/// The vehicle of a payment, as SQL: `NULL` when it has none (or a removed one).
pub(crate) const OF_TXN: &str = "(SELECT g.vehicle_id FROM txn_vehicle g JOIN vehicle gv ON gv.id = g.vehicle_id \
     AND gv.deleted_at IS NULL WHERE g.txn_id = t.id AND g.deleted_at IS NULL)";

#[derive(Debug, Serialize)]
pub struct VehicleView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub model: Option<String>,
    pub plate: Option<String>,
    pub fuel: Option<String>,
    pub tank_ml: Option<i64>,
    pub year: Option<i64>,
    /// The start of its picture's hash: a new picture has a new address.
    pub picture: Option<String>,
    pub about: Option<String>,
    pub source_url: Option<String>,
    pub txns: Vec<String>,
}

pub fn list(conn: &Connection) -> crate::Result<Vec<VehicleView>> {
    let mut of: HashMap<String, Vec<String>> = HashMap::new();
    let mut st = conn.prepare(
        "SELECT g.vehicle_id, t.id FROM txn_vehicle g JOIN txn t ON t.id = g.txn_id \
         WHERE g.deleted_at IS NULL AND t.deleted_at IS NULL ORDER BY t.booked_on DESC, t.id DESC",
    )?;
    for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))? {
        let (v, t) = row?;
        of.entry(v).or_default().push(t);
    }
    let mut st = conn.prepare(
        "SELECT id, name, kind, model, plate, fuel, tank_ml, year, substr(blob_id, 1, 12), about, source_url \
         FROM vehicle WHERE deleted_at IS NULL ORDER BY created_at, id",
    )?;
    let all = st
        .query_map([], |r| {
            Ok(VehicleView {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                model: r.get(3)?,
                plate: r.get(4)?,
                fuel: r.get(5)?,
                tank_ml: r.get(6)?,
                year: r.get(7)?,
                picture: r.get(8)?,
                about: r.get(9)?,
                source_url: r.get(10)?,
                txns: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(all
        .into_iter()
        .map(|mut v| {
            v.txns = of.remove(&v.id).unwrap_or_default();
            v
        })
        .collect())
}

/// The picture of a vehicle: (mime, bytes).
pub fn photo(
    main: &Connection,
    blobs: &Connection,
    id: &str,
) -> crate::Result<Option<(String, Vec<u8>)>> {
    let blob: Option<Option<String>> = main
        .query_row(
            "SELECT blob_id FROM vehicle WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(Some(blob)) = blob else {
        return Ok(None);
    };
    Ok(blobs
        .query_row("SELECT mime, bytes FROM blob WHERE id = ?1", [blob], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?)
}
