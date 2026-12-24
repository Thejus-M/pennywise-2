//! People I split with: rename, merge, their other names, and paying back several
//! parts at once. A name is also written inside the splits (`split.detail`), the
//! picks on a bill (`bill.details.assign`) and the saved groups, so a change of a
//! name goes through all of them ([`rewrite`]).

use crate::NOW_SQL;
use crate::command::CmdError;
use crate::new_id;
use crate::split::clean_name;
use rusqlite::{OptionalExtension, Transaction, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(m: impl Into<String>) -> CmdError {
    CmdError::Rejected(m.into())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Merge {
    pub from_id: String,
    pub into_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettleMany {
    /// The parts (split_share.id).
    pub ids: Vec<String>,
    /// The money in that paid them all, if it came by bank.
    #[serde(default)]
    pub txn_id: Option<String>,
}

/// The person with this name, or with it as another name.
pub(crate) fn find(tx: &Transaction, name: &str) -> R<Option<String>> {
    Ok(tx
        .query_row(
            "SELECT id FROM person WHERE lower(name) = lower(?1) AND deleted_at IS NULL \
             UNION ALL SELECT person_id FROM person_alias WHERE lower(name) = lower(?1) AND deleted_at IS NULL LIMIT 1",
            [name],
            |r| r.get(0),
        )
        .optional()?)
}

fn name_of(tx: &Transaction, id: &str) -> R<String> {
    tx.query_row(
        "SELECT name FROM person WHERE id = ?1 AND deleted_at IS NULL",
        [id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| rejected("no such person"))
}

fn add_name(tx: &Transaction, id: &str, name: &str) -> R<()> {
    tx.execute(
        &format!("INSERT INTO person_alias (id, person_id, name, created_at, updated_at) VALUES (?1, ?2, ?3, {NOW_SQL}, {NOW_SQL})"),
        params![new_id(), id, name],
    )?;
    Ok(())
}

fn drop_name(tx: &Transaction, id: &str, name: &str) -> R<usize> {
    Ok(tx.execute(
        &format!(
            "UPDATE person_alias SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
             WHERE person_id = ?1 AND lower(name) = lower(?2) AND deleted_at IS NULL"
        ),
        params![id, name],
    )?)
}

/// `person.rename`. The old name still finds the person.
pub fn rename(tx: &Transaction, a: &Rename) -> R<Value> {
    let new = clean_name(&a.name)?;
    let old = name_of(tx, &a.id)?;
    if find(tx, &new)?.is_some_and(|p| p != a.id) {
        return Err(rejected("someone already has that name"));
    }
    if old == new {
        return Ok(json!({ "id": a.id }));
    }
    drop_name(tx, &a.id, &new)?;
    tx.execute(
        &format!("UPDATE person SET name = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![a.id, new],
    )?;
    if old.to_lowercase() != new.to_lowercase() {
        add_name(tx, &a.id, &old)?;
    }
    rewrite(tx, &old, &new)?;
    Ok(json!({ "id": a.id }))
}

/// `person.merge`: two names were one person. All parts of `from` go to `into`.
/// Refused when one payment has a part of both: then they are two people.
pub fn merge(tx: &Transaction, a: &Merge) -> R<Value> {
    if a.from_id == a.into_id {
        return Err(rejected("that is the same person"));
    }
    let (old, new) = (name_of(tx, &a.from_id)?, name_of(tx, &a.into_id)?);
    let both: Option<String> = tx
        .query_row(
            "SELECT t.booked_on FROM split_share x JOIN split_share y ON y.split_id = x.split_id AND y.person_id = ?2 AND y.deleted_at IS NULL \
             JOIN split s ON s.id = x.split_id AND s.deleted_at IS NULL JOIN txn t ON t.id = s.txn_id \
             WHERE x.person_id = ?1 AND x.deleted_at IS NULL ORDER BY t.booked_on DESC LIMIT 1",
            params![a.from_id, a.into_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(on) = both {
        return Err(rejected(format!(
            "{old} and {new} both have a part of the payment of {on}, so they are two people"
        )));
    }
    if waiting_bill_has_both(tx, &old, &new)? {
        return Err(rejected(format!(
            "{old} and {new} are both on a bill that waits for its payment, so they are two people"
        )));
    }
    tx.execute(
        &format!("UPDATE split_share SET person_id = ?2, updated_at = {NOW_SQL} WHERE person_id = ?1 AND deleted_at IS NULL"),
        params![a.from_id, a.into_id],
    )?;
    tx.execute(
        &format!("UPDATE person_alias SET person_id = ?2, updated_at = {NOW_SQL} WHERE person_id = ?1 AND deleted_at IS NULL"),
        params![a.from_id, a.into_id],
    )?;
    tx.execute(
        &format!("UPDATE person SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1"),
        [&a.from_id],
    )?;
    add_name(tx, &a.into_id, &old)?;
    rewrite(tx, &old, &new)?;
    Ok(json!({ "id": a.into_id }))
}

/// `person.name_add`: this name in my payments is that person.
pub fn name_add(tx: &Transaction, a: &Named) -> R<Value> {
    let n = clean_name(&a.name)?;
    let main = name_of(tx, &a.id)?;
    match find(tx, &n)? {
        Some(p) if p == a.id => return Err(rejected("that is already their name")),
        Some(_) => {
            return Err(rejected(
                "that name belongs to another person; merge the two",
            ));
        }
        None => {
            add_name(tx, &a.id, &n)?;
            // A waiting bill or a group may have it.
            rewrite(tx, &n, &main)?;
        }
    }
    Ok(json!({ "id": a.id }))
}

/// `person.name_remove`: that name is somebody else after all.
pub fn name_remove(tx: &Transaction, a: &Named) -> R<Value> {
    if drop_name(tx, &a.id, a.name.trim())? == 0 {
        return Err(rejected("they do not have that other name"));
    }
    Ok(json!({ "id": a.id }))
}

/// `split.settle_many`: these parts are paid back, together.
pub fn settle_many(tx: &Transaction, a: &SettleMany) -> R<Value> {
    if a.ids.is_empty() || a.ids.len() > 1_000 {
        return Err(rejected("pick 1 to 1000 parts"));
    }
    for id in &a.ids {
        crate::split::settle(
            tx,
            &crate::split::Settle {
                id: id.clone(),
                txn_id: a.txn_id.clone(),
            },
        )?;
    }
    Ok(json!({ "count": a.ids.len() }))
}

fn is(v: &Value, name: &str) -> bool {
    v.as_str()
        .is_some_and(|s| s.to_lowercase() == name.to_lowercase())
}

/// The list with `new` in the place of `old`, each name once.
fn in_list(v: &mut Value, old: &str, new: &str) -> bool {
    let Some(list) = v.as_array_mut() else {
        return false;
    };
    if !list.iter().any(|x| is(x, old)) {
        return false;
    }
    let mut seen = false;
    list.retain_mut(|x| {
        if !is(x, old) && !is(x, new) {
            return true;
        }
        *x = json!(new);
        !std::mem::replace(&mut seen, true)
    });
    true
}

/// The same for a map by name; two numbers of one person add up.
fn in_keys(v: &mut Value, old: &str, new: &str) -> bool {
    let Some(map) = v.as_object_mut() else {
        return false;
    };
    let Some(k) = map
        .keys()
        .find(|k| k.to_lowercase() == old.to_lowercase())
        .cloned()
    else {
        return false;
    };
    let mut out = Map::new();
    let mut sum = map.remove(&k).unwrap_or(Value::Null);
    for (k, v) in std::mem::take(map) {
        if k.to_lowercase() == new.to_lowercase() {
            if let (Some(a), Some(b)) = (sum.as_f64(), v.as_f64()) {
                sum = json!(((a + b) * 100.0).round() / 100.0);
            }
        } else {
            out.insert(k, v);
        }
    }
    out.insert(new.into(), sum);
    *map = out;
    true
}

fn in_detail(d: &mut Value, old: &str, new: &str) -> bool {
    let mut hit = in_list(&mut d["people"], old, new);
    hit |= in_keys(&mut d["overrides"], old, new);
    for i in d["items"].as_array_mut().into_iter().flatten() {
        hit |= in_list(&mut i["people"], old, new);
        hit |= in_keys(&mut i["values"], old, new);
    }
    hit
}

fn in_picks(d: &mut Value, old: &str, new: &str) -> bool {
    let mut hit = false;
    for p in d["assign"].as_array_mut().into_iter().flatten() {
        hit |= in_list(&mut p["people"], old, new);
    }
    hit
}

fn json_rows(tx: &Transaction, sql: &str) -> R<Vec<(String, Value)>> {
    let rows: Vec<(String, String)> = tx
        .prepare(sql)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, s)| Some((id, serde_json::from_str(&s).ok()?)))
        .collect())
}

const PICKED: &str = "SELECT id, details FROM bill WHERE deleted_at IS NULL AND json_type(details, '$.assign') = 'array'";

fn waiting_bill_has_both(tx: &Transaction, a: &str, b: &str) -> R<bool> {
    let on = |d: &Value, n: &str| {
        d["assign"].as_array().into_iter().flatten().any(|p| {
            p["people"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|x| is(x, n))
        })
    };
    Ok(json_rows(tx, PICKED)?
        .iter()
        .any(|(_, d)| d["assign_pending"] == true && on(d, a) && on(d, b)))
}

/// `old` becomes `new` in every split, bill and group.
fn rewrite(tx: &Transaction, old: &str, new: &str) -> R<()> {
    let splits = json_rows(
        tx,
        "SELECT id, detail FROM split WHERE deleted_at IS NULL AND detail IS NOT NULL",
    )?;
    for (id, mut d) in splits {
        if d.is_object() && in_detail(&mut d, old, new) {
            tx.execute(
                &format!("UPDATE split SET detail = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
                params![id, d.to_string()],
            )?;
        }
    }
    // The lent line of each part says whose it is.
    tx.execute(
        &format!(
            "UPDATE txn_alloc SET note = ?2, updated_at = {NOW_SQL} \
             WHERE note = ?1 AND flow = 'lent' AND deleted_at IS NULL"
        ),
        params![format!("{old}'s part"), format!("{new}'s part")],
    )?;
    for (id, mut d) in json_rows(tx, PICKED)? {
        if in_picks(&mut d, old, new) {
            tx.execute(
                &format!("UPDATE bill SET details = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
                params![id, d.to_string()],
            )?;
        }
    }
    let groups = json_rows(
        tx,
        "SELECT key, value FROM setting WHERE key = 'split.groups' AND deleted_at IS NULL",
    )?;
    for (key, mut g) in groups {
        let mut hit = false;
        for one in g.as_array_mut().into_iter().flatten() {
            hit |= in_list(&mut one["members"], old, new);
        }
        if hit {
            tx.execute(
                &format!("UPDATE setting SET value = ?2, updated_at = {NOW_SQL} WHERE key = ?1"),
                params![key, g.to_string()],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_changes_everywhere_in_a_split() {
        let mut d = json!({
            "people": ["Asha K", "Ravi"], "overrides": { "Asha K": 100, "Ravi": 20 },
            "items": [{ "line": 1, "people": ["You", "asha k"], "values": { "Asha K": 60, "You": 40 } },
                      { "line": 2, "people": ["Ravi"], "values": {} }]
        });
        assert!(in_detail(&mut d, "Asha K", "Asha"));
        assert_eq!(
            d,
            json!({
                "people": ["Asha", "Ravi"], "overrides": { "Asha": 100, "Ravi": 20 },
                "items": [{ "line": 1, "people": ["You", "Asha"], "values": { "Asha": 60, "You": 40 } },
                          { "line": 2, "people": ["Ravi"], "values": {} }]
            })
        );
        assert!(!in_detail(&mut d, "Asha K", "Asha"), "nothing left");
        // Both in one split: one name, and their amounts add up.
        assert!(in_detail(&mut d, "Ravi", "Asha"));
        assert_eq!(
            (&d["people"], &d["overrides"]),
            (&json!(["Asha"]), &json!({ "Asha": 120.0 }))
        );
    }
}
