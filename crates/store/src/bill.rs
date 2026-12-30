//! Bills (build step 15, `docs/FEATURES.md`): a photographed bill, what the
//! local reader found on it (`readers/`, pwread), and the payment it belongs to.
//!
//! The photo goes to blobs.db, keyed by its SHA-256. The bill row is in
//! main.db, so it has history and undo like every user fact. After a read,
//! the core matcher (`pennywise_core::bill`) links the bill to its payment
//! when it is sure, or suggests the best payment.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::bill as core;
use pennywise_core::bill_kind::Kind;
use pennywise_core::calendar::Date;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

pub const MIMES: &[&str] = &["image/jpeg", "image/png", "image/webp"];

/// Save a bill photo in blobs.db (once per content). Returns its id.
pub fn put_photo(blobs: &Connection, bytes: &[u8], mime: &str) -> crate::Result<String> {
    let id: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    blobs.execute(
        &format!(
            "INSERT OR IGNORE INTO blob (id, mime, size, bytes, created_at) VALUES (?1, ?2, ?3, ?4, {NOW_SQL})"
        ),
        params![id, mime, bytes.len() as i64, bytes],
    )?;
    Ok(id)
}

/// A bill's photo: (mime, bytes).
pub fn photo(
    main: &Connection,
    blobs: &Connection,
    bill_id: &str,
) -> crate::Result<Option<(String, Vec<u8>)>> {
    let blob: Option<String> = main
        .query_row(
            "SELECT blob_id FROM bill WHERE id = ?1 AND deleted_at IS NULL",
            [bill_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(blob) = blob else { return Ok(None) };
    Ok(blobs
        .query_row("SELECT mime, bytes FROM blob WHERE id = ?1", [blob], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?)
}

/// The small copy of a bill's photo: (the photo's id, the JPEG). No JPEG: not made yet. An empty one:
/// the photo itself serves.
pub fn small_photo(
    main: &Connection,
    blobs: &Connection,
    bill_id: &str,
) -> crate::Result<Option<(String, Option<Vec<u8>>)>> {
    let blob: Option<String> = main
        .query_row(
            "SELECT blob_id FROM bill WHERE id = ?1 AND deleted_at IS NULL",
            [bill_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(blob) = blob else { return Ok(None) };
    let jpeg = blobs
        .query_row(
            "SELECT jpeg FROM blob_small WHERE blob_id = ?1",
            [&blob],
            |r| r.get(0),
        )
        .optional()?;
    Ok(Some((blob, jpeg)))
}

pub fn put_small(blobs: &Connection, blob_id: &str, jpeg: &[u8]) -> crate::Result<()> {
    blobs.execute(
        "INSERT INTO blob_small (blob_id, jpeg) VALUES (?1, ?2) ON CONFLICT (blob_id) DO NOTHING",
        params![blob_id, jpeg],
    )?;
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Add {
    pub blob_id: String,
    pub mime: String,
    /// The payment the user added this bill to, if any.
    #[serde(default)]
    pub txn_id: Option<String>,
    /// When the camera took the photo ("2026-12-22 19:51:34"), if the file says so.
    #[serde(default)]
    pub taken: Option<String>,
    /// That is only the date of the file, which a download changes.
    #[serde(default)]
    pub taken_weak: bool,
    /// The items this device read on the photo before it came (names as the user split them):
    /// the reader is told, so that one item keeps one name.
    #[serde(default)]
    pub seen: Vec<Seen>,
}

/// One line that the device read: its name and amount.
#[derive(Debug, Deserialize, serde::Serialize)]
pub struct Seen {
    pub d: String,
    pub a: f64,
}

fn live_txn(tx: &Transaction, id: &str) -> R<()> {
    let ok: bool = tx.query_row(
        "SELECT count(*) > 0 FROM txn WHERE id = ?1 AND deleted_at IS NULL",
        [id],
        |r| r.get(0),
    )?;
    if ok {
        Ok(())
    } else {
        Err(rejected("that payment no longer exists"))
    }
}

/// `bill.add` (the server, after an upload): a bill waiting for the reader.
pub fn add(tx: &Transaction, a: &Add) -> R<Value> {
    if !MIMES.contains(&a.mime.as_str()) {
        return Err(rejected("a bill is a JPEG, PNG or WebP photo"));
    }
    if a.blob_id.len() != 64 {
        return Err(rejected("bad photo id"));
    }
    if let Some(t) = &a.txn_id {
        live_txn(tx, t)?;
    }
    let id = new_id();
    let (state, source) = match a.txn_id {
        Some(_) => ("linked", Some("user")),
        None => ("none", None),
    };
    let mut d = serde_json::Map::new();
    if let Some(t) = a
        .taken
        .as_deref()
        .filter(|t| t.get(..10).and_then(Date::parse).is_some())
    {
        d.insert("taken".into(), json!(t));
        if a.taken_weak {
            d.insert("taken_weak".into(), json!(true));
        }
    }
    let seen: Vec<Value> = a
        .seen
        .iter()
        .filter(|s| s.a.is_finite() && !s.d.trim().is_empty())
        .take(80)
        .map(|s| json!({ "d": s.d.trim().chars().take(80).collect::<String>(), "a": s.a }))
        .collect();
    if !seen.is_empty() {
        d.insert("seen".into(), Value::Array(seen));
    }
    let details = (!d.is_empty()).then(|| Value::Object(d).to_string());
    tx.execute(
        &format!(
            "INSERT INTO bill (id, blob_id, mime, state, txn_id, link_state, certainty, source, details, created_at, updated_at) \
             VALUES (?1, ?2, ?3, 'reading', ?4, ?5, ?6, ?7, ?8, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, a.blob_id, a.mime, a.txn_id, state, a.txn_id.as_ref().map(|_| 3), source, details],
    )?;
    Ok(json!({ "id": id }))
}

/// What the reader found (`pwread`'s bill line), as the server passes it on.
#[derive(Debug, Deserialize)]
pub struct Read {
    pub id: String,
    #[serde(default)]
    pub merchant: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub total: Option<f64>,
    #[serde(default)]
    pub tax_total: Option<f64>,
    /// Items, taxes, fees and the reader's category, kept as they came.
    #[serde(default)]
    pub details: Option<Value>,
}

fn minor(rupees: Option<f64>) -> Option<i64> {
    rupees
        .filter(|r| r.is_finite() && r.abs() < 1e9)
        .map(|r| (r * 100.0).round() as i64)
}

/// `bill.read` (the server, when the reader is done): keep what it found and
/// link the bill when the matcher is sure.
pub fn read(tx: &Transaction, a: &Read) -> R<Value> {
    let (link_state, _) = live_bill(tx, &a.id)?;
    let merchant = a
        .merchant
        .as_deref()
        .map(|m| m.chars().take(120).collect::<String>());
    let day = a
        .date
        .as_deref()
        .and_then(|d| Date::parse(d.get(..10).unwrap_or(d)));
    let total = minor(a.total).filter(|t| *t >= 0);
    let was_found_by = found_by(tx, &a.id)?;
    // What the user set on the bill before it was read again stays.
    let old: Option<String> =
        tx.query_row("SELECT details FROM bill WHERE id = ?1", [&a.id], |r| {
            r.get(0)
        })?;
    let old: Value = old
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let mut typed: Vec<&str> = old
        .get("edited")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    // Picks and a split go by line number and by these amounts: they stay.
    // A checked and locked month keeps its amounts and categories as well.
    let locked = in_locked_period(tx, &a.id)?;
    if had_content(&old) && (locked || crate::bill_page::has_picks(tx, &a.id)?) {
        typed.extend(MONEY);
    }
    if locked {
        typed.push("category");
    }
    // A read that found no total keeps the one the bill had (another kind of
    // photo may have none); one that found no item either says nothing at all.
    let new = |k: &str| filled(a.details.as_ref().and_then(|d| d.get(k)));
    let no_total = total.is_none() && !BLOCKS.iter().any(|k| new(k));
    let poor = no_total && !new("items");
    // The items go (it is another kind of photo): the category they gave stays.
    let of_items = if new("items") || !filled(old.get("items")) {
        None
    } else {
        category_of_items(tx, &a.id, &old)?
    };
    let details = a
        .details
        .clone()
        .or_else(|| old.is_object().then(|| json!({})))
        .map(|mut d| {
            if let Some(m) = d.as_object_mut() {
                for k in KEPT.iter().chain(typed.iter()) {
                    match old.get(k) {
                        Some(v) => {
                            m.insert(k.to_string(), v.clone());
                        }
                        // Typed empty: the reader does not fill it again.
                        None if !KEPT.contains(k) && !COLUMNS.contains(k) => {
                            m.remove(*k);
                        }
                        None => {}
                    }
                }
                for k in READER.iter().filter(|_| poor).chain(["category"].iter()) {
                    if !filled(m.get(*k))
                        && let Some(v) = old.get(*k)
                    {
                        m.insert(k.to_string(), v.clone());
                    }
                }
                if let Some(c) = &of_items
                    && !filled(m.get("items"))
                {
                    m.insert("category".into(), c.clone());
                }
                // The kind the user chose, also when the reader did not know it.
                if let Some(k) = m.get("kind_set").filter(|k| k.is_string()).cloned() {
                    m.insert("kind".into(), k);
                    m.insert("kind_sure".into(), json!(true));
                }
            }
            d
        })
        .map(|d| d.to_string())
        .filter(|s| s.len() < 8_000_000);
    tx.execute(
        &format!(
            "UPDATE bill SET state = 'read', error = NULL, \
             merchant = CASE WHEN ?7 THEN merchant ELSE coalesce(?2, merchant) END, \
             bill_on = CASE WHEN ?8 THEN bill_on ELSE coalesce(?3, bill_on) END, \
             total_minor = CASE WHEN ?9 THEN total_minor ELSE ?4 END, \
             tax_minor = CASE WHEN ?10 THEN tax_minor ELSE ?5 END, details = ?6, updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        params![
            a.id,
            merchant,
            day.map(|d| d.to_string()),
            total,
            minor(a.tax_total),
            details,
            typed.contains(&"merchant"),
            typed.contains(&"date"),
            typed.contains(&"total") || no_total,
            typed.contains(&"tax_total") || poor
        ],
    )?;
    drop_moved_photos(tx, &a.id, &old)?;
    let gave = |k: &str| match k {
        "merchant" => merchant.is_some(),
        "bill_on" => day.is_some(),
        "total_minor" => total.is_some(),
        "tax_minor" => a.tax_total.is_some(),
        k => new(k),
    };
    if crate::bill_page::on_read(tx, &a.id, &gave)? {
        return Ok(json!({ "id": a.id, "link": "page" }));
    }
    if link_state == "linked" {
        // The app chose that payment for a dashboard, by its day alone. It is a bill now: its total tells.
        // With no total nothing better can be found, so the payment stays.
        let guessed = old["trip"].is_object()
            && !new("trip")
            && !locked
            && tx.query_row(
                "SELECT source IS 'auto' AND total_minor IS NOT NULL FROM bill WHERE id = ?1",
                [&a.id],
                |r| r.get(0),
            )?;
        if !guessed {
            return Ok(json!({ "id": a.id, "link": "kept" }));
        }
        put_link(tx, &a.id, "none", None)?;
    }
    let state = if link_state == "rejected" && found_by(tx, &a.id)? != was_found_by {
        look_again(tx, &a.id)?
    } else {
        find_payment(tx, &a.id)?
    };
    Ok(json!({ "id": a.id, "link": state }))
}

/// The bill's payment is in a month the user checked and locked.
pub(crate) fn in_locked_period(tx: &Transaction, id: &str) -> R<bool> {
    Ok(tx.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM bill b JOIN txn t ON t.id = b.txn_id \
             WHERE b.id = ?1 AND b.link_state = 'linked' AND NOT ({}))",
            crate::lock::NOT_LOCKED
        ),
        [id],
        |r| r.get(0),
    )?)
}

/// The reader said something about this photo already (it may be read again now).
pub(crate) fn was_read(conn: &Connection, id: &str) -> R<bool> {
    read_before(conn, id, false)
}

/// The same by what it says only, not by its state.
pub(crate) fn has_reading(conn: &Connection, id: &str) -> R<bool> {
    read_before(conn, id, true)
}

fn read_before(conn: &Connection, id: &str, only_content: bool) -> R<bool> {
    let b: Option<(String, Option<String>, bool)> = conn
        .query_row(
            "SELECT state, details, coalesce(merchant, bill_on, total_minor) IS NOT NULL FROM bill \
             WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(b.is_some_and(|(state, d, columns)| {
        (state == "read" && !only_content)
            || columns
            || d.and_then(|d| serde_json::from_str(&d).ok())
                .is_some_and(|d| had_content(&d))
    }))
}

/// The category a linked bill's items give its payment, as the reader writes one.
fn category_of_items(tx: &Transaction, id: &str, d: &Value) -> R<Option<Value>> {
    let txn: Option<String> = tx.query_row(
        "SELECT CASE WHEN link_state = 'linked' THEN txn_id END FROM bill WHERE id = ?1",
        [id],
        |r| r.get(0),
    )?;
    Ok(match txn {
        Some(t) => crate::derive::category_named(tx, &t, d)?
            .map(|(_, c, s)| json!({ "category": c, "subcategory": s })),
        None => None,
    })
}

/// `bill.reading` (the server): the photo is about to be read again.
pub fn reading(tx: &Transaction, a: &BillId) -> R<Value> {
    live_bill(tx, &a.id)?;
    tx.execute(
        &format!(
            "UPDATE bill SET state = 'reading', error = NULL, updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        [&a.id],
    )?;
    Ok(json!({ "id": a.id }))
}

/// What a payment is found by: another kind, day or total is another question.
fn found_by(tx: &Transaction, id: &str) -> R<(String, Option<String>, Option<i64>)> {
    // The kind in the details can be new already: the last reading's block tells.
    Ok(tx.query_row(
        "SELECT coalesce(json_extract(details, '$.kind'), 'bill') || (json_type(details, '$.upi') IS NOT NULL), \
         bill_on, total_minor FROM bill WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?)
}

/// The user said no to a payment, and the bill says something else now: look
/// for another one, but only suggest it. Nothing found: the no stays.
fn look_again(tx: &Transaction, id: &str) -> R<&'static str> {
    tx.execute_batch("SAVEPOINT look_again")?;
    tx.execute(
        "UPDATE bill SET link_state = 'none', source = NULL WHERE id = ?1",
        [id],
    )?;
    find_payment(tx, id)?;
    let found: Option<String> =
        tx.query_row("SELECT txn_id FROM bill WHERE id = ?1", [id], |r| r.get(0))?;
    // Back to before, with what a link brings along; the find is only a hint.
    tx.execute_batch("ROLLBACK TO look_again; RELEASE look_again")?;
    match found {
        Some(t) => put_link(tx, id, "suggested", Some((&t, 2))),
        None => Ok("rejected"),
    }
}

/// Look for the payment of one read bill, unless the user settled that already
/// (a "not this payment" is an answer too: the user links it from then on).
/// Each kind of photo has its own rule ([`crate::bill_kind`]).
pub(crate) fn find_payment(tx: &Transaction, id: &str) -> R<&'static str> {
    type Found = (
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let b: Option<Found> = tx
        .query_row(
            "SELECT total_minor, bill_on, merchant, rejected_txn_id, json_extract(details, '$.kind') FROM bill \
             WHERE id = ?1 AND deleted_at IS NULL AND state = 'read' \
             AND link_state <> 'linked' AND filed_as IS NULL \
             AND NOT (link_state = 'rejected' AND source IS 'user')",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    let Some((total, day, merchant, rejected, kind)) = b else {
        return Ok("none");
    };
    let day = day.as_deref().and_then(Date::parse);
    let kind = Kind::of(kind.as_deref());
    if kind != Kind::Bill
        && let Some(p) = crate::bill_kind::find(
            tx,
            id,
            kind,
            total,
            day,
            merchant.as_deref(),
            rejected.as_deref(),
        )?
    {
        return set_link(tx, id, Some(&p));
    }
    match (kind, total) {
        // A movie ticket can be bought at the counter like any bill.
        (Kind::Bill | Kind::Movie, Some(total)) => link_one(tx, id, total, day, merchant, rejected),
        (Kind::Bill | Kind::Movie, None) => Ok("none"),
        _ => set_link(tx, id, None),
    }
}

/// Write what a kind's rule found: a sure payment is linked, else suggested.
fn set_link(
    tx: &Transaction,
    id: &str,
    p: Option<&pennywise_core::bill_kind::Pick>,
) -> R<&'static str> {
    match p {
        Some(p) if p.sure => put_link(tx, id, "linked", Some((&p.txn_id, 3))),
        Some(p) => put_link(tx, id, "suggested", Some((&p.txn_id, 2))),
        None => put_link(tx, id, "none", None),
    }
}

/// Save what the app found for a bill. Every import looks again at each bill
/// that waits: the same answer writes nothing, or the log would show those
/// payments as changed by every import.
pub(crate) fn put_link(
    tx: &Transaction,
    id: &str,
    state: &'static str,
    found: Option<(&str, i64)>,
) -> R<&'static str> {
    tx.execute(
        &format!(
            "UPDATE bill SET link_state = ?2, txn_id = ?3, certainty = ?4, source = ?5, updated_at = {NOW_SQL} \
             WHERE id = ?1 AND (link_state IS NOT ?2 OR txn_id IS NOT ?3 OR certainty IS NOT ?4 OR source IS NOT ?5)"
        ),
        params![
            id,
            state,
            found.map(|f| f.0),
            found.map(|f| f.1),
            found.map(|_| "auto")
        ],
    )?;
    if state == "linked" {
        after_link(tx, id)?;
    }
    Ok(state)
}

/// The payment of one read bill: the same amount on the nearest day is linked,
/// else the best guess is suggested. A bill whose date finds nothing is tried
/// with the day its photo was taken, and last its exact amount on any day
/// within [`WIDE_DAYS`] is suggested.
fn link_one(
    tx: &Transaction,
    id: &str,
    total: i64,
    day: Option<Date>,
    merchant: Option<String>,
    rejected_txn: Option<String>,
) -> R<&'static str> {
    let d = bill_details(tx, id)?;
    let mut b = core::Bill {
        total_minor: total,
        day,
        merchant,
        fuel: d["fuel"].is_object(),
    };
    // A camera clock that was never set says nothing.
    let date = |k: &str| {
        d[k].as_str()
            .and_then(|t| t.get(..10))
            .filter(|t| *t >= "2015")
            .and_then(Date::parse)
    };
    // A pump's slip says its own day. The day the user typed is still the first.
    let typed = d["edited"]
        .as_array()
        .is_some_and(|a| a.iter().any(|x| x == "date"));
    let first = date("printed_on").filter(|_| b.fuel && !typed);
    let mut days: Vec<Date> = Vec::new();
    for x in [first, day, date("printed_on"), date("taken")]
        .into_iter()
        .flatten()
    {
        if !days.contains(&x) {
            days.push(x);
        }
    }
    // The card number printed on a pump's slip: one of the user's own cards paid, and no other.
    let card = match d["fuel"]["card"].as_str() {
        Some(l4) => tx
            .query_row(
                "SELECT last4 FROM account WHERE last4 = ?1 AND deleted_at IS NULL LIMIT 1",
                [l4],
                |r| r.get::<_, String>(0),
            )
            .optional()?,
        None => None,
    };
    let b_fuel = b.fuel;
    let look = |day: Option<Date>, around: i64| -> R<Vec<Cand>> {
        let mut c = candidates(tx, day, around)?;
        c.retain(|t| Some(&t.txn.id) != rejected_txn.as_ref());
        if let Some(l4) = &card {
            c.retain(|t| t.last4.as_ref() == Some(l4));
        }
        if b_fuel {
            c.retain(|t| pump_took(&t.txn, total));
        }
        Ok(c)
    };
    let free = |c: &[Cand]| -> Vec<core::Txn> {
        c.iter().filter(|t| t.free).map(|t| t.txn.clone()).collect()
    };
    // Pennywise 1's strict rules first (only payments with no bill, not transfers).
    let mut seen = None;
    // The slip says its day: a payment of the photo's day can be the next fill, so it is only a question.
    let mut other_day = None;
    for x in &days {
        let txns = look(Some(*x), core::MAX_DAYS)?;
        b.day = Some(*x);
        if let Some((t, how)) = core::strict_pick(&b, &free(&txns)) {
            if first.is_some_and(|f| f != *x) {
                other_day.get_or_insert(t.to_string());
                continue;
            }
            tx.execute(
                &format!(
                    "UPDATE bill SET link_state = 'linked', txn_id = ?2, certainty = 3, source = 'auto', \
                     details = json_set(coalesce(details, '{{}}'), '$.linked_by', ?3), updated_at = {NOW_SQL} \
                     WHERE id = ?1"
                ),
                params![id, t, how],
            )?;
            after_link(tx, id)?;
            return Ok("linked");
        }
        seen.get_or_insert(txns);
    }
    b.day = days.first().copied();
    let txns = match seen {
        Some(t) => t,
        None => look(None, 0)?,
    };
    let txns: Vec<core::Txn> = txns.into_iter().map(|t| t.txn).collect();
    let ranked = core::rank(&b, &txns);
    if let Some(t) = core::auto_pick(&ranked) {
        return put_link(tx, id, "linked", Some((t, 3)));
    }
    let exact = |t: &str| {
        txns.iter()
            .any(|x| x.id == t && -x.amount_minor == b.total_minor)
    };
    if let Some((t, s)) = ranked.first()
        && exact(t)
    {
        return put_link(tx, id, "suggested", Some((t, core::certainty(*s).into())));
    }
    if let Some(t) = &other_day {
        return put_link(tx, id, "suggested", Some((t, 1)));
    }
    // The exact amount further away says more than another amount near by. Not for petrol: the
    // same round amount is paid at every fill.
    for x in days.iter().filter(|_| !b_fuel) {
        let far = free(&look(Some(*x), WIDE_DAYS)?);
        if let Some(t) = core::nearest_exact(total, *x, WIDE_DAYS, far.iter()) {
            return put_link(tx, id, "suggested", Some((&t.id, 1)));
        }
    }
    match ranked.first() {
        Some((t, s)) => put_link(tx, id, "suggested", Some((t, core::certainty(*s).into()))),
        None => put_link(tx, id, "none", None),
    }
}

/// A pump's slip is paid to the paisa, rounded to the rupee, or with the card's surcharge on it.
fn pump_took(t: &core::Txn, total: i64) -> bool {
    (-t.amount_minor - total).abs() <= 50
        || (t.card && pennywise_core::fuel::with_surcharge(-t.amount_minor, total))
}

/// How far from its day a bill's exact amount is still worth a question.
const WIDE_DAYS: i64 = 60;

/// Why bills still wait for a payment: how many of each reason, for the log.
/// No amount, name or id is in it.
pub fn why_waiting(conn: &Connection) -> crate::Result<Vec<(String, i64)>> {
    let same = "FROM txn t WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' \
                AND t.amount_minor = -b.total_minor";
    let mut st = conn.prepare(&format!(
        "SELECT kind || ', ' || why, count(*) FROM (SELECT coalesce(json_extract(b.details, '$.kind'), 'bill') kind, CASE \
          WHEN b.total_minor IS NULL THEN 'no total' \
          WHEN b.link_state = 'suggested' THEN 'suggested' \
          WHEN b.link_state = 'rejected' THEN 'the user said no' \
          WHEN NOT EXISTS (SELECT 1 {same}) THEN 'no payment of this amount' \
          WHEN b.bill_on IS NULL THEN 'no date' \
          WHEN NOT EXISTS (SELECT 1 {same} AND abs(julianday(t.booked_on) - julianday(b.bill_on)) <= 5) THEN 'the amount only on far days' \
          WHEN NOT EXISTS (SELECT 1 {same} AND abs(julianday(t.booked_on) - julianday(b.bill_on)) <= 5 \
            AND NOT EXISTS (SELECT 1 FROM bill o WHERE o.txn_id = t.id AND o.link_state = 'linked' AND o.deleted_at IS NULL)) THEN 'the payment has a bill' \
          ELSE 'other' END why \
         FROM bill b WHERE b.deleted_at IS NULL AND b.state = 'read' AND b.link_state <> 'linked' AND b.filed_as IS NULL \
         AND NOT EXISTS (SELECT 1 FROM bill_page p WHERE p.page_id = b.id AND p.deleted_at IS NULL)) \
         GROUP BY 1 ORDER BY 2 DESC"
    ))?;
    Ok(st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?)
}

/// After new payments arrive: bills read before their payment came in find
/// it now. Only bills not linked by hand and not yet linked are looked at.
pub fn scan(tx: &Transaction) -> R<i64> {
    let waiting: Vec<String> = tx
        .prepare(
            "SELECT id FROM bill WHERE deleted_at IS NULL AND state = 'read' \
             AND (total_minor IS NOT NULL OR json_extract(details, '$.kind') IN ('salary', 'petrol')) \
             AND link_state IN ('none', 'suggested') AND coalesce(source, 'auto') = 'auto'",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut linked = 0;
    for id in waiting {
        // A joined page has its payment through the main bill.
        if crate::bill_page::main_of(tx, &id)?.is_none() && find_payment(tx, &id)? == "linked" {
            linked += 1;
        }
    }
    Ok(linked)
}

struct Cand {
    txn: core::Txn,
    /// Of its account.
    last4: Option<String>,
    /// No other bill linked to it and not a transfer between own accounts.
    free: bool,
}

/// Money out up to `around` days from the bill's day (the last 30 days when the bill has none).
fn candidates(tx: &Transaction, day: Option<Date>, around: i64) -> R<Vec<Cand>> {
    let (from, to) = match day {
        Some(d) => (
            d.add_days(-around).map(|d| d.to_string()),
            d.add_days(around).map(|d| d.to_string()),
        ),
        None => (None, None),
    };
    let mut st = tx.prepare(
        "SELECT t.id, t.booked_on, t.amount_minor, t.text || ' ' || coalesce(p.name, ''), \
          coalesce(a.kind = 'credit_card', 0), \
          NOT EXISTS (SELECT 1 FROM bill o WHERE o.txn_id = t.id AND o.link_state = 'linked' AND o.deleted_at IS NULL \
           AND coalesce(json_extract(o.details, '$.kind'), 'bill') NOT IN ('upi', 'petrol')) \
          AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE (l.out_txn_id = t.id OR l.in_txn_id = t.id) \
           AND l.state = 'linked' AND l.deleted_at IS NULL), a.last4 \
         FROM txn t JOIN account a ON a.id = t.account_id \
         LEFT JOIN d_txn d ON d.txn_id = t.id AND d.line_no = (SELECT min(x.line_no) FROM d_txn x WHERE x.txn_id = t.id) LEFT JOIN payee p ON p.id = d.payee_id \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' AND t.amount_minor < 0 \
         AND (?1 IS NULL OR t.booked_on BETWEEN ?1 AND ?2) \
         AND (?1 IS NOT NULL OR t.booked_on >= date('now', '-30 days'))",
    )?;
    let rows = st
        .query_map(params![from, to], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, bool>(4)?,
                r.get::<_, bool>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, d, amount_minor, words, card, free, last4)| {
            Date::parse(&d).map(|day| Cand {
                txn: core::Txn {
                    id,
                    day,
                    amount_minor,
                    words,
                    card,
                },
                last4,
                free,
            })
        })
        .collect())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Failed {
    pub id: String,
    pub error: String,
}

/// `bill.failed` (the server): the reader could not read it. A bill that was
/// read before keeps that reading, and the error says why there is no new one.
pub fn failed(tx: &Transaction, a: &Failed) -> R<Value> {
    let msg: String = a.error.chars().take(200).collect();
    let read = was_read(tx, &a.id)?;
    tx.execute(
        &format!("UPDATE bill SET state = ?3, error = ?2, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        params![a.id, msg, if read { "read" } else { "failed" }],
    )?;
    Ok(json!({ "id": a.id }))
}

pub(crate) fn item_name(i: &Value) -> &str {
    i["description"]
        .as_str()
        .or(i["name"].as_str())
        .unwrap_or_default()
}

/// What the reader needs to find a bill's categories without its photo.
pub fn to_classify(conn: &Connection, id: &str) -> crate::Result<Option<Value>> {
    let row: Option<(Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT merchant, details FROM bill WHERE id = ?1 AND deleted_at IS NULL AND state = 'read'",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((merchant, details)) = row else {
        return Ok(None);
    };
    let d: Value = details
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let names: Vec<&str> = d["items"]
        .as_array()
        .map(|a| a.iter().map(item_name).collect())
        .unwrap_or_default();
    Ok(Some(
        json!({ "merchant": merchant, "platform": d["platform"], "time": d["time"], "items": names }),
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Categories {
    pub id: String,
    /// The item names the answer is for, in order.
    pub names: Vec<String>,
    #[serde(default)]
    pub category: Option<Value>,
    /// One category (or null) for each name.
    pub items: Vec<Option<Value>>,
}

/// `bill.categories` (the server): the categories the reader found from the
/// names. Only the reader's own suggestions change; what the user picked
/// (`assign`, `plan`) is kept apart and still wins. An item renamed or moved
/// since the question was asked keeps what it had.
pub fn categories(tx: &Transaction, a: &Categories) -> R<Value> {
    live_bill(tx, &a.id)?;
    if in_locked_period(tx, &a.id)? {
        return Err(rejected("this bill's payment is in a locked period"));
    }
    let mut d = bill_details(tx, &a.id)?;
    if let Some(c) = a.category.as_ref().filter(|c| c["category"].is_string()) {
        d["category"] = c.clone();
    }
    let mut n = 0;
    if let Some(items) = d["items"].as_array_mut() {
        for ((item, name), cat) in items.iter_mut().zip(&a.names).zip(&a.items) {
            if let Some(c) = cat.as_ref().filter(|c| c["category"].is_string())
                && item_name(item) == name
            {
                item["category"] = c.clone();
                n += 1;
            }
        }
    }
    tx.execute(
        &format!("UPDATE bill SET details = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![a.id, d.to_string()],
    )?;
    Ok(json!({ "id": a.id, "items": n }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemPhoto {
    pub line: i64,
    /// The item it was cut for.
    #[serde(default)]
    pub name: Option<String>,
    pub blob_id: String,
    #[serde(default)]
    pub x: Option<i64>,
    #[serde(default)]
    pub y: Option<i64>,
    #[serde(default)]
    pub w: Option<i64>,
    #[serde(default)]
    pub h: Option<i64>,
    #[serde(default)]
    pub confidence: Option<f64>,
    /// The film's poster on a movie ticket: it belongs to no item (`line` is not used).
    #[serde(default)]
    pub poster: bool,
}

/// The picture number of a ticket's poster: above every line, below every `photo_no`.
pub const POSTER: i64 = 999_999;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemPhotos {
    pub id: String,
    pub photos: Vec<ItemPhoto>,
    /// The cutter that looked: odd (pixels) or even (with Mirage). A better one looks once more.
    #[serde(default)]
    pub cut: Option<i64>,
}

/// `bill.item_photos` (the server): the product photos of a bill. Each replaces
/// the one its item had; an item with none found keeps its old one. The bill
/// itself is never written, so an edit can still be undone. The pictures are in
/// blobs.db already.
pub fn item_photos(tx: &Transaction, a: &ItemPhotos) -> R<Value> {
    if a.photos.len() > 200 {
        return Err(rejected("too many photos"));
    }
    live_bill(tx, &a.id)?;
    let d = bill_details(tx, &a.id)?;
    let items = d["items"].as_array().cloned().unwrap_or_default();
    // The names as the item rows have them: the cropper got those.
    let shown: Vec<String> = crate::items::parse(&d).0.into_iter().map(|i| i.1).collect();
    let mut n = 0;
    for p in &a.photos {
        if p.blob_id.len() != 64 || !p.blob_id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(rejected("bad photo id"));
        }
        if p.poster {
            keep_photo(tx, &a.id, POSTER, p)?;
            n += 1;
            continue;
        }
        // The bill may have changed while the pictures were cut.
        let at = usize::try_from(p.line).unwrap_or(usize::MAX);
        let is = |i: usize| match &p.name {
            Some(n) => shown.get(i).is_some_and(|x| x == n),
            None => i < items.len(),
        };
        let mut found = (0..items.len()).filter(|i| is(*i));
        let line = match (is(at), found.next(), found.next()) {
            (true, ..) => at,
            (false, Some(only), None) if p.name.is_some() => only,
            _ => continue,
        };
        // After an edit moved the lines, an item's picture has its own number.
        let key = match items[line]["photo_line"].as_i64() {
            Some(k) if k >= 0 => k,
            Some(_) => photo_no(&shown[line]),
            None => line as i64,
        };
        keep_photo(tx, &a.id, key, p)?;
        n += 1;
    }
    Ok(json!({ "id": a.id, "n": n }))
}

fn keep_photo(tx: &Transaction, bill: &str, key: i64, p: &ItemPhoto) -> R<()> {
    tx.execute(
        &format!(
            "INSERT OR REPLACE INTO d_bill_item_photo (id, bill_id, line, blob_id, x, y, w, h, confidence, made_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, {NOW_SQL})"
        ),
        params![format!("{bill}:{key}"), bill, key, p.blob_id, p.x, p.y, p.w, p.h, p.confidence],
    )?;
    Ok(())
}

/// The number of a picture cut after its item moved: its line number can be
/// another item's picture, so it goes by the item's name.
fn photo_no(name: &str) -> i64 {
    let h = Sha256::digest(name.as_bytes());
    1_000_000 + i64::from(u32::from_be_bytes([h[0], h[1], h[2], h[3]]))
}

/// `bill.repair_items` (once, at unlock): for some hours on 2026-12-24 cutting
/// the pictures of an edited bill wrote its items as one text. The text is whole.
pub fn repair_items(tx: &Transaction) -> R<Value> {
    let n = tx.execute(
        &format!(
            "UPDATE bill SET details = json_set(details, '$.items', json(json_extract(details, '$.items'))), updated_at = {NOW_SQL} \
             WHERE json_type(details, '$.items') = 'text' AND json_valid(json_extract(details, '$.items'))"
        ),
        [],
    )?;
    Ok(json!({ "fixed": n }))
}

/// One item for the cropper: line, name, quantity, amount in rupees.
pub type CropItem = (i64, String, Option<f64>, Option<f64>);

/// What the cropper needs: every item on the bill's own photo (a page's are on another).
pub fn items_for_crop(conn: &Connection, bill_id: &str) -> crate::Result<Vec<CropItem>> {
    let mut st = conn.prepare(
        "SELECT i.line, i.name, i.qty_e6, i.amount_minor FROM d_bill_item i JOIN bill b ON b.id = i.bill_id \
         WHERE i.bill_id = ?1 AND json_extract(b.details, '$.items[' || i.line || '].from') IS NULL ORDER BY i.line",
    )?;
    let rows = st
        .query_map([bill_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<i64>>(2)?.map(|q| q as f64 / 1e6),
                r.get::<_, Option<i64>>(3)?.map(|m| m as f64 / 100.0),
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// What to cut out of a bill's photo: the items of a shop bill, the poster of a
/// movie ticket. Every other kind has no picture.
pub fn cut_kind(conn: &Connection, id: &str) -> crate::Result<String> {
    Ok(conn.query_row(
        "SELECT coalesce(json_extract(details, '$.kind'), 'bill') FROM bill WHERE id = ?1",
        [id],
        |r| r.get(0),
    )?)
}

/// The film of a movie ticket, and the year of its show (else of the bill). `None`: no such bill.
#[allow(clippy::type_complexity)]
pub fn film(conn: &Connection, id: &str) -> crate::Result<Option<(Option<String>, Option<i32>)>> {
    Ok(conn
        .query_row(
            "SELECT json_extract(details, '$.ticket.film'), \
         CAST(substr(coalesce(json_extract(details, '$.ticket.date'), bill_on), 1, 4) AS INTEGER) \
         FROM bill WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

/// Bills and movie tickets whose photo no cutter as good as `cut` has searched, newest first.
pub fn uncropped(conn: &Connection, cut: i64) -> crate::Result<Vec<String>> {
    let mut st = conn.prepare(
        "SELECT b.id FROM bill b WHERE b.deleted_at IS NULL AND b.state = 'read' AND b.blob_id IS NOT NULL \
         AND (json_extract(b.details, '$.kind') = 'movie' \
              OR (coalesce(json_extract(b.details, '$.kind'), 'bill') = 'bill' AND EXISTS (SELECT 1 FROM d_bill_item i WHERE i.bill_id = b.id))) \
         AND (?1 > 1 OR NOT EXISTS (SELECT 1 FROM d_bill_item_photo p WHERE p.bill_id = b.id)) \
         AND b.id NOT IN (SELECT json_extract(args, '$.id') FROM command_log WHERE name = 'bill.item_photos' AND outcome = 'ok' \
                          AND coalesce(json_extract(args, '$.cut'), 1) >= ?1) \
         ORDER BY b.created_at DESC",
    )?;
    Ok(st
        .query_map([cut], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?)
}

/// One item's photo: (mime, bytes).
pub fn item_photo(
    main: &Connection,
    blobs: &Connection,
    bill_id: &str,
    line: i64,
) -> crate::Result<Option<(String, Vec<u8>)>> {
    let blob: Option<String> = main
        .query_row(
            "SELECT p.blob_id FROM d_bill_item_photo p JOIN bill b ON b.id = p.bill_id \
             WHERE p.bill_id = ?1 AND p.line = ?2 AND b.deleted_at IS NULL",
            params![bill_id, line],
            |r| r.get(0),
        )
        .optional()?;
    let Some(blob) = blob else { return Ok(None) };
    Ok(blobs
        .query_row("SELECT mime, bytes FROM blob WHERE id = ?1", [blob], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub id: String,
    pub txn_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillId {
    pub id: String,
}

fn live_bill(tx: &Transaction, id: &str) -> R<(String, Option<String>)> {
    tx.query_row(
        "SELECT link_state, txn_id FROM bill WHERE id = ?1 AND deleted_at IS NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?
    .ok_or_else(|| rejected("that bill no longer exists"))
}

/// Like [`live_bill`], for what only a whole bill has: a payment, a plan, picks.
pub(crate) fn whole_bill(tx: &Transaction, id: &str) -> R<(String, Option<String>)> {
    if crate::bill_page::main_of(tx, id)?.is_some() {
        return Err(rejected(
            "this photo is part of another bill; separate it first",
        ));
    }
    live_bill(tx, id)
}

/// `bill.link`: this bill is for that payment.
pub fn link(tx: &Transaction, a: &Link) -> R<Value> {
    whole_bill(tx, &a.id)?;
    live_txn(tx, &a.txn_id)?;
    let (_, before) = live_bill(tx, &a.id)?;
    tx.execute(
        &format!(
            "UPDATE bill SET link_state = 'linked', txn_id = ?2, certainty = 3, source = 'user', filed_as = NULL, \
             updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        params![a.id, a.txn_id],
    )?;
    if before.as_ref() != Some(&a.txn_id) {
        crate::bill_kind::slip_left(tx, &a.id, before.as_deref())?;
    }
    after_link(tx, &a.id)?;
    Ok(json!({ "id": a.id }))
}

/// `bill.confirm`: the suggested payment is right.
pub fn confirm(tx: &Transaction, a: &BillId) -> R<Value> {
    let (state, txn) = live_bill(tx, &a.id)?;
    if state != "suggested" || txn.is_none() {
        return Err(rejected("this bill has no suggested payment"));
    }
    tx.execute(
        &format!(
            "UPDATE bill SET link_state = 'linked', certainty = 3, source = 'user', updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        [&a.id],
    )?;
    after_link(tx, &a.id)?;
    Ok(json!({ "id": a.id }))
}

/// `bill.unlink`: the bill is not for this payment (it is not suggested again).
pub fn unlink(tx: &Transaction, a: &BillId) -> R<Value> {
    let (_, txn) = live_bill(tx, &a.id)?;
    tx.execute(
        &format!(
            "UPDATE bill SET link_state = 'rejected', rejected_txn_id = ?2, txn_id = NULL, certainty = NULL, \
             source = 'user', updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        params![a.id, txn],
    )?;
    crate::bill_kind::slip_left(tx, &a.id, txn.as_deref())?;
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub id: String,
    /// `cash` or `ignored`; null takes the bill back to the ones to link.
    #[serde(rename = "as")]
    pub filed_as: Option<String>,
}

/// `bill.file`: the bill is paid in cash or is not a bill, so it waits for no
/// payment; null puts it back with the bills to link. A link it had is dropped.
pub fn file(tx: &Transaction, a: &File) -> R<Value> {
    whole_bill(tx, &a.id)?;
    if let Some(f) = a.filed_as.as_deref()
        && f != "cash"
        && f != "ignored"
    {
        return Err(rejected("file a bill as cash or ignored"));
    }
    match a.filed_as {
        Some(_) => tx.execute(
            &format!(
                "UPDATE bill SET filed_as = ?2, link_state = 'none', txn_id = NULL, certainty = NULL, \
                 source = 'user', updated_at = {NOW_SQL} WHERE id = ?1"
            ),
            params![a.id, a.filed_as],
        )?,
        // Back to what it was: a "not this payment" stays, else the app looks again.
        None => tx.execute(
            &format!(
                "UPDATE bill SET filed_as = NULL, \
                 link_state = CASE WHEN filed_as IS NOT NULL AND rejected_txn_id IS NOT NULL THEN 'rejected' ELSE link_state END, \
                 source = CASE WHEN filed_as IS NOT NULL AND rejected_txn_id IS NULL THEN NULL ELSE source END, \
                 updated_at = {NOW_SQL} WHERE id = ?1"
            ),
            [&a.id],
        )?,
    };
    Ok(json!({ "id": a.id, "as": a.filed_as }))
}

/// `bill.remove`: the bill is hidden (soft); undo brings it back.
pub fn remove(tx: &Transaction, a: &BillId) -> R<Value> {
    let (_, txn) = live_bill(tx, &a.id)?;
    crate::bill_page::on_remove(tx, &a.id)?;
    tx.execute(
        &format!("UPDATE bill SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1"),
        [&a.id],
    )?;
    crate::bill_kind::slip_left(tx, &a.id, txn.as_deref())?;
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeepOne {
    /// The bill that stays.
    pub id: String,
    /// The other photo of the same bill: it goes away.
    pub drop: String,
}

/// `bill.keep_one`: two photos show one bill and the user wants only one. What
/// the other one had and this one has not (its payment, category, note and
/// split) moves here, so nothing that was set is lost. Undo brings both back.
pub fn keep_one(tx: &Transaction, a: &KeepOne) -> R<Value> {
    if a.id == a.drop {
        return Err(rejected("choose two bills"));
    }
    whole_bill(tx, &a.id)?;
    let (state, txn_now) = live_bill(tx, &a.id)?;
    let (gone_state, gone_txn) = live_bill(tx, &a.drop)?;
    for id in [&a.id, &a.drop] {
        if in_locked_period(tx, id)? {
            return Err(rejected("this bill's payment is in a locked period"));
        }
    }
    let (mut d, old) = (bill_details(tx, &a.id)?, bill_details(tx, &a.drop)?);
    if !d.is_object() {
        d = json!({});
    }
    let count = |v: &Value| v["items"].as_array().map_or(0, Vec::len);
    let mut moved = Vec::new();
    // A split of the whole (a UPI screen) has no picks: it counts as a split too.
    if d["assign"].as_array().is_none_or(Vec::is_empty)
        && !d["assign_whole"].is_object()
        && count(&d) == count(&old)
    {
        moved.extend(["assign", "assign_whole", "assign_extras", "assign_pending"]);
    }
    if !d["plan"].is_object() {
        moved.push("plan");
    }
    for k in moved {
        if !old[k].is_null() {
            d[k] = old[k].clone();
        }
    }
    tx.execute(
        &format!("UPDATE bill SET details = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![a.id, d.to_string()],
    )?;
    remove(tx, &BillId { id: a.drop.clone() })?;
    let linked = state == "linked";
    // A bill that is on another payment stays there.
    if let Some(txn) =
        gone_txn.filter(|t| gone_state == "linked" && (!linked || txn_now.as_ref() == Some(t)))
    {
        // The split of the payment came from the other bill: it reads this one now.
        tx.execute(
            &format!(
                "UPDATE split SET detail = json_set(detail, '$.by_bill', ?1), updated_at = {NOW_SQL} \
                 WHERE txn_id = ?2 AND deleted_at IS NULL AND json_extract(detail, '$.by_bill') = ?3"
            ),
            params![a.id, txn, a.drop],
        )?;
        if !linked {
            link(
                tx,
                &Link {
                    id: a.id.clone(),
                    txn_id: txn,
                },
            )?;
        }
    }
    Ok(json!({ "id": a.id }))
}

// ------------------------------------------------- set before the payment

/// What the user set on a bill, and what the photo file said, that a new read keeps.
const KEPT: [&str; 11] = [
    "assign",
    "assign_whole",
    "assign_extras",
    "assign_pending",
    "plan",
    "import_key",
    "edited",
    "kind_set",
    "taken",
    "taken_weak",
    "date_from",
];
/// Equal as the browser sees them: 5 and 5.0 are one number.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// The parts of a bill that are columns, by their name in `bill.edit`.
const COLUMNS: [&str; 4] = ["merchant", "date", "total", "tax_total"];
/// The parts of `details` the reader fills. One the user changed is kept when
/// the photo is read again (`details.edited` lists them).
const READER: [&str; 18] = [
    "upi",
    "ticket",
    "salary",
    "trip",
    "fuel",
    "items",
    "taxes",
    "fees",
    "time",
    "gstin",
    "invoice_no",
    "subtotal",
    "discount",
    "round_off",
    "platform",
    "order_id",
    "delivery_date",
    "payment_method",
];

/// What picks and a split are worked out from.
const MONEY: [&str; 8] = [
    "items",
    "fees",
    "taxes",
    "discount",
    "subtotal",
    "round_off",
    "total",
    "tax_total",
];
/// The one block of each kind that is not a shop's bill.
const BLOCKS: [&str; 5] = ["upi", "ticket", "salary", "trip", "fuel"];

fn filled(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        _ => true,
    }
}

/// These details came from a reading (a waiting bill can hold only a plan).
fn had_content(d: &Value) -> bool {
    READER.iter().any(|k| filled(d.get(*k)))
}

/// After a new read: a cut-out picture whose line is another item now goes.
fn drop_moved_photos(tx: &Transaction, id: &str, old: &Value) -> R<()> {
    let new = bill_details(tx, id)?;
    let names = |d: &Value| -> Vec<String> {
        d["items"]
            .as_array()
            .map(|a| a.iter().map(|i| item_name(i).to_string()).collect())
            .unwrap_or_default()
    };
    let (was, now) = (names(old), names(&new));
    for (n, name) in was.iter().enumerate() {
        if now.get(n) != Some(name) {
            tx.execute(
                "DELETE FROM d_bill_item_photo WHERE bill_id = ?1 AND line = ?2",
                params![id, n as i64],
            )?;
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub id: String,
    /// The category of the whole payment (when its items are not picked).
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub trip_id: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

fn bill_details(tx: &Transaction, id: &str) -> R<Value> {
    let d: Option<String> =
        tx.query_row("SELECT details FROM bill WHERE id = ?1", [id], |r| r.get(0))?;
    Ok(d.and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({})))
}

/// `bill.plan`: the category, trip and note for the bill's payment. Set before
/// the bank sends the payment, they wait on the bill and go onto the payment
/// when the two are linked; on a linked bill they go onto it now.
pub fn plan(tx: &Transaction, a: &Plan) -> R<Value> {
    let (state, txn) = whole_bill(tx, &a.id)?;
    if let Some(c) = &a.category_id {
        let ok: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM category WHERE id = ?1 AND archived_at IS NULL",
                [c],
                |r| r.get(0),
            )
            .optional()?;
        if ok.is_none() {
            return Err(rejected("no such category"));
        }
    }
    if let Some(t) = &a.trip_id {
        let ok: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM trip WHERE id = ?1 AND deleted_at IS NULL",
                [t],
                |r| r.get(0),
            )
            .optional()?;
        if ok.is_none() {
            return Err(rejected("no such trip"));
        }
    }
    let note = a.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > 1000) {
        return Err(rejected("a note is up to 1000 letters"));
    }
    let mut d = bill_details(tx, &a.id)?;
    let old = d.get("plan").cloned().unwrap_or(Value::Null);
    d["plan"] = json!({ "category_id": a.category_id, "trip_id": a.trip_id, "note": note });
    tx.execute(
        &format!("UPDATE bill SET details = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![a.id, d.to_string()],
    )?;
    if state == "linked"
        && let Some(t) = txn
    {
        // The old trip lets go of the payment when the plan names another.
        if let Some(o) = old["trip_id"].as_str()
            && Some(o) != a.trip_id.as_deref()
        {
            crate::trip::member(
                tx,
                &crate::trip::Member {
                    trip_id: o.into(),
                    txn_id: t.clone(),
                    mode: "auto".into(),
                },
            )?;
        }
        put_plan(tx, &a.id, &t, true)?;
        return Ok(json!({ "id": a.id, "applied": true }));
    }
    Ok(json!({ "id": a.id, "pending": true }))
}

/// The plan onto the payment. `fresh`: the user just set it, so its note
/// replaces the payment's; after a link the note fills only an empty one.
fn put_plan(tx: &Transaction, bill_id: &str, txn_id: &str, fresh: bool) -> R<()> {
    let d = bill_details(tx, bill_id)?;
    let p = &d["plan"];
    if !p.is_object() {
        return Ok(());
    }
    let picked = d["assign"].as_array().is_some_and(|a| !a.is_empty());
    if let Some(c) = p["category_id"].as_str()
        && !picked
    {
        let split: bool = tx.query_row(
            "SELECT count(*) > 0 FROM txn_alloc WHERE txn_id = ?1 AND deleted_at IS NULL",
            [txn_id],
            |r| r.get(0),
        )?;
        // The category on the bill is the user's own pick: it wins over a guess.
        if !split {
            crate::ledger::txn_categorise(
                tx,
                &crate::ledger::TxnCategorise {
                    id: txn_id.into(),
                    category_id: Some(c.into()),
                    flow: None,
                },
            )?;
        }
    }
    if let Some(t) = p["trip_id"].as_str() {
        crate::trip::member(
            tx,
            &crate::trip::Member {
                trip_id: t.into(),
                txn_id: txn_id.into(),
                mode: "add".into(),
            },
        )?;
    }
    if let Some(n) = p["note"].as_str() {
        let has: Option<String> = tx
            .query_row(
                "SELECT note FROM txn_user WHERE txn_id = ?1",
                [txn_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        if fresh || has.as_deref().is_none_or(str::is_empty) {
            crate::ledger::txn_note(
                tx,
                &crate::ledger::TxnNote {
                    id: txn_id.into(),
                    note: n.into(),
                },
            )?;
        }
    }
    Ok(())
}

/// A bill was just linked to its payment: what the user set on the bill
/// before the payment came (split and category by item, category, trip,
/// note) goes onto it. A pick the payment cannot take (a locked month, money
/// in, someone already paid back) waits on the bill, and the link stands.
pub(crate) fn after_link(tx: &Transaction, bill_id: &str) -> R<()> {
    let txn_id: Option<String> = tx
        .query_row(
            "SELECT txn_id FROM bill WHERE id = ?1 AND link_state = 'linked'",
            [bill_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let Some(txn_id) = txn_id else {
        return Ok(());
    };
    let d = bill_details(tx, bill_id)?;
    if d["assign_pending"].as_bool() == Some(true)
        && let Ok(picks) =
            serde_json::from_value::<Vec<crate::split::ItemPick>>(d["assign"].clone())
    {
        tx.execute_batch("SAVEPOINT bill_plan")?;
        let whole = serde_json::from_value::<crate::split::Whole>(d["assign_whole"].clone()).ok();
        match crate::split::apply(
            tx,
            bill_id,
            txn_id.clone(),
            d.clone(),
            &picks,
            whole.as_ref(),
            crate::split::Extras::of(&d),
        ) {
            Ok(_) => tx.execute_batch("RELEASE bill_plan")?,
            Err(CmdError::Rejected(_)) => {
                tx.execute_batch("ROLLBACK TO bill_plan; RELEASE bill_plan")?
            }
            Err(e) => return Err(e),
        }
    }
    crate::bill_kind::on_link(tx, &txn_id, &d)?;
    tx.execute_batch("SAVEPOINT bill_plan")?;
    match put_plan(tx, bill_id, &txn_id, false) {
        Ok(()) => tx.execute_batch("RELEASE bill_plan")?,
        Err(CmdError::Rejected(_)) => {
            tx.execute_batch("ROLLBACK TO bill_plan; RELEASE bill_plan")?
        }
        Err(e) => return Err(e),
    }
    if d["fuel"].is_object() {
        crate::bill_kind::look_at_dashboards(tx)?;
    }
    Ok(())
}

/// `bill.guess_scan` (at unlock): payments with a linked receipt and no
/// category of their own (or one from a rule, which the bill beats) are worked out again (`derive::bill_category`), so
/// receipts linked by an older version count too.
pub fn guess_scan(tx: &Transaction) -> R<Value> {
    let ids: Vec<String> = tx
        .prepare(
            "SELECT DISTINCT b.txn_id FROM bill b JOIN d_txn d ON d.txn_id = b.txn_id \
             WHERE b.deleted_at IS NULL AND b.state = 'read' AND b.link_state = 'linked' \
             AND ((d.category_id IS NULL AND coalesce(d.flow, '') <> 'lent') OR d.cat_source IN ('guess', 'custom', 'payee', 'rule'))",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let before = worked_out(tx, &ids)?;
    crate::derive::refresh_txns_in(tx, &ids)?;
    let changed = worked_out(tx, &ids)? != before;
    Ok(json!({ "payments": ids.len(), "changed": changed }))
}

/// The derived rows of these payments. They have no history, so only this tells whether a scan
/// changed one.
fn worked_out(
    tx: &Transaction,
    ids: &[String],
) -> rusqlite::Result<Vec<Vec<rusqlite::types::Value>>> {
    let mut out = Vec::new();
    for sql in [
        "SELECT * FROM d_txn WHERE txn_id = ?1 ORDER BY line_no",
        "SELECT * FROM d_rule_hit WHERE txn_id = ?1 ORDER BY rule_id",
    ] {
        let mut st = tx.prepare_cached(sql)?;
        let n = st.column_count();
        for id in ids {
            let mut rows = st.query([id])?;
            while let Some(r) = rows.next()? {
                out.push((0..n).map(|i| r.get(i)).collect::<rusqlite::Result<_>>()?);
            }
        }
    }
    Ok(out)
}

/// `bill.drop_totals` (once, at unlock): receipts read earlier can hold their
/// printed total as an item ("Item Total Amount"), which counts every item
/// twice. A receipt whose items were given to people or categories is left
/// alone: those picks go by line number, and its payment is already split.
pub fn drop_totals(tx: &Transaction) -> R<Value> {
    let rows: Vec<(String, String, bool)> = tx
        .prepare(
            "SELECT b.id, b.details, \
              EXISTS (SELECT 1 FROM txn_alloc a WHERE a.txn_id = b.txn_id AND a.deleted_at IS NULL) \
              OR EXISTS (SELECT 1 FROM split s WHERE s.txn_id = b.txn_id AND s.deleted_at IS NULL) \
             FROM bill b WHERE b.deleted_at IS NULL AND b.state = 'read' AND b.details IS NOT NULL",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let (mut fixed, mut left) = (0, 0);
    for (id, details, split) in rows {
        let Ok(mut d) = serde_json::from_str::<Value>(&details) else {
            continue;
        };
        let Some(items) = d["items"].as_array().cloned() else {
            continue;
        };
        let is_total =
            |i: &Value| core::is_summary_line(i["description"].as_str().unwrap_or_default());
        let keep: Vec<Value> = items.iter().filter(|i| !is_total(i)).cloned().collect();
        if keep.len() == items.len() || keep.is_empty() {
            continue;
        }
        let picked = d["assign"].as_array().is_some_and(|a| !a.is_empty());
        if split || picked {
            left += 1;
            continue;
        }
        let sum = |v: &[Value]| v.iter().filter_map(|i| i["amount"].as_f64()).sum::<f64>();
        let (was, now) = (sum(&items), sum(&keep));
        for k in ["item_total", "subtotal"] {
            if d[k].as_f64().is_some_and(|t| (t - was).abs() < 0.01) {
                d[k] = json!((now * 100.0).round() / 100.0);
            }
        }
        d["items"] = Value::Array(keep);
        tx.execute(
            &format!("UPDATE bill SET details = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
            params![id, d.to_string()],
        )?;
        fixed += 1;
    }
    Ok(json!({ "fixed": fixed, "left": left }))
}

// ------------------------------------------------------------------ views

#[derive(Debug, Serialize)]
pub struct BillView {
    pub id: String,
    pub state: String,
    pub error: Option<String>,
    pub merchant: Option<String>,
    pub bill_on: Option<String>,
    pub total_minor: Option<i64>,
    pub tax_minor: Option<i64>,
    pub details: Option<Value>,
    pub link_state: String,
    /// `cash` or `ignored` when the user filed it without a payment.
    pub filed_as: Option<String>,
    pub certainty: Option<i64>,
    pub source: Option<String>,
    pub txn: Option<Value>,
    pub created_at: String,
    /// The items as rows (`d_bill_item`): the one shape every screen reads.
    pub items: Vec<Value>,
    /// Discount, fees, tax and round-off as rows (`d_bill_charge`).
    pub charges: Vec<Value>,
    /// The other photos of this bill, in order (`bill_page`).
    pub pages: Vec<Value>,
    /// What this kind of photo works out to (`bill_kind::facts`), or null.
    pub facts: Value,
    /// The photo (this bill or a page of it) that a film's poster was cut from.
    pub poster: Option<String>,
    /// Another one after a change, so that no saved picture of the old poster shows.
    pub poster_v: Option<String>,
}

const BILL_SQL: &str = "SELECT b.id, b.state, b.error, b.merchant, b.bill_on, b.total_minor, b.tax_minor, b.details, \
     b.link_state, b.certainty, b.source, b.created_at, t.id, t.booked_on, t.amount_minor, t.text, \
     (SELECT p.name FROM d_txn d JOIN payee p ON p.id = d.payee_id WHERE d.txn_id = t.id ORDER BY d.line_no LIMIT 1), b.filed_as \
     FROM bill b LEFT JOIN txn t ON t.id = b.txn_id WHERE b.deleted_at IS NULL \
     AND NOT EXISTS (SELECT 1 FROM bill_page p WHERE p.page_id = b.id AND p.deleted_at IS NULL)";

fn bill_row(r: &rusqlite::Row) -> rusqlite::Result<BillView> {
    let txn = match r.get::<_, Option<String>>(12)? {
        Some(id) => Some(json!({
            "id": id, "booked_on": r.get::<_, String>(13)?, "amount_minor": r.get::<_, i64>(14)?,
            "text": r.get::<_, String>(15)?, "payee": r.get::<_, Option<String>>(16)?,
        })),
        None => None,
    };
    Ok(BillView {
        id: r.get(0)?,
        state: r.get(1)?,
        error: r.get(2)?,
        merchant: r.get(3)?,
        bill_on: r.get(4)?,
        total_minor: r.get(5)?,
        tax_minor: r.get(6)?,
        details: r
            .get::<_, Option<String>>(7)?
            .and_then(|s| serde_json::from_str(&s).ok()),
        link_state: r.get(8)?,
        filed_as: r.get(17)?,
        certainty: r.get(9)?,
        source: r.get(10)?,
        created_at: r.get(11)?,
        txn,
        items: Vec::new(),
        charges: Vec::new(),
        pages: Vec::new(),
        facts: Value::Null,
        poster: None,
        poster_v: None,
    })
}

/// Put each bill's item and charge rows and its pages on it.
fn attach(conn: &Connection, bills: &mut [BillView]) -> crate::Result<()> {
    // Only a bill with more photos can have an item's picture on another one of them.
    let own = "SELECT line, name, qty_e6, rate_minor, amount_minor, unit, category, subcategory, \
         EXISTS (SELECT 1 FROM d_bill_item_photo p WHERE p.bill_id = d_bill_item.bill_id AND p.line = d_bill_item.line), \
         NULL FROM d_bill_item WHERE bill_id = ?1 ORDER BY line";
    let mut alone = conn.prepare_cached(own)?;
    let mut with_pages = conn.prepare_cached(
        "SELECT line, name, qty_e6, rate_minor, amount_minor, unit, category, subcategory, \
         EXISTS (SELECT 1 FROM d_bill_item_photo p WHERE p.bill_id = d_bill_item.bill_id AND p.line = d_bill_item.line), \
         (SELECT json_object('id', q.bill_id, 'line', q.line) FROM d_bill_item q \
           JOIN d_bill_item_photo p ON p.bill_id = q.bill_id AND p.line = q.line \
           JOIN bill_page g ON g.page_id = q.bill_id AND g.main_id = ?1 AND g.deleted_at IS NULL \
           WHERE q.name = d_bill_item.name ORDER BY g.page_no, q.line LIMIT 1) \
         FROM d_bill_item WHERE bill_id = ?1 ORDER BY line",
    )?;
    let mut charges = conn.prepare_cached(
        "SELECT kind, label, rate_bps, amount_minor, waived FROM d_bill_charge WHERE bill_id = ?1 ORDER BY pos",
    )?;
    let mut pages = crate::bill_page::of_mains(conn)?;
    // Few bills have a poster: all of them at once, the bill's own photo before its pages.
    let mut posters: std::collections::HashMap<String, (String, String)> =
        std::collections::HashMap::new();
    for row in conn
        .prepare_cached(
            "SELECT coalesce(g.main_id, p.bill_id), p.bill_id, substr(p.blob_id, 1, 12) FROM d_bill_item_photo p \
             LEFT JOIN bill_page g ON g.page_id = p.bill_id AND g.deleted_at IS NULL \
             WHERE p.line = ?1 ORDER BY g.main_id IS NOT NULL, g.page_no",
        )?
        .query_map([POSTER], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
    {
        let (main, photo): (String, _) = row?;
        posters.entry(main).or_insert(photo);
    }
    let mut fills = None;
    for b in bills {
        b.pages = pages.remove(&b.id).unwrap_or_default();
        b.facts = crate::bill_kind::facts(conn, b, &mut fills)?;
        (b.poster, b.poster_v) = posters.remove(&b.id).unzip();
        let items = if b.pages.is_empty() {
            &mut alone
        } else {
            &mut with_pages
        };
        b.items = items
            .query_map([&b.id], |r| {
                Ok(json!({
                    "line": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?,
                    "qty_e6": r.get::<_, Option<i64>>(2)?, "rate_minor": r.get::<_, Option<i64>>(3)?,
                    "amount_minor": r.get::<_, Option<i64>>(4)?, "unit": r.get::<_, Option<String>>(5)?,
                    "category": r.get::<_, Option<String>>(6)?, "subcategory": r.get::<_, Option<String>>(7)?,
                    "photo": r.get::<_, i64>(8)? == 1,
                    // The same item's picture on another photo of this bill.
                    "page_photo": r.get::<_, Option<String>>(9)?.and_then(|s| serde_json::from_str::<Value>(&s).ok()),
                }))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        // An item that moved before its picture was cut: the picture's own number.
        let moved: Vec<(usize, i64)> = b
            .details
            .as_ref()
            .and_then(|d| d["items"].as_array())
            .into_iter()
            .flatten()
            .enumerate()
            .filter(|(_, i)| i["photo_line"].as_i64().is_some_and(|l| l < 0))
            .filter_map(|(n, _)| Some((n, photo_no(b.items.get(n)?["name"].as_str()?))))
            .collect();
        for (n, no) in moved {
            let cut: bool = conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM d_bill_item_photo WHERE bill_id = ?1 AND line = ?2)",
                params![b.id, no],
                |r| r.get(0),
            )?;
            b.items[n]["photo"] = json!(cut);
            if cut {
                b.items[n]["photo_no"] = json!(no);
            }
        }
        b.charges = charges
            .query_map([&b.id], |r| {
                Ok(json!({
                    "kind": r.get::<_, String>(0)?, "label": r.get::<_, String>(1)?,
                    "rate_bps": r.get::<_, Option<i64>>(2)?, "amount_minor": r.get::<_, i64>(3)?,
                    "waived": r.get::<_, i64>(4)? == 1,
                }))
            })?
            .collect::<Result<Vec<_>, _>>()?;
    }
    Ok(())
}

pub fn list(conn: &Connection) -> crate::Result<Vec<BillView>> {
    let mut st = conn.prepare(&format!("{BILL_SQL} ORDER BY b.created_at DESC LIMIT 500"))?;
    let mut out = st.query_map([], bill_row)?.collect::<Result<Vec<_>, _>>()?;
    attach(conn, &mut out)?;
    Ok(out)
}

pub fn of_txn(conn: &Connection, txn_id: &str) -> crate::Result<Vec<BillView>> {
    let mut st = conn.prepare_cached(&format!(
        "{BILL_SQL} AND b.txn_id = ?1 AND b.link_state IN ('linked', 'suggested') ORDER BY b.created_at"
    ))?;
    let mut out = st
        .query_map([txn_id], bill_row)?
        .collect::<Result<Vec<_>, _>>()?;
    attach(conn, &mut out)?;
    Ok(out)
}

/// The categories the reader's prompt lists (`[{name, type, subcategories}]`):
/// spending first, then money in (a refund or cashback bill), as the old
/// reader had them.
pub fn reader_categories(conn: &Connection) -> crate::Result<Value> {
    let mut st = conn.prepare(
        "SELECT p.name, (SELECT json_group_array(c.name) FROM category c WHERE c.parent_id = p.id \
         AND c.archived_at IS NULL AND c.deleted_at IS NULL), p.flow_default FROM category p \
         WHERE p.parent_id IS NULL AND p.archived_at IS NULL AND p.deleted_at IS NULL \
         AND p.flow_default IN ('expense', 'income') ORDER BY p.flow_default, p.sort, p.name",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Array(
        rows.into_iter()
            .map(|(name, subs, kind)| {
                let subs: Value = serde_json::from_str(&subs).unwrap_or(json!([]));
                json!({ "name": name, "type": kind, "subcategories": subs })
            })
            .collect(),
    ))
}

/// Bills the reader never finished (the server stopped, or the vault locked).
pub fn unread(conn: &Connection) -> crate::Result<Vec<String>> {
    let mut st =
        conn.prepare("SELECT id FROM bill WHERE state = 'reading' AND deleted_at IS NULL")?;
    Ok(st
        .query_map([], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?)
}

/// `bill.edit` (the owner, by hand): change what the bill says without
/// reading it again and without touching its link. Only the fields sent change.
pub fn edit(tx: &Transaction, a: &Read) -> R<Value> {
    let state: Option<String> = tx
        .query_row(
            "SELECT state FROM bill WHERE id = ?1 AND deleted_at IS NULL",
            [&a.id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(state) = state else {
        return Err(rejected("that bill no longer exists"));
    };
    // A bill typed by hand (no photo to read) becomes read when it is saved.
    let manual = a
        .details
        .as_ref()
        .and_then(|d| d.get("manual"))
        .and_then(Value::as_bool)
        == Some(true);
    if state != "read" {
        if !manual {
            return Err(rejected("only a bill that was read can be changed"));
        }
        tx.execute(
            "UPDATE bill SET state = 'read', error = NULL WHERE id = ?1",
            [&a.id],
        )?;
    }
    let was: (Option<String>, Option<String>, Option<i64>, Option<i64>) = tx.query_row(
        "SELECT merchant, bill_on, total_minor, tax_minor FROM bill WHERE id = ?1",
        [&a.id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    if let Some(m) = &a.merchant {
        let m: String = m.trim().chars().take(120).collect();
        tx.execute(
            "UPDATE bill SET merchant = ?2 WHERE id = ?1",
            params![a.id, (!m.is_empty()).then_some(m)],
        )?;
    }
    if let Some(d) = &a.date {
        let day = Date::parse(d.get(..10).unwrap_or(d))
            .ok_or_else(|| rejected("date: use YYYY-MM-DD"))?;
        tx.execute(
            "UPDATE bill SET bill_on = ?2 WHERE id = ?1",
            params![a.id, day.to_string()],
        )?;
    }
    if let Some(t) = minor(a.total) {
        if t < 0 {
            return Err(rejected("the total cannot be negative"));
        }
        tx.execute(
            "UPDATE bill SET total_minor = ?2 WHERE id = ?1",
            params![a.id, t],
        )?;
    }
    if let Some(t) = minor(a.tax_total) {
        tx.execute(
            "UPDATE bill SET tax_minor = ?2 WHERE id = ?1",
            params![a.id, t.max(0)],
        )?;
    }
    // The import key (and anything else the screen did not send) stays.
    let mut merged = bill_details(tx, &a.id)?;
    let mut typed: Vec<String> = merged
        .get("edited")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let mut mark = |k: &str| {
        if !typed.iter().any(|t| t == k) {
            typed.push(k.to_string());
        }
    };
    for (k, set) in [
        (
            "merchant",
            a.merchant
                .as_deref()
                .is_some_and(|m| m.trim() != was.0.as_deref().unwrap_or("")),
        ),
        (
            "date",
            a.date
                .as_deref()
                .is_some_and(|d| d.get(..10).unwrap_or(d) != was.1.as_deref().unwrap_or("")),
        ),
        ("total", a.total.is_some() && minor(a.total) != was.2),
        (
            "tax_total",
            a.tax_total.is_some() && minor(a.tax_total) != was.3,
        ),
    ] {
        if set {
            mark(k);
        }
    }
    if let (Some(m), Some(n)) = (
        merged.as_object_mut(),
        a.details.as_ref().and_then(Value::as_object),
    ) {
        for (k, v) in n {
            if READER.contains(&k.as_str()) && !m.get(k).is_some_and(|w| same(w, v)) {
                mark(k);
            }
            m.insert(k.clone(), v.clone());
        }
    }
    if a.details.is_some() || !typed.is_empty() {
        if !typed.is_empty()
            && let Some(m) = merged.as_object_mut()
        {
            m.insert("edited".into(), json!(typed));
        }
        let s = serde_json::to_string(&merged).unwrap_or_default();
        if s.len() >= 8_000_000 {
            return Err(rejected("the bill is too big"));
        }
        tx.execute(
            "UPDATE bill SET details = ?2 WHERE id = ?1",
            params![a.id, s],
        )?;
    }
    tx.execute(
        &format!("UPDATE bill SET updated_at = {NOW_SQL} WHERE id = ?1"),
        [&a.id],
    )?;
    // A typed UPI number, net pay or day can be what its payment is found by.
    // So can the day of any bill, when the user says which of its two days is right.
    let said = a
        .details
        .as_ref()
        .is_some_and(|d| d["date_from"].is_string());
    if (said || Kind::of(merged["kind"].as_str()) != Kind::Bill)
        && crate::bill_page::main_of(tx, &a.id)?.is_none()
        && tx.query_row(
            "SELECT link_state IN ('none', 'suggested') FROM bill WHERE id = ?1",
            [&a.id],
            |r| r.get(0),
        )?
    {
        find_payment(tx, &a.id)?;
    }
    Ok(json!({ "id": a.id }))
}
