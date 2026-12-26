//! Photos that are in the vault twice. A copy goes away by itself only when
//! nothing is lost: it is the very same photo, or the same picture in another
//! file (it was sent again), or another photo with the same
//! reading and the same order, invoice or booking number; the user did nothing
//! on it; and it has no payment that the kept one lacks. What only looks alike
//! stays a question ("Same order?"). One undo brings a copy back, and then it
//! is never removed again.

use crate::NOW_SQL;
use crate::command::CmdError;
use crate::{bill, bill_page};
use pennywise_core::bill_join::pair_key;
use rusqlite::{Connection, Transaction, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

type R<T> = Result<T, CmdError>;

struct Seen {
    id: String,
    blob: Option<String>,
    read: bool,
    /// Waits for the reader, or is with it: only the pixels can say that it is a copy.
    reading: bool,
    txn: Option<String>,
    /// The user changed it, or it is more than one photo.
    touched: bool,
    /// Put away by the user (ignored, cash …): a new photo of it is not lost in there.
    filed: bool,
    day: Option<String>,
    total: Option<i64>,
    merchant: String,
    details: Value,
}

fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.values().all(empty),
        _ => false,
    }
}

/// `a` says all that `b` says, in the same way. What only `a` knows is no difference.
fn agrees(a: &Value, b: &Value) -> bool {
    if empty(b) {
        return true;
    }
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => b
            .iter()
            .all(|(k, v)| agrees(a.get(k).unwrap_or(&Value::Null), v)),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| agrees(x, y))
        }
        (Value::String(a), Value::String(b)) => plain(a) == plain(b),
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => a == b,
    }
}

/// What a photo says beside its lines. Not among them: how sure the reader was.
const SKIP: [&str; 7] = [
    "items",
    "confidence",
    "warnings",
    "category",
    "kind_sure",
    "import_key",
    "same_lines",
];

impl Seen {
    /// The numbers that name one order.
    fn numbers(&self) -> HashSet<(&'static str, String)> {
        let d = &self.details;
        [
            ("order", &d["order_id"]),
            ("invoice", &d["invoice_no"]),
            ("upi", &d["upi"]["ref"]),
            ("booking", &d["ticket"]["booking_id"]),
        ]
        .into_iter()
        .filter_map(|(k, v)| {
            let s = plain(&v.as_str().map_or_else(|| v.to_string(), str::to_string));
            (!v.is_null() && s.len() >= 5).then_some((k, s))
        })
        .collect()
    }

    /// Each line: its name, its amount in paise and its quantity.
    fn lines(&self) -> Vec<(String, Option<i64>, i64)> {
        let mut out: Vec<_> = self.details["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|i| {
                let paise = i["amount"].as_f64().map(|a| (a * 100.0).round() as i64);
                let qty = (i["qty"].as_f64().unwrap_or(1.0) * 1000.0).round() as i64;
                (plain(i["description"].as_str().unwrap_or("")), paise, qty)
            })
            .collect();
        out.sort();
        out
    }

    fn kind(&self) -> &str {
        self.details["kind"].as_str().unwrap_or("bill")
    }

    /// `other` has the same reading, and nothing that this one lacks.
    /// Two readings with two other values each: two bills, whatever the pixels say. One can be misread.
    fn says_another_than(&self, other: &Seen) -> bool {
        let no = |s: &Seen, k: &str| plain(s.details[k].as_str().unwrap_or(""));
        let other_no = |k: &str| {
            let (a, b) = (no(self, k), no(other, k));
            !a.is_empty() && !b.is_empty() && a != b
        };
        let total = self.total.is_some() && other.total.is_some() && self.total != other.total;
        self.read
            && other.read
            && u8::from(total) + u8::from(other_no("order_id")) + u8::from(other_no("invoice_no"))
                >= 2
    }

    fn says_all_of(&self, other: &Seen) -> bool {
        let time = |s: &Seen| s.details["time"].as_str().unwrap_or("").to_string();
        let (a, b) = (time(self), time(other));
        self.read
            && other.read
            && self.kind() == other.kind()
            && self.day.is_some()
            && self.day == other.day
            && self.total.is_some()
            && self.total == other.total
            && plain(&self.merchant) == plain(&other.merchant)
            && self.lines() == other.lines()
            && (a.is_empty() || b.is_empty() || a == b)
            && !self.numbers().is_disjoint(&other.numbers())
            && other.details.as_object().is_none_or(|o| {
                o.iter()
                    .all(|(k, v)| SKIP.contains(&k.as_str()) || agrees(&self.details[k], v))
            })
    }
}

fn all(conn: &Connection) -> crate::Result<Vec<Seen>> {
    Ok(conn
        .prepare(
            "SELECT b.id, b.blob_id, b.state = 'read', CASE WHEN b.link_state = 'linked' THEN b.txn_id END, \
             b.bill_on, b.total_minor, coalesce(b.merchant, ''), coalesce(b.details, '{}'), \
             b.filed_as IS NOT NULL \
               OR EXISTS (SELECT 1 FROM bill_page p WHERE p.deleted_at IS NULL AND b.id IN (p.main_id, p.page_id)) \
               OR EXISTS (SELECT 1 FROM delivery d WHERE d.bill_id = b.id AND d.deleted_at IS NULL), \
             b.filed_as IS NOT NULL, b.state NOT IN ('read', 'failed') \
             FROM bill b WHERE b.deleted_at IS NULL ORDER BY b.created_at, b.id",
        )?
        .query_map([], |r| {
            let details: Value =
                serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or(Value::Null);
            let mine = ["edited", "manual", "assign", "assign_whole", "assign_pending", "plan", "kind_set"];
            Ok(Seen {
                id: r.get(0)?,
                blob: r.get(1)?,
                read: r.get(2)?,
                txn: r.get(3)?,
                day: r.get(4)?,
                total: r.get(5)?,
                merchant: r.get(6)?,
                touched: r.get(8)?
                    || mine
                        .iter()
                        .any(|k| !empty(&details[*k]) && details[*k] != json!(false)),
                filed: r.get(9)?,
                reading: r.get(10)?,
                details,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// Do the readings of two bills name two orders? Then the user says whether their photos are one bill.
pub fn read_apart(conn: &Connection, a: &str, b: &str) -> crate::Result<bool> {
    Ok(all_read_apart(conn, &[(a.to_string(), b.to_string())])?[0])
}

/// [`read_apart`] for many pairs: the bills are read once, not once for each pair.
pub fn all_read_apart(conn: &Connection, pairs: &[(String, String)]) -> crate::Result<Vec<bool>> {
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    let seen: HashMap<String, Seen> = all(conn)?.into_iter().map(|s| (s.id.clone(), s)).collect();
    Ok(pairs
        .iter()
        .map(|(a, b)| {
            matches!((seen.get(a), seen.get(b)), (Some(a), Some(b)) if a.says_another_than(b))
        })
        .collect())
}

/// Why two bills with the same picture both stay, in one word for the log.
pub fn why_both(conn: &Connection, a: &str, b: &str) -> crate::Result<&'static str> {
    let seen = all(conn)?;
    let of = |id: &str| seen.iter().find(|s| s.id == id);
    let (Some(x), Some(y)) = (of(a), of(b)) else {
        return Ok("gone");
    };
    if x.says_another_than(y) {
        return Ok("two orders");
    }
    if x.txn.is_some() && y.txn.is_some() && x.txn != y.txn {
        return Ok("two payments");
    }
    if x.filed || y.filed {
        return Ok("put away");
    }
    if x.touched && y.touched {
        return Ok("both changed");
    }
    let taken_back: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM command_log l, json_each(l.args, '$.pairs') p \
         WHERE l.name = 'bill.drop_copies' AND l.outcome = 'ok' AND json_extract(p.value, '$.drop') IN (?1, ?2))",
        [a, b],
        |r| r.get(0),
    )?;
    if taken_back {
        return Ok("taken back");
    }
    Ok("other")
}

/// The copies: (the bill that stays, the copy that goes).
pub fn find(conn: &Connection) -> crate::Result<Vec<(String, String)>> {
    find_with(conn, &HashSet::new())
}

/// [`find`], when the pixels said that these pairs (by `pair_key`) show the same
/// picture. Their readings may differ then: the reader read one of them wrong.
pub fn find_with(
    conn: &Connection,
    alike: &HashSet<(String, String)>,
) -> crate::Result<Vec<(String, String)>> {
    let mut seen = all(conn)?;
    // The best one of a group comes first; `sort_by_key` keeps the oldest first.
    seen.sort_by_key(|s| (!s.touched, s.txn.is_none(), !s.read));
    let ids = |sql: &str| -> crate::Result<HashSet<(String, String)>> {
        Ok(conn
            .prepare(sql)?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    };
    let not = ids("SELECT a_id, b_id FROM bill_not_same WHERE deleted_at IS NULL")?;
    // Removed before and here again: the user took it back. Neither of the two goes for the other then.
    let back = ids(
        "SELECT json_extract(p.value, '$.drop'), json_extract(p.value, '$.keep') FROM command_log l, json_each(l.args, '$.pairs') p \
         WHERE l.name = 'bill.drop_copies' AND l.outcome = 'ok'",
    )?;
    let mut out: Vec<(String, String)> = Vec::new();
    let mut gone: HashSet<usize> = HashSet::new();
    for (i, d) in seen.iter().enumerate().rev() {
        if d.touched || back.iter().any(|(drop, _)| *drop == d.id) {
            continue;
        }
        let keep = seen[..i].iter().enumerate().find(|(j, k)| {
            let said = |a: &str, b: &str| not.contains(&(a.to_string(), b.to_string()));
            !gone.contains(j)
                && !k.filed
                && !k.reading
                && !back.contains(&(k.id.clone(), d.id.clone()))
                && (d.txn.is_none() || d.txn == k.txn)
                // One whose reading failed does not take the place of one that can still be read.
                && (k.read || !(d.read || d.reading))
                && !said(&k.id, &d.id)
                && !said(&d.id, &k.id)
                && ((alike.contains(&pair_key(&k.id, &d.id)) && !k.says_another_than(d))
                    || (!d.reading && ((d.blob.is_some() && d.blob == k.blob) || k.says_all_of(d))))
        });
        if let Some((_, k)) = keep {
            gone.insert(i);
            out.push((k.id.clone(), d.id.clone()));
        }
    }
    Ok(out)
}

/// The bills whose photo has no small look yet (or only this one): (bill, photo). A bill that was
/// typed by hand has a blank picture, which is like every other blank one.
pub fn no_look(
    main: &Connection,
    blobs: &Connection,
    only: Option<&str>,
) -> crate::Result<Vec<(String, String)>> {
    let mut has = blobs.prepare("SELECT EXISTS (SELECT 1 FROM blob_look WHERE blob_id = ?1)")?;
    let mut out = Vec::new();
    for (id, blob) in photos_of(main)? {
        if only.is_none_or(|o| o == id)
            && (only.is_some() || !has.query_row([&blob], |r| r.get(0))?)
        {
            out.push((id, blob));
        }
    }
    Ok(out)
}

fn photos_of(main: &Connection) -> crate::Result<Vec<(String, String)>> {
    Ok(main
        .prepare(
            "SELECT id, blob_id FROM bill WHERE deleted_at IS NULL AND blob_id IS NOT NULL \
             AND NOT (coalesce(json_extract(details, '$.manual'), 0) = 1 \
                      AND coalesce(json_extract(details, '$.source'), '') = 'widget') ORDER BY created_at, id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

pub fn keep_look(blobs: &Connection, blob: &str, look: &str) -> crate::Result<()> {
    blobs.execute(
        "INSERT INTO blob_look (blob_id, look) VALUES (?1, ?2) ON CONFLICT (blob_id) DO UPDATE SET look = excluded.look",
        [blob, look],
    )?;
    Ok(())
}

/// Two small looks that can be one picture: the same shape, and greys that are near on the whole
/// and everywhere. Generous: the pictures themselves are compared next.
fn near(a: &str, b: &str) -> bool {
    let part = |s: &str| {
        let (tall, grey) = s.split_once(':')?;
        Some((
            tall.parse::<f64>().ok()?,
            grey.as_bytes()
                .chunks(2)
                .map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
                .collect::<Option<Vec<u8>>>()?,
        ))
    };
    let (Some((ha, a)), Some((hb, b))) = (part(a), part(b)) else {
        return false;
    };
    if a.len() != b.len() || a.is_empty() || (ha - hb).abs() > 0.02 * ha.max(hb) {
        return false;
    }
    let far: Vec<u32> = a
        .iter()
        .zip(&b)
        .map(|(x, y)| u32::from(x.abs_diff(*y)))
        .collect();
    far.iter().sum::<u32>() <= 4 * far.len() as u32 && far.iter().all(|d| *d <= 24)
}

/// Does a bill whose reading failed look like this one?
pub fn like_a_failed_one(main: &Connection, blobs: &Connection, id: &str) -> crate::Result<bool> {
    let mut failed = main.prepare("SELECT state = 'failed' FROM bill WHERE id = ?1")?;
    for (_, drop) in may_be_same(main, blobs, id)? {
        if failed.query_row([&drop], |r| r.get(0))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Pairs worth a full comparison: the photo of `id` with every other one that looks like it, when one
/// of the two may go (`find_with`).
pub fn may_be_same(
    main: &Connection,
    blobs: &Connection,
    id: &str,
) -> crate::Result<Vec<(String, String)>> {
    use rusqlite::OptionalExtension;
    let mut of = blobs.prepare("SELECT look FROM blob_look WHERE blob_id = ?1")?;
    let mut look = |blob: &str| of.query_row([blob], |r| r.get::<_, String>(0)).optional();
    let all = photos_of(main)?;
    let Some((_, blob)) = all.iter().find(|(i, _)| i == id) else {
        return Ok(Vec::new());
    };
    let Some(mine) = look(blob)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (other, b) in &all {
        if other == id || !look(b)?.is_some_and(|l| near(&mine, &l)) {
            continue;
        }
        let alike = [pair_key(id, other)].into();
        out.extend(
            find_with(main, &alike)?
                .into_iter()
                .filter(|(k, d)| [k, d].iter().all(|x| *x == id || *x == other)),
        );
    }
    Ok(out)
}

/// The live bill of this very photo, if it is no page of another: (id, its payment).
pub fn of_photo(conn: &Connection, blob: &str) -> crate::Result<Option<(String, Option<String>)>> {
    use rusqlite::OptionalExtension;
    Ok(conn
        .query_row(
            "SELECT id, CASE WHEN link_state = 'linked' THEN txn_id END FROM bill \
             WHERE blob_id = ?1 AND deleted_at IS NULL AND state <> 'failed' AND filed_as IS NULL \
             AND NOT EXISTS (SELECT 1 FROM bill_page p WHERE p.page_id = bill.id AND p.deleted_at IS NULL) \
             ORDER BY link_state = 'linked' DESC, created_at LIMIT 1",
            [blob],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

/// The page of bill `main` that is this very photo.
pub fn page_of_photo(conn: &Connection, main: &str, blob: &str) -> crate::Result<Option<String>> {
    use rusqlite::OptionalExtension;
    Ok(conn
        .query_row(
            "SELECT b.id FROM bill_page p JOIN bill b ON b.id = p.page_id \
             WHERE p.main_id = ?1 AND p.deleted_at IS NULL AND b.blob_id = ?2 AND b.deleted_at IS NULL \
             AND b.state <> 'failed' LIMIT 1",
            [main, blob],
            |r| r.get(0),
        )
        .optional()?)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub keep: String,
    pub drop: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drop {
    pub pairs: Vec<Pair>,
    /// The pictures of each pair were compared and are the same.
    #[serde(default)]
    pub same_picture: bool,
}

/// `bill.drop_copies` (the server): remove what [`find`] found. Each pair is
/// looked at again; the photo itself stays in the vault.
pub fn drop_copies(tx: &Transaction, a: &Drop) -> R<Value> {
    let alike = if a.same_picture {
        a.pairs.iter().map(|p| pair_key(&p.keep, &p.drop)).collect()
    } else {
        HashSet::new()
    };
    let now = find_with(tx, &alike)?;
    let mut n = 0;
    for p in &a.pairs {
        if !now.iter().any(|(k, d)| *k == p.keep && *d == p.drop)
            || bill_page::has_picks(tx, &p.drop)?
            || bill::in_locked_period(tx, &p.drop)?
        {
            continue;
        }
        bill_page::on_remove(tx, &p.drop)?;
        tx.execute(
            &format!(
                "UPDATE bill SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1"
            ),
            params![p.drop],
        )?;
        n += 1;
    }
    Ok(json!({ "n": n }))
}
