//! Bills that are not a shop's: a UPI screen, a salary slip, a train or movie
//! ticket, a petrol dashboard. The rules are in [`pennywise_core::bill_kind`];
//! this fetches what they need. A kind has no table of its own: its fields are
//! one block of `bill.details` (`upi`, `salary`, `ticket`, `trip`).

use crate::NOW_SQL;
use crate::command::CmdError;
use pennywise_core::bill::Txn;
use pennywise_core::bill_kind::{self as core, Kind, Pick};
use pennywise_core::calendar::Date;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Deserialize;
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(m: &str) -> CmdError {
    CmdError::Rejected(m.into())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetKind {
    pub id: String,
    pub kind: String,
}

/// `bill.kind`: the user says what the photo is. The server reads it again as
/// that. A linked payment stays, whoever linked it; only an open suggestion goes,
/// since another rule looks for the payment of the new kind.
pub fn set(tx: &Transaction, a: &SetKind) -> R<Value> {
    if !Kind::ALL.contains(&a.kind.as_str()) {
        return Err(rejected("no such kind of bill"));
    }
    crate::bill::whole_bill(tx, &a.id)?;
    let split: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM bill b JOIN split s ON s.txn_id = b.txn_id AND s.deleted_at IS NULL \
         WHERE b.id = ?1 AND b.link_state = 'linked' AND (json_type(b.details, '$.assign_whole') = 'object' \
          OR json_array_length(coalesce(json_extract(b.details, '$.assign'), '[]')) > 0))",
        [&a.id],
        |r| r.get(0),
    )?;
    if split {
        return Err(rejected("this bill is split; remove the split first"));
    }
    tx.execute(
        &format!(
            "UPDATE bill SET details = json_set(coalesce(details, '{{}}'), '$.kind', ?2, '$.kind_set', ?2, '$.kind_sure', json('true')), \
             link_state = CASE WHEN link_state = 'suggested' THEN 'none' ELSE link_state END, \
             txn_id = CASE WHEN link_state = 'suggested' THEN NULL ELSE txn_id END, \
             certainty = CASE WHEN link_state = 'suggested' THEN NULL ELSE certainty END, \
             source = CASE WHEN link_state = 'suggested' THEN NULL ELSE source END, updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        params![a.id, a.kind],
    )?;
    Ok(json!({ "id": a.id, "kind": a.kind }))
}

/// `bill.relink` (once, at unlock): until 2026-12-24 a new kind dropped a link
/// the app had made. Each of those bills that still waits gets its payment back,
/// unless the user settled the bill since or another bill has the payment.
pub fn relink(tx: &Transaction) -> R<Value> {
    let lost: Vec<(String, String, bool)> = tx
        .prepare(
            "SELECT b.id, json_extract(h.old, '$.txn_id'), \
              coalesce(json_extract(b.details, '$.kind'), 'bill') IN ('upi', 'petrol') FROM bill b \
             JOIN history h ON h.seq = (SELECT max(x.seq) FROM history x JOIN command_log c ON c.cmd_id = x.cmd_id \
               WHERE x.tbl = 'bill' AND x.row_key = json_array(b.id) AND c.name = 'bill.kind' \
               AND json_extract(x.old, '$.link_state') = 'linked' AND json_extract(x.new, '$.link_state') = 'none') \
             WHERE b.deleted_at IS NULL AND b.filed_as IS NULL AND b.link_state IN ('none', 'suggested') \
             AND coalesce(b.source, 'auto') = 'auto' \
             AND NOT EXISTS (SELECT 1 FROM bill_page p WHERE p.page_id = b.id AND p.deleted_at IS NULL) \
             AND b.rejected_txn_id IS NOT json_extract(h.old, '$.txn_id') \
             AND NOT EXISTS (SELECT 1 FROM history u WHERE u.tbl = 'bill' AND u.row_key = h.row_key AND u.seq > h.seq \
               AND (json_extract(u.new, '$.source') = 'user' OR json_extract(u.new, '$.filed_as') IS NOT NULL)) \
             AND EXISTS (SELECT 1 FROM txn t WHERE t.id = json_extract(h.old, '$.txn_id') AND t.deleted_at IS NULL \
               AND t.merged_into IS NULL AND t.status <> 'void') \
             AND NOT EXISTS (SELECT 1 FROM bill o WHERE o.txn_id = json_extract(h.old, '$.txn_id') AND o.id <> b.id \
               AND o.link_state = 'linked' AND o.deleted_at IS NULL \
               AND (coalesce(json_extract(o.details, '$.kind'), 'bill') IN ('upi', 'petrol')) \
                 = (coalesce(json_extract(b.details, '$.kind'), 'bill') IN ('upi', 'petrol'))) \
             ORDER BY h.seq DESC",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    // Two bills can have lost one payment: the last one that had it gets it.
    let mut given = std::collections::HashSet::new();
    for (id, txn, beside) in &lost {
        if given.insert((txn, beside)) {
            crate::bill::put_link(tx, id, "linked", Some((txn, 3)))?;
        }
    }
    Ok(json!({ "linked": given.len() }))
}

/// `bill.link_scan` (once, at unlock): the rules for finding a payment got
/// better, so every bill that still waits is looked at again.
pub fn link_scan(tx: &Transaction) -> R<Value> {
    Ok(json!({ "linked": crate::bill::scan(tx)? }))
}

/// The kind the user picked, for the reader.
pub fn chosen(conn: &Connection, id: &str) -> crate::Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT json_extract(details, '$.kind_set') FROM bill WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

/// Payments (or money in) between two days, with everything the bank wrote
/// about them: the UPI id can be in an older line than the one kept.
fn txns(tx: &Transaction, from: Date, to: Date, money_in: bool, not: Option<&str>) -> R<Vec<Txn>> {
    let rows: Vec<(String, String, i64, String)> = tx
        .prepare(
            "SELECT t.id, t.booked_on, t.amount_minor, t.text || ' ' || coalesce((SELECT group_concat(o.text, ' ') \
              FROM observation o WHERE o.txn_id = t.id AND o.deleted_at IS NULL), '') || ' ' || coalesce(p.name, '') \
             FROM txn t LEFT JOIN d_txn d ON d.txn_id = t.id \
              AND d.line_no = (SELECT min(x.line_no) FROM d_txn x WHERE x.txn_id = t.id) \
             LEFT JOIN payee p ON p.id = d.payee_id \
             WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' \
             AND (t.amount_minor > 0) = ?3 AND t.booked_on BETWEEN ?1 AND ?2 AND t.id IS NOT ?4 \
             AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE (l.out_txn_id = t.id OR l.in_txn_id = t.id) \
              AND l.state = 'linked' AND l.deleted_at IS NULL) ORDER BY t.booked_on, t.id",
        )?
        .query_map(params![from.to_string(), to.to_string(), money_in, not], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, day, amount_minor, words)| {
            Some(Txn {
                id,
                day: Date::parse(&day)?,
                amount_minor,
                words,
                card: false,
            })
        })
        .collect())
}

fn details(conn: &Connection, id: &str) -> crate::Result<Value> {
    let d: Option<String> =
        conn.query_row("SELECT details FROM bill WHERE id = ?1", [id], |r| r.get(0))?;
    Ok(d.and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null))
}

fn around(d: Date, before: i64, after: i64) -> Option<(Date, Date)> {
    Some((d.add_days(-before)?, d.add_days(after)?))
}

/// The payment of a bill of this kind, by its own rule.
pub(crate) fn find(
    tx: &Transaction,
    id: &str,
    kind: Kind,
    total: Option<i64>,
    day: Option<Date>,
    merchant: Option<&str>,
    not: Option<&str>,
) -> R<Option<Pick>> {
    let d = details(tx, id)?;
    let date = |v: &Value| v.as_str().and_then(Date::parse);
    match kind {
        Kind::Bill => Ok(None),
        Kind::Upi => {
            // A screenshot with no date on it was taken on the day of the payment.
            let shot = d["taken"].as_str().and_then(|t| t.get(..10));
            let day = day.or(shot.and_then(Date::parse));
            let (Some(total), Some((from, to))) =
                (total, day.and_then(|d| around(d, core::NEAR, core::NEAR)))
            else {
                return Ok(None);
            };
            let txns = txns(tx, from, to, false, not)?;
            Ok(core::upi(total, day, d["upi"]["ref"].as_str(), &txns))
        }
        Kind::Train | Kind::Movie => {
            let Some(total) = total else { return Ok(None) };
            let t = &d["ticket"];
            let Some(travel) = date(&t["date"]).or(day) else {
                return Ok(None);
            };
            // The day it was booked, when the ticket says so, is as good as a bill's.
            let span = match date(&t["booked_on"]) {
                Some(b) => around(b, 1, core::NEAR),
                None => around(travel, core::BOOK_AHEAD, 1),
            };
            let Some((from, to)) = span else {
                return Ok(None);
            };
            let txns = txns(tx, from, to, false, not)?;
            Ok(core::ticket(kind, total, travel, merchant, &txns)
                // A movie ticket that is not sure goes through the shop bill's rules.
                .filter(|p| p.sure || kind == Kind::Train))
        }
        Kind::Salary => {
            let s = &d["salary"];
            let days = s["month"]
                .as_str()
                .and_then(core::salary_days)
                .or_else(|| date(&s["pay_date"]).or(day).and_then(|d| around(d, 10, 15)));
            let (Some(net), Some((from, to))) = (s["net"].as_i64(), days) else {
                return Ok(None);
            };
            Ok(core::salary(
                net,
                (from, to),
                &txns(tx, from, to, true, not)?,
            ))
        }
        Kind::Petrol => {
            // Nothing of a dashboard was read: it can be any photo, so nothing is said.
            if no_dashboard(&d) {
                return Ok(None);
            }
            // "2026-12-22 19:51:34": what the camera wrote into the file.
            let taken = d["taken"].as_str().unwrap_or_default();
            let shot = taken.get(..10).and_then(Date::parse);
            let on: String = match day.or(shot) {
                Some(d) => d.to_string(),
                // No date at all: it was added on the day it was taken.
                None => tx.query_row(
                    "SELECT date(created_at, 'localtime') FROM bill WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )?,
            };
            let mut fuel = fuel_on(tx, &on, not)?;
            let at = d["trip"]["time"]
                .as_str()
                .or(d["time"].as_str())
                .or_else(|| taken.get(11..16).filter(|_| taken.starts_with(&on)));
            // A card payment can reach the bank a day or two later: the user is asked.
            let mut late = 0;
            while fuel.is_empty() && late < 2 {
                late += 1;
                let Some(next) = Date::parse(&on).and_then(|d| d.add_days(late)) else {
                    break;
                };
                fuel = fuel_on(tx, &next.to_string(), not)?;
            }
            Ok(
                core::petrol(at.and_then(core::minutes), &fuel).map(|mut p| {
                    p.sure &= late == 0;
                    p
                }),
            )
        }
    }
}

/// Neither the trip, the total km nor the fuel blocks. The time alone can be the camera's.
fn no_dashboard(d: &Value) -> bool {
    ["trip_tenths", "odometer_km", "fuel_bars"]
        .iter()
        .all(|k| d["trip"][*k].is_null())
}

/// Dashboards with nothing on them that the app itself found, and that no reader looked at as a
/// bill yet (`trip.paper`). A pump's slip was read so until 2026-12-29. Newest first; one that the
/// reader failed on (it was off, or no model answered) comes last, at the next start again.
pub fn empty_dashboards(conn: &Connection) -> crate::Result<Vec<String>> {
    Ok(conn
        .prepare(
            "SELECT id FROM bill b WHERE deleted_at IS NULL AND state = 'read' AND filed_as IS NULL \
             AND json_extract(details, '$.kind') = 'petrol' AND json_type(details, '$.kind_set') IS NULL \
             AND json_array_length(coalesce(json_extract(details, '$.edited'), '[]')) = 0 \
             AND json_type(details, '$.trip.paper') IS NULL \
             AND coalesce(json_extract(details, '$.trip.trip_tenths'), json_extract(details, '$.trip.odometer_km'), \
              json_extract(details, '$.trip.fuel_bars')) IS NULL \
             AND NOT EXISTS (SELECT 1 FROM bill_page p WHERE p.page_id = b.id AND p.deleted_at IS NULL) \
             ORDER BY error IS NOT NULL, created_at DESC",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

/// A pump's slip left this payment. A dashboard that the app put there (often by that slip alone) looks
/// again: the payment's own words can still tell, or the slip's new payment.
pub(crate) fn slip_left(tx: &Transaction, slip: &str, txn: Option<&str>) -> R<()> {
    let Some(txn) = txn else { return Ok(()) };
    if !details(tx, slip)?["fuel"].is_object() {
        return Ok(());
    }
    let beside: Vec<String> = tx
        .prepare(
            "SELECT id FROM bill WHERE txn_id = ?1 AND id <> ?2 AND link_state = 'linked' AND source = 'auto' \
             AND deleted_at IS NULL AND state = 'read' AND json_extract(details, '$.kind') = 'petrol'",
        )?
        .query_map([txn, slip], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in beside {
        if !crate::bill::in_locked_period(tx, &id)? {
            crate::bill::put_link(tx, &id, "none", None)?;
            crate::bill::find_payment(tx, &id)?;
        }
    }
    Ok(())
}

/// The dashboards that wait look again: a pump's slip that got its payment tells of a fill.
pub(crate) fn look_at_dashboards(tx: &Transaction) -> R<()> {
    let waiting: Vec<String> = tx
        .prepare(
            "SELECT id FROM bill WHERE deleted_at IS NULL AND state = 'read' AND json_extract(details, '$.kind') = 'petrol' \
             AND link_state IN ('none', 'suggested') AND coalesce(source, 'auto') = 'auto' AND filed_as IS NULL",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in waiting {
        if crate::bill_page::main_of(tx, &id)?.is_none() {
            crate::bill::find_payment(tx, &id)?;
        }
    }
    Ok(())
}

/// The fuel payments of one day and the minute each was made, if anything says:
/// the bank's text, or a UPI screen linked to it.
fn fuel_on(tx: &Transaction, day: &str, not: Option<&str>) -> R<Vec<(String, Option<i64>)>> {
    let rows: Vec<(String, String, Option<String>, bool)> = tx
        .prepare(
            "SELECT t.id, t.text || ' ' || coalesce((SELECT p.name FROM payee p WHERE p.id = d.payee_id), ''), \
              (SELECT json_extract(b.details, '$.upi.time') FROM bill b WHERE b.txn_id = t.id AND b.link_state = 'linked' \
               AND b.deleted_at IS NULL AND json_extract(b.details, '$.kind') = 'upi' LIMIT 1), \
              coalesce(c.key = 'transport.fuel' OR lower(c.name) LIKE '%petrol%' OR lower(c.name) LIKE '%fuel%', 0) \
               OR EXISTS (SELECT 1 FROM bill s WHERE s.txn_id = t.id AND s.link_state = 'linked' AND s.deleted_at IS NULL \
                AND json_type(s.details, '$.fuel') = 'object') \
             FROM txn t LEFT JOIN d_txn d ON d.txn_id = t.id \
              AND d.line_no = (SELECT min(x.line_no) FROM d_txn x WHERE x.txn_id = t.id) \
             LEFT JOIN category c ON c.id = d.category_id \
             WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' AND t.amount_minor < 0 \
             AND (t.booked_on = ?1 OR EXISTS (SELECT 1 FROM bill s WHERE s.txn_id = t.id AND s.link_state = 'linked' \
              AND s.deleted_at IS NULL AND json_type(s.details, '$.fuel') = 'object' \
              AND ?1 = CASE WHEN EXISTS (SELECT 1 FROM json_each(s.details, '$.edited') e WHERE e.value = 'date') THEN s.bill_on \
                ELSE coalesce(substr(json_extract(s.details, '$.printed_on'), 1, 10), s.bill_on) END)) \
             AND t.id IS NOT ?2 ORDER BY t.rowid",
        )?
        .query_map(params![day, not], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows
        .into_iter()
        .filter(|(_, words, _, fuel)| *fuel || pennywise_core::fuel::sells(words))
        .map(|(id, words, screen, _)| {
            let at = screen
                .as_deref()
                .and_then(core::minutes)
                .or_else(|| clock_in(&words));
            (id, at)
        })
        .collect())
}

/// "14:05" or "14:05:33" in a bank's text.
fn clock_in(words: &str) -> Option<i64> {
    words
        .split(|c: char| !(c.is_ascii_digit() || c == ':'))
        .filter(|w| matches!(w.len(), 5 | 8) && w.as_bytes()[2] == b':')
        .find_map(core::minutes)
}

/// A UPI screen was linked: the remark typed there is the payment's note, when
/// it has none. A remark that names a thing is the bill's item instead.
pub(crate) fn on_link(tx: &Transaction, txn_id: &str, d: &Value) -> R<()> {
    if d["kind"] != "upi" || d["upi"]["remark_is"] == "item" {
        return Ok(());
    }
    let Some(remark) = d["upi"]["remark"].as_str().filter(|r| !r.trim().is_empty()) else {
        return Ok(());
    };
    let has: Option<String> = tx
        .query_row(
            "SELECT note FROM txn_user WHERE txn_id = ?1",
            [txn_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    if has.is_none_or(|n| n.trim().is_empty()) {
        crate::ledger::txn_note(
            tx,
            &crate::ledger::TxnNote {
                id: txn_id.into(),
                note: remark.into(),
            },
        )?;
    }
    Ok(())
}

fn fill(d: &Value) -> core::Fill {
    core::Fill {
        trip_tenths: d["trip"]["trip_tenths"].as_i64(),
        trip_sure: d["trip"]["trip_sure"] == true,
        odometer_km: d["trip"]["odometer_km"].as_i64(),
    }
}

/// What this kind works out to, for the screen: the sums of a salary slip, and
/// the kilometres and their cost since the fill before this one.
///
/// `fills` is filled at the first petrol payment and serves all bills of one list.
pub(crate) fn facts(
    conn: &Connection,
    b: &crate::bill::BillView,
    fills: &mut Option<Vec<FuelPhoto>>,
) -> crate::Result<Value> {
    let Some(d) = &b.details else {
        return Ok(Value::Null);
    };
    let amounts = |v: &Value| -> Vec<i64> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l["amount"].as_i64())
            .collect()
    };
    Ok(match Kind::of(d["kind"].as_str()) {
        Kind::Salary => {
            let s = &d["salary"];
            let checks: Vec<Value> = core::salary_checks(
                &amounts(&s["earnings"]),
                &amounts(&s["deductions"]),
                s["gross"].as_i64(),
                s["total_deductions"].as_i64(),
                s["net"].as_i64(),
            )
            .into_iter()
            .map(|c| json!({ "what": c.what, "got_minor": c.got_minor, "says_minor": c.says_minor, "ok": c.ok }))
            .collect();
            json!({ "checks": checks })
        }
        kind if b.link_state == "linked"
            && (kind == Kind::Petrol || (kind == Kind::Bill && d["fuel"].is_object())) =>
        {
            let Some(t) = &b.txn else {
                return Ok(Value::Null);
            };
            let all = match fills {
                Some(f) => f,
                None => fills.insert(fuel_photos(conn)?),
            };
            fill_facts(all, t, kind, d)
        }
        _ => Value::Null,
    })
}

/// The litres on a pump's slip: its first line.
fn litres_ml(d: &Value) -> Option<i64> {
    let q = d["fuel"]
        .is_object()
        .then(|| d["items"][0]["qty"].as_f64())??;
    (q > 0.0 && q < 500.0).then(|| (q * 1_000.0).round() as i64)
}

/// A photo of a fill that is linked to a payment: the dashboard, the pump's slip or both.
pub(crate) struct FuelPhoto {
    txn: String,
    booked_on: String,
    vehicle: Option<String>,
    dash: bool,
    slip: bool,
    details: Value,
}

/// Every one of them, the oldest photo first. The details of all bills are read for this, so a
/// list does it one time and not for each fill.
fn fuel_photos(conn: &Connection) -> crate::Result<Vec<FuelPhoto>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT o.txn_id, t.booked_on, {}, coalesce(json_extract(o.details, '$.kind') = 'petrol', 0) AS dash, \
             coalesce(json_type(o.details, '$.fuel') = 'object', 0) AS slip, o.details \
             FROM bill o JOIN txn t ON t.id = o.txn_id \
             WHERE o.deleted_at IS NULL AND o.link_state = 'linked' AND (dash OR slip) ORDER BY o.created_at, o.id",
            crate::vehicle::OF_TXN
        ))?
        .query_map([], |r| {
            Ok(FuelPhoto {
                txn: r.get(0)?,
                booked_on: r.get(1)?,
                vehicle: r.get(2)?,
                dash: r.get(3)?,
                slip: r.get(4)?,
                details: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or(Value::Null),
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// One fill from its two photos, the dashboard and the pump's slip, on the same
/// payment: what the other photo knows, and the km since the fill before.
fn fill_facts(all: &[FuelPhoto], t: &Value, kind: Kind, d: &Value) -> Value {
    let id = t["id"].as_str().unwrap_or_default();
    let day = t["booked_on"].as_str().unwrap_or_default();
    let dash_of = |txn: &str| all.iter().find(|f| f.dash && f.txn == txn);
    let slip_of = |txn: &str| all.iter().find(|f| f.slip && f.txn == txn);
    let details = |f: Option<&FuelPhoto>| f.map_or(Value::Null, |f| f.details.clone());
    let (dash, slip) = if kind == Kind::Petrol {
        (d.clone(), details(slip_of(id)))
    } else {
        (details(dash_of(id)), d.clone())
    };
    let paid = -t["amount_minor"].as_i64().unwrap_or(0);
    // The car's fill says nothing about the scooter: only fills of the same vehicle are compared.
    // Fills with no vehicle are compared among each other, as before there were vehicles.
    let vehicle = all
        .iter()
        .find(|f| f.txn == id)
        .and_then(|f| f.vehicle.as_deref());
    // The newest day, and on one day the newest photo (they are in that order).
    let last = all
        .iter()
        .filter(|f| {
            f.dash && f.txn != id && f.booked_on.as_str() < day && f.vehicle.as_deref() == vehicle
        })
        .max_by(|a, b| a.booked_on.cmp(&b.booked_on));
    let mut since = Value::Null;
    if let Some(last) = last {
        let (o, on) = (&last.details, last.booked_on.as_str());
        if let Some((tenths, per_km)) = core::since_last(fill(&dash), fill(o), paid) {
            let bars = |d: &Value| d["trip"]["fuel_bars"].as_i64();
            // A fill in between with no dashboard photo, or with no vehicle yet: its litres are
            // missing, so nothing is said.
            let between = all.iter().any(|f| {
                f.slip
                    && f.txn != id
                    && f.txn != last.txn
                    && (on..=day).contains(&f.booked_on.as_str())
                    && (f.vehicle.is_none() || f.vehicle.as_deref() == vehicle)
            });
            let each = slip_of(&last.txn)
                .and_then(|f| litres_ml(&f.details))
                .filter(|_| !between)
                .and_then(|ml| core::per_litre(tenths, ml, bars(&dash), bars(o)));
            since = json!({ "on": on, "km_tenths": tenths, "per_km_minor": per_km, "km_per_litre_tenths": each });
        }
    }
    json!({
        "since": since,
        "litres_ml": litres_ml(&slip),
        "rate": slip["items"][0]["rate"].as_f64().filter(|_| slip["fuel"].is_object()),
        "trip_tenths": dash["trip"]["trip_tenths"],
        "fuel_bars": dash["trip"]["fuel_bars"],
    })
}
