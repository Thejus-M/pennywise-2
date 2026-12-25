//! Several photos of one order as one bill (`bill_page`). The rules are in
//! `pennywise_core::bill_join`; this lays a page over the main bill and takes
//! it out again.
//!
//! The main bill holds the joined content, so every screen, split and total
//! reads one bill. Each line that came from a page says so (`from`), and the
//! `bill_page` row keeps the fields it filled. Taking the page out removes
//! exactly those, and what the user changed since stays.

use crate::bill;
use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::bill_join::{self as core, Line};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

/// Columns of `bill`, then keys of `bill.details`, that a page may fill.
const COLUMNS: [&str; 4] = ["merchant", "bill_on", "total_minor", "tax_minor"];
const DETAILS: [&str; 12] = [
    "time",
    "gstin",
    "invoice_no",
    "subtotal",
    "discount",
    "round_off",
    "platform",
    "order_id",
    "payment_method",
    "saved",
    "delivery_date",
    "category",
];

/// A bill's columns and details as one map, to compare and fill them alike.
struct Content {
    columns: Map<String, Value>,
    details: Map<String, Value>,
}

fn load(tx: &Connection, id: &str) -> R<Content> {
    let (columns, details): (String, Option<String>) = tx.query_row(
        "SELECT json_object('merchant', merchant, 'bill_on', bill_on, 'total_minor', total_minor, \
         'tax_minor', tax_minor), details FROM bill WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let map = |s: String| serde_json::from_str::<Map<String, Value>>(&s).unwrap_or_default();
    Ok(Content {
        columns: map(columns),
        details: details.map(map).unwrap_or_default(),
    })
}

fn save(tx: &Transaction, id: &str, c: &Content) -> R<()> {
    let col = |k: &str| c.columns.get(k).unwrap_or(&Value::Null);
    tx.execute(
        &format!(
            "UPDATE bill SET merchant = ?2, bill_on = ?3, total_minor = ?4, tax_minor = ?5, details = ?6, \
             updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        params![
            id,
            col("merchant").as_str(),
            col("bill_on").as_str(),
            col("total_minor").as_i64(),
            col("tax_minor").as_i64(),
            Value::Object(c.details.clone()).to_string()
        ],
    )?;
    Ok(())
}

fn empty(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        _ => false,
    }
}

/// The fields among them that a split goes by.
const MONEY: [&str; 5] = [
    "total_minor",
    "tax_minor",
    "subtotal",
    "discount",
    "round_off",
];

type ToLine = fn(&Value) -> Line;

/// The key of a list in `details` and how two of its lines are compared.
const LISTS: [(&str, ToLine); 3] = [
    ("items", |v| {
        Line::new(bill::item_name(v), minor(&v["amount"]))
    }),
    ("fees", |v| {
        Line::new(v["label"].as_str().unwrap_or_default(), minor(&v["amount"]))
    }),
    // One GST line for each rate.
    ("taxes", |v| Line::new(&v["rate"].to_string(), None)),
];

/// Every list: a view adds to none.
const ALL: [&str; 3] = ["items", "fees", "taxes"];

fn minor(v: &Value) -> Option<i64> {
    v.as_f64()
        .filter(|r| r.is_finite() && r.abs() < 1e9)
        .map(|r| (r * 100.0).round() as i64)
}

fn is_from(line: &Value, page_id: &str) -> bool {
    line["from"].as_str() == Some(page_id)
}

/// The bill's own items add up to what it says was paid: none is missing. A
/// discount, on either photo, can hide a missing item: then it never says so.
fn adds_up(c: &Content, page: &Content) -> bool {
    let sum = |key: &str| -> i64 {
        c.details
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|l| minor(&l["amount"]))
            .sum()
    };
    let own = |k: &str| c.details.get(k).and_then(minor);
    let column = |k: &str| c.columns.get(k).and_then(Value::as_i64);
    let items = sum("items");
    let discount = |c: &Content| {
        c.details
            .get("discount")
            .and_then(minor)
            .is_some_and(|d| d != 0)
    };
    if items <= 0 || discount(c) || discount(page) {
        return false;
    }
    let rest = column("total_minor").map(|t| t - sum("fees") - own("round_off").unwrap_or(0));
    [
        rest,
        rest.zip(column("tax_minor")).map(|(r, tax)| r - tax),
        own("subtotal"),
    ]
    .into_iter()
    .flatten()
    .any(|t| (t - items).abs() <= 100)
}

/// The names of the page's lines that the local model found on that main bill.
fn same_lines(page: &Content, main_id: &str) -> Vec<String> {
    let s = page.details.get("same_lines").unwrap_or(&Value::Null);
    if s["main"].as_str() != Some(main_id) {
        return Vec::new();
    }
    s["names"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_str().map(core::key))
        .collect()
}

fn item_lines(c: &Content) -> Vec<Line> {
    c.details
        .get("items")
        .and_then(Value::as_array)
        .map(|v| v.iter().map(LISTS[0].1).collect())
        .unwrap_or_default()
}

/// Lay one page over the main bill. Returns the fields it filled.
///
/// `held`: the lists it may not add to (all of them for a view). `gave` in the
/// answer says which lists it had lines for.
fn lay(main: &mut Content, main_id: &str, page: &Content, page_id: &str, held: &[&str]) -> Value {
    let (same, full) = (same_lines(page, main_id), adds_up(main, page));
    let mut filled = Map::new();
    let mut fill = |to: &mut Map<String, Value>, from: &Map<String, Value>, keys: &[&str]| {
        for k in keys {
            if empty(to.get(*k))
                && let Some(v) = from.get(*k).filter(|v| !empty(Some(v)))
            {
                to.insert((*k).into(), v.clone());
                filled.insert((*k).into(), v.clone());
            }
        }
    };
    fill(&mut main.columns, &page.columns, &COLUMNS);
    fill(&mut main.details, &page.details, &DETAILS);
    // The reader's remarks were about one photo ("no total found").
    main.details.remove("warnings");
    let mut gave = Vec::new();
    {
        for (key, line) in LISTS {
            if held.contains(&key) {
                continue;
            }
            let own = |c: &Content| -> Vec<Value> {
                c.details
                    .get(key)
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            };
            let (mut have, new) = (own(main), own(page));
            if !new.is_empty() {
                gave.push(key);
            }
            // Once items were removed, a line number is no picture's number.
            let moved = have.iter().any(|l| l.get("photo_line").is_some());
            let lines = |v: &[Value]| v.iter().map(line).collect::<Vec<_>>();
            let add = core::missing(&lines(&have), &lines(&new), &same, full && key == "items");
            if add.is_empty() {
                continue;
            }
            for i in add {
                let mut l = new[i].clone();
                if let Some(m) = l.as_object_mut() {
                    m.insert("from".into(), json!(page_id));
                    if moved {
                        m.insert("photo_line".into(), json!(-1));
                    }
                }
                have.push(l);
            }
            main.details.insert(key.into(), Value::Array(have));
        }
    }
    if held.len() < ALL.len() {
        filled.insert("gave".into(), json!(gave));
    }
    Value::Object(filled)
}

/// Take what a page gave out of the main bill. A field the user changed since stays.
/// `held`: the lists whose lines stay.
fn lift(main: &mut Content, page_id: &str, filled: &Value, held: &[&str]) {
    for (k, v) in filled.as_object().into_iter().flatten() {
        let side = if COLUMNS.contains(&k.as_str()) {
            &mut main.columns
        } else {
            &mut main.details
        };
        if side.get(k) == Some(v) {
            side.remove(k);
        }
    }
    for (key, _) in LISTS.iter().filter(|(k, _)| !held.contains(k)) {
        if let Some(a) = main.details.get_mut(*key).and_then(Value::as_array_mut) {
            a.retain(|l| !is_from(l, page_id));
        }
    }
}

/// The page's own content, as far as the reader has read it.
fn page_content(tx: &Connection, id: &str) -> R<Option<Content>> {
    // While it is read again, what it said before still counts.
    if bill::was_read(tx, id)? {
        Ok(Some(load(tx, id)?))
    } else {
        Ok(None)
    }
}

struct Page {
    row: String,
    id: String,
    view: bool,
    filled: Value,
}

fn pages(tx: &Transaction, main_id: &str) -> R<Vec<Page>> {
    Ok(tx
        .prepare(
            "SELECT id, page_id, kind = 'view', filled FROM bill_page \
             WHERE main_id = ?1 AND deleted_at IS NULL ORDER BY page_no, id",
        )?
        .query_map([main_id], |r| {
            Ok(Page {
                row: r.get(0)?,
                id: r.get(1)?,
                view: r.get(2)?,
                filled: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(Value::Null),
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// The main bill of a page.
pub fn main_of(conn: &Connection, page_id: &str) -> crate::Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT main_id FROM bill_page WHERE page_id = ?1 AND deleted_at IS NULL",
            [page_id],
            |r| r.get(0),
        )
        .optional()?)
}

fn set_filled(tx: &Transaction, row: &str, filled: &Value) -> R<()> {
    tx.execute(
        &format!("UPDATE bill_page SET filled = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![row, filled.to_string()],
    )?;
    Ok(())
}

/// The first line (from 0) that a pick or the payment's split goes by, at or
/// after `from`. Those go by line number, so such a line must not move.
fn picked_from(
    tx: &Transaction,
    main_id: &str,
    details: &Map<String, Value>,
    from: usize,
) -> R<bool> {
    let picked = details
        .get("assign")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|p| {
            p["line"].as_u64().is_some_and(|l| l as usize >= from)
                && (p["category_id"].is_string()
                    || p["people"].as_array().is_some_and(|a| !a.is_empty())
                    || p["me"].as_bool() == Some(false))
        });
    if picked {
        return Ok(true);
    }
    // The splitter counts lines from 1; a club is a set of lines.
    Ok(tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM bill b JOIN split s ON s.txn_id = b.txn_id AND s.deleted_at IS NULL \
          WHERE b.id = ?1 AND b.link_state = 'linked' AND ( \
           EXISTS (SELECT 1 FROM d_split_item i WHERE i.split_id = s.id AND i.line NOT GLOB '*[^0-9]*' \
             AND CAST(i.line AS INTEGER) > ?2) \
           OR EXISTS (SELECT 1 FROM d_split_club c WHERE c.split_id = s.id AND c.line > ?2)))",
        params![main_id, from as i64],
        |r| r.get(0),
    )?)
}

/// The first item of the bill that came from this page.
fn first_line(c: &Content, page_id: &str) -> Option<usize> {
    c.details
        .get("items")?
        .as_array()?
        .iter()
        .position(|l| is_from(l, page_id))
}

fn link_of(tx: &Transaction, id: &str) -> R<(String, Option<String>, String)> {
    tx.query_row(
        "SELECT link_state, txn_id, state FROM bill WHERE id = ?1 AND deleted_at IS NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()?
    .ok_or_else(|| rejected("that bill no longer exists"))
}

pub(crate) fn has_picks(tx: &Transaction, id: &str) -> R<bool> {
    let c = load(tx, id)?;
    Ok(c.details.get("assign_whole").is_some_and(Value::is_object)
        || picked_from(tx, id, &c.details, 0)?)
}

/// What a new reading may not change on a bill with this page: (the lists it may
/// not touch, whether its money stays). A split goes by all of them; a list the
/// user changed stays as it is, once the page gave its lines for it.
fn settled(tx: &Transaction, main_id: &str, c: &Content, p: &Page) -> R<(Vec<&'static str>, bool)> {
    if p.view {
        return Ok((ALL.to_vec(), split_or_locked(tx, main_id)?));
    }
    // Not laid yet: it gives all it has.
    if p.filled.is_null() {
        return Ok((Vec::new(), false));
    }
    if split_or_locked(tx, main_id)? {
        return Ok((ALL.to_vec(), true));
    }
    let has = |v: &Value, k: &str| {
        v.as_array()
            .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(k)))
    };
    let edited = c.details.get("edited").unwrap_or(&Value::Null);
    // A row of before `gave` was kept: it may have given any of them.
    let gave = |k: &str| p.filled["gave"].is_null() || has(&p.filled["gave"], k);
    let held = ALL.into_iter().filter(|k| has(edited, k) && gave(k));
    Ok((held.collect(), false))
}

fn split_or_locked(tx: &Transaction, main_id: &str) -> R<bool> {
    Ok(has_picks(tx, main_id)? || bill::in_locked_period(tx, main_id)?)
}

/// The lists a page gave lines for, now or before.
fn add_gave(filled: &mut Value, old: &Value) {
    let mut all = filled["gave"].as_array().cloned().unwrap_or_default();
    for k in old["gave"].as_array().into_iter().flatten() {
        if !all.contains(k) {
            all.push(k.clone());
        }
    }
    let unknown = old.is_object() && old["gave"].is_null();
    if !unknown && let Some(m) = filled.as_object_mut() {
        m.insert("gave".into(), Value::Array(all));
    } else if let Some(m) = filled.as_object_mut() {
        m.remove("gave");
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Join {
    /// The bill to join into; when only the other one has a payment, that one.
    pub id: String,
    /// The bill that becomes its page.
    pub page_id: String,
    /// `page` carries on the bill; `view` shows the same order another way.
    #[serde(default)]
    pub kind: Option<String>,
    /// Lines of the page (by name) that the local model found on the bill
    /// already: they are not added again.
    #[serde(default)]
    pub same: Vec<String>,
}

/// `bill.join`: these two photos are one bill.
pub fn join(tx: &Transaction, a: &Join) -> R<Value> {
    if a.id == a.page_id {
        return Err(rejected("a bill cannot be joined with itself"));
    }
    let view = match a.kind.as_deref() {
        None | Some("page") => false,
        Some("view") => true,
        Some(_) => return Err(rejected("a joined photo is a page or a view")),
    };
    let other: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM bill WHERE id IN (?1, ?2) \
         AND coalesce(json_extract(details, '$.kind'), 'bill') <> 'bill')",
        [&a.id, &a.page_id],
        |r| r.get(0),
    )?;
    if other {
        return Err(rejected("only photos of a shop bill can be joined"));
    }
    let (mut main, mut page) = (a.id.clone(), a.page_id.clone());
    let (mut lm, mut lp) = (link_of(tx, &main)?, link_of(tx, &page)?);
    for id in [&main, &page] {
        if main_of(tx, id)?.is_some() {
            return Err(rejected("this photo is part of another bill already"));
        }
    }
    let linked = |l: &(String, Option<String>, String)| l.0 == "linked";
    if linked(&lm) && linked(&lp) && lm.1 != lp.1 {
        return Err(rejected(
            "these bills belong to two different payments; unlink one first",
        ));
    }
    if linked(&lp) && !linked(&lm) {
        std::mem::swap(&mut main, &mut page);
        std::mem::swap(&mut lm, &mut lp);
    }
    let mut moved_plan = false;
    if has_picks(tx, &page)? {
        // Its picks go by its own line numbers, and it leaves the screens.
        return Err(rejected("the other bill is split; remove that split first"));
    }
    // A note, category or trip that waits on the page waits on the bill now.
    let plan = |c: &Content| {
        let p = c.details.get("plan")?;
        let set = p.as_object()?.values().any(|v| !v.is_null());
        set.then(|| p.clone())
    };
    let mut c = load(tx, &page)?;
    if let Some(mut p) = plan(&c) {
        let mut m = load(tx, &main)?;
        if plan(&m).is_some_and(|q| q != p) {
            return Err(rejected(
                "both bills have a note, category or trip of their own; clear one first",
            ));
        }
        // The category the user gave the payment itself stays.
        if linked(&lm) {
            let own: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM txn_user WHERE txn_id = ?1 AND category_id IS NOT NULL AND deleted_at IS NULL)",
                [&lm.1],
                |r| r.get(0),
            )?;
            if own {
                p["category_id"] = Value::Null;
            }
            moved_plan = true;
        }
        m.details.insert("plan".into(), p);
        save(tx, &main, &m)?;
        c.details.remove("plan");
        save(tx, &page, &c)?;
    }
    // So does the "not this payment" of the page.
    if lp.0 == "rejected" && !linked(&lm) {
        tx.execute(
            &format!(
                "UPDATE bill SET rejected_txn_id = p.no, \
                 link_state = CASE WHEN bill.txn_id IS p.no THEN 'none' ELSE bill.link_state END, \
                 certainty = CASE WHEN bill.txn_id IS p.no THEN NULL ELSE bill.certainty END, \
                 source = CASE WHEN bill.txn_id IS p.no THEN NULL ELSE bill.source END, \
                 txn_id = CASE WHEN bill.txn_id IS p.no THEN NULL ELSE bill.txn_id END, updated_at = {NOW_SQL} \
                 FROM (SELECT rejected_txn_id AS no FROM bill WHERE id = ?2) p \
                 WHERE bill.id = ?1 AND bill.rejected_txn_id IS NULL AND p.no IS NOT NULL"
            ),
            [&main, &page],
        )?;
    }
    // This join's answer, not one from an earlier join.
    let mut c = load(tx, &page)?;
    let had = c.details.remove("same_lines").is_some();
    if had || !a.same.is_empty() {
        if !a.same.is_empty() {
            c.details.insert(
                "same_lines".into(),
                json!({ "main": main, "names": a.same }),
            );
        }
        save(tx, &page, &c)?;
    }
    // The page's own pages come along.
    let own = pages(tx, &page)?;
    for p in &own {
        take_out(tx, &page, p)?;
    }
    tx.execute(
        &format!(
            "UPDATE bill SET link_state = 'none', txn_id = NULL, certainty = NULL, source = NULL, filed_as = NULL, \
             updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        [&page],
    )?;
    for (id, view) in
        std::iter::once((page.clone(), view)).chain(own.into_iter().map(|p| (p.id, p.view)))
    {
        put_in(tx, &main, &id, view)?;
    }
    relink(tx, &main)?;
    if moved_plan {
        bill::after_link(tx, &main)?;
    }
    Ok(json!({ "id": main, "page_id": page }))
}

fn put_in(tx: &Transaction, main_id: &str, page_id: &str, view: bool) -> R<()> {
    let no: i64 = tx.query_row(
        "SELECT coalesce(max(page_no), 1) + 1 FROM bill_page WHERE main_id = ?1 AND deleted_at IS NULL",
        [main_id],
        |r| r.get(0),
    )?;
    let filled = match page_content(tx, page_id)? {
        Some(p) => {
            let mut m = load(tx, main_id)?;
            let f = lay(&mut m, main_id, &p, page_id, if view { &ALL } else { &[] });
            save(tx, main_id, &m)?;
            f
        }
        // Not laid yet: its lines come with its first reading.
        None => Value::Null,
    };
    tx.execute(
        &format!(
            "INSERT INTO bill_page (id, page_id, main_id, page_no, kind, filled, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, {NOW_SQL}, {NOW_SQL})"
        ),
        params![new_id(), page_id, main_id, no, if view { "view" } else { "page" }, filled.to_string()],
    )?;
    Ok(())
}

fn take_out(tx: &Transaction, main_id: &str, p: &Page) -> R<()> {
    let mut m = load(tx, main_id)?;
    lift(&mut m, &p.id, &p.filled, &[]);
    // Picks that say nothing may point past the last line now.
    let n = m
        .details
        .get("items")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if let Some(a) = m.details.get_mut("assign").and_then(Value::as_array_mut) {
        a.retain(|x| x["line"].as_u64().is_some_and(|l| (l as usize) < n));
    }
    save(tx, main_id, &m)?;
    tx.execute(
        &format!(
            "UPDATE bill_page SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        [&p.row],
    )?;
    // What this page gave first, another page may give now.
    lay_fields_again(tx, main_id)
}

/// Pages fill the fields that are empty now (after another page left).
fn lay_fields_again(tx: &Transaction, main_id: &str) -> R<()> {
    for p in pages(tx, main_id)? {
        let Some(c) = page_content(tx, &p.id)? else {
            continue;
        };
        let mut m = load(tx, main_id)?;
        let new = lay(&mut m, main_id, &c, &p.id, &ALL);
        let new = new.as_object().cloned().unwrap_or_default();
        if new.is_empty() {
            continue;
        }
        save(tx, main_id, &m)?;
        let mut filled = p.filled.as_object().cloned().unwrap_or_default();
        filled.extend(new);
        set_filled(tx, &p.row, &Value::Object(filled))?;
    }
    Ok(())
}

/// A bill that got its total from a page looks for its payment.
fn relink(tx: &Transaction, id: &str) -> R<()> {
    bill::find_payment(tx, id)?;
    Ok(())
}

/// `bill.separate`: this photo is a bill of its own again. The pair is not
/// suggested again.
pub fn separate(tx: &Transaction, a: &bill::BillId) -> R<Value> {
    let main =
        main_of(tx, &a.id)?.ok_or_else(|| rejected("this photo is not part of another bill"))?;
    let m = load(tx, &main)?;
    let whole = m.details.get("assign_whole").is_some_and(Value::is_object);
    if let Some(n) = first_line(&m, &a.id)
        && (whole || picked_from(tx, &main, &m.details, n)?)
    {
        return Err(rejected(
            "this bill is split and the split uses lines of this photo; change the split first",
        ));
    }
    let page = pages(tx, &main)?
        .into_iter()
        .find(|p| p.id == a.id)
        .ok_or_else(|| rejected("this photo is not part of another bill"))?;
    take_out(tx, &main, &page)?;
    mark(tx, &main, &a.id)?;
    Ok(json!({ "id": a.id, "main_id": main }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotSame {
    pub a_id: String,
    pub b_id: String,
}

fn mark(tx: &Transaction, a: &str, b: &str) -> R<()> {
    let (a, b) = core::pair_key(a, b);
    let known: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM bill_not_same WHERE a_id = ?1 AND b_id = ?2 AND deleted_at IS NULL)",
        params![a, b],
        |r| r.get(0),
    )?;
    if !known {
        tx.execute(
            &format!(
                "INSERT INTO bill_not_same (id, a_id, b_id, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, {NOW_SQL}, {NOW_SQL})"
            ),
            params![new_id(), a, b],
        )?;
    }
    Ok(())
}

/// `bill.not_same`: these two are not one order; never ask again.
pub fn not_same(tx: &Transaction, a: &NotSame) -> R<Value> {
    if a.a_id == a.b_id {
        return Err(rejected("name two bills"));
    }
    link_of(tx, &a.a_id)?;
    link_of(tx, &a.b_id)?;
    mark(tx, &a.a_id, &a.b_id)?;
    Ok(json!({ "a_id": a.a_id, "b_id": a.b_id }))
}

/// A bill was read. A page: the main bill takes its new content. A main bill:
/// its pages are laid over the new reading. True when it is a page (it has no
/// payment of its own to look for).
/// `own`: the new reading itself gave this field.
pub(crate) fn on_read(tx: &Transaction, id: &str, own: &dyn Fn(&str) -> bool) -> R<bool> {
    if let Some(main) = main_of(tx, id)? {
        let Some(c) = page_content(tx, id)? else {
            return Ok(true);
        };
        let Some(p) = pages(tx, &main)?.into_iter().find(|p| p.id == id) else {
            return Ok(true);
        };
        let mut m = load(tx, &main)?;
        let (held, money) = settled(tx, &main, &m, &p)?;
        let mut kept = Map::new();
        let mut old = p.filled.as_object().cloned().unwrap_or_default();
        if money {
            for k in MONEY {
                if let Some(v) = old.remove(k) {
                    kept.insert(k.into(), v);
                }
            }
        }
        lift(&mut m, id, &Value::Object(old), &held);
        let mut filled = lay(&mut m, &main, &c, id, &held);
        for (k, v) in kept {
            filled[&k] = v;
        }
        add_gave(&mut filled, &p.filled);
        save(tx, &main, &m)?;
        set_filled(tx, &p.row, &filled)?;
        relink(tx, &main)?;
        return Ok(true);
    }
    for p in pages(tx, id)? {
        if let Some(c) = page_content(tx, &p.id)? {
            let mut m = load(tx, id)?;
            let (held, _) = settled(tx, id, &m, &p)?;
            let mut filled = lay(&mut m, id, &c, &p.id, &held);
            // A field the new reading did not give is still the page's.
            for (k, v) in p.filled.as_object().into_iter().flatten() {
                if !own(k) && m.columns.get(k).or_else(|| m.details.get(k)) == Some(v) {
                    filled[k] = v.clone();
                }
            }
            add_gave(&mut filled, &p.filled);
            save(tx, id, &m)?;
            set_filled(tx, &p.row, &filled)?;
        }
    }
    Ok(false)
}

/// A bill is about to be removed: a page leaves its main bill, a main bill
/// frees its pages, and nothing keeps pointing at the bill.
pub(crate) fn on_remove(tx: &Transaction, id: &str) -> R<()> {
    if main_of(tx, id)?.is_some() {
        separate(tx, &bill::BillId { id: id.into() })?;
    }
    for t in [
        "bill_page SET deleted_at = {now}, updated_at = {now} WHERE main_id = ?1",
        "bill_not_same SET deleted_at = {now}, updated_at = {now} WHERE (a_id = ?1 OR b_id = ?1)",
        "delivery SET deleted_at = {now}, updated_at = {now} WHERE bill_id = ?1",
    ] {
        tx.execute(
            &format!(
                "UPDATE {} AND deleted_at IS NULL",
                t.replace("{now}", NOW_SQL)
            ),
            [id],
        )?;
    }
    Ok(())
}

/// Each main bill's pages, in order: `{id, kind, state, merchant}`.
pub fn of_mains(conn: &Connection) -> crate::Result<HashMap<String, Vec<Value>>> {
    let mut st = conn.prepare_cached(
        "SELECT p.main_id, p.page_id, p.kind, b.state, b.error FROM bill_page p JOIN bill b ON b.id = p.page_id \
         WHERE p.deleted_at IS NULL AND b.deleted_at IS NULL ORDER BY p.main_id, p.page_no, p.id",
    )?;
    let mut out: HashMap<String, Vec<Value>> = HashMap::new();
    let mut q = st.query([])?;
    while let Some(r) = q.next()? {
        out.entry(r.get(0)?).or_default().push(json!({
            "id": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?,
            "state": r.get::<_, String>(3)?, "error": r.get::<_, Option<String>>(4)?,
        }));
    }
    Ok(out)
}

/// What a second photo gives a bill, before (or while) it joins:
/// `what` is `more` (new items), `same` (the same items again), `info` (only
/// fields the bill lacks) or `picture`; `items` counts the new ones; `ask` holds
/// both sides of the lines only the local model can tell apart.
pub fn adds(
    conn: &Connection,
    main_id: &str,
    page_id: &str,
    same: &[String],
) -> crate::Result<Value> {
    let read = |id: &str| -> crate::Result<Content> {
        load(conn, id).map_err(|_| crate::Error::Invalid("a bill could not be read".into()))
    };
    let (main, page) = (read(main_id)?, read(page_id)?);
    Ok(gives(&main, main_id, &page, same))
}

/// Like [`adds`], for a reading that is not saved yet.
pub fn adds_new(
    conn: &Connection,
    main_id: &str,
    page_id: &str,
    details: &Value,
) -> crate::Result<Value> {
    let mut main = load(conn, main_id)
        .map_err(|_| crate::Error::Invalid("a bill could not be read".into()))?;
    // Its own older lines leave first: they are no answer to the question.
    lift(&mut main, page_id, &Value::Null, &[]);
    let page = Content {
        columns: Map::new(),
        details: details.as_object().cloned().unwrap_or_default(),
    };
    Ok(gives(&main, main_id, &page, &[]))
}

fn gives(main: &Content, main_id: &str, page: &Content, same: &[String]) -> Value {
    let (have, new) = (item_lines(main), item_lines(page));
    let mut known = same_lines(page, main_id);
    known.extend(same.iter().map(|n| core::key(n)));
    let full = adds_up(main, page);
    let items = core::missing(&have, &new, &known, full).len();
    let unsure: Vec<&Line> = core::compare(&have, &new)
        .into_iter()
        .zip(&new)
        .filter(|(f, l)| *f == core::Fit::Unsure && !full && !known.contains(&l.name))
        .map(|(_, l)| l)
        .collect();
    let lacks = |m: &Map<String, Value>, p: &Map<String, Value>, keys: &[&str]| {
        keys.iter().any(|k| empty(m.get(*k)) && !empty(p.get(*k)))
    };
    let info = lacks(&main.columns, &page.columns, &COLUMNS)
        || lacks(&main.details, &page.details, &DETAILS);
    let what = match (items, new.is_empty()) {
        (1.., _) => "more",
        _ if info => "info",
        (_, false) => "same",
        _ if empty(page.columns.get("total_minor")) => "picture",
        _ => "same",
    };
    let line =
        |l: &Line| json!({ "name": l.name, "amount": l.amount_minor.map(|m| m as f64 / 100.0) });
    let ask = (!unsure.is_empty()).then(|| {
        json!({
            "bill": have.iter().map(line).collect::<Vec<_>>(),
            "photo": unsure.iter().map(|l| line(l)).collect::<Vec<_>>(),
        })
    });
    json!({ "what": what, "items": items, "ask": ask })
}

/// Every photo of a bill: its own, then its pages.
pub fn photos(main: &Connection, blobs: &Connection, id: &str) -> crate::Result<Vec<Vec<u8>>> {
    let ids: Vec<String> = main
        .prepare(
            "SELECT ?1 UNION ALL SELECT * FROM (SELECT page_id FROM bill_page \
             WHERE main_id = ?1 AND deleted_at IS NULL ORDER BY page_no, id)",
        )?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for id in ids {
        out.extend(crate::bill::photo(main, blobs, &id)?.map(|(_, b)| b));
    }
    Ok(out)
}

/// Bills that look like one order, for the "Same order?" question.
pub fn suggest(conn: &Connection) -> crate::Result<Vec<Value>> {
    let not: HashSet<(String, String)> = conn
        .prepare("SELECT a_id, b_id FROM bill_not_same WHERE deleted_at IS NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let seen: Vec<core::Seen> = conn
        .prepare(
            "SELECT b.id, b.bill_on, coalesce(nullif(json_extract(b.details, '$.platform'), ''), b.merchant, ''), \
             CAST(json_extract(b.details, '$.order_id') AS TEXT), b.total_minor, \
             (SELECT count(*) FROM d_bill_item i WHERE i.bill_id = b.id), \
             CASE WHEN b.link_state = 'linked' THEN b.txn_id END, \
             coalesce(json_extract(b.details, '$.time'), ''), \
             CASE WHEN json_extract(b.details, '$.import_key') IS NULL THEN CAST(strftime('%s', b.created_at) AS INTEGER) END \
             FROM bill b WHERE b.deleted_at IS NULL AND b.state = 'read' AND b.filed_as IS NOT 'ignored' \
             AND coalesce(json_extract(b.details, '$.kind'), 'bill') = 'bill' \
             AND NOT EXISTS (SELECT 1 FROM bill_page p WHERE p.page_id = b.id AND p.deleted_at IS NULL) \
             ORDER BY b.created_at DESC, b.id LIMIT 500",
        )?
        .query_map([], |r| {
            Ok(core::Seen {
                id: r.get(0)?,
                day: r.get(1)?,
                shop: r.get(2)?,
                order_id: r.get(3)?,
                has_total: r.get::<_, Option<i64>>(4)?.is_some(),
                total_minor: r.get(4)?,
                items: r.get::<_, i64>(5)? as usize,
                txn_id: r.get(6)?,
                time: r.get(7)?,
                added: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(core::suggest(&seen, &not)
        .into_iter()
        .map(|p| json!({ "id": p.main, "page_id": p.page, "same_id": p.same_id }))
        .collect())
}
