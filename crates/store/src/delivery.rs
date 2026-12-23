//! "Received it?" (`delivery`). The guess and the date are in
//! `pennywise_core::delivery` and are worked out each time; only the user's
//! answer is stored, on the payment, or on a bill that has no payment yet. An
//! answer on a bill counts for its payment after the two are linked, and the
//! payment's own answer wins.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::Date;
use pennywise_core::delivery::{self as core, Bill};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// It came.
    Received,
    /// Ask again in a few days.
    NotYet,
    /// Nothing to wait for.
    NotOnline,
    /// Wait for it, on the date the bill says (else a week).
    Wait,
    /// Wait until `due_on`.
    Date,
    /// Forget the answer: back to the guess.
    Auto,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Set {
    #[serde(default)]
    pub txn_id: Option<String>,
    #[serde(default)]
    pub bill_id: Option<String>,
    pub action: Action,
    #[serde(default)]
    pub due_on: Option<String>,
}

/// Today on the user's clock.
pub fn today(conn: &Connection) -> crate::Result<Date> {
    let s: String = conn.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?;
    Ok(Date::parse(&s).expect("a date"))
}

/// `delivery.set`: the user's answer for a payment or a bill.
pub fn set(tx: &Transaction, a: &Set) -> R<Value> {
    let (column, id) = target(tx, a)?;
    let due = match (a.action, &a.due_on) {
        (Action::Date, Some(d)) => {
            Some(Date::parse(d).ok_or_else(|| rejected("date: use YYYY-MM-DD"))?)
        }
        (Action::Date, None) => return Err(rejected("pick the date it comes")),
        (_, None) => None,
        (_, Some(_)) => return Err(rejected("a date goes with the date action only")),
    };
    let old: Option<(String, Option<String>)> = tx
        .query_row(
            &format!("SELECT id, due_on FROM delivery WHERE {column} = ?1 AND deleted_at IS NULL"),
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if a.action == Action::Auto {
        // The answers given on its bills go too, else one of them would count now.
        tx.execute(
            &format!(
                "UPDATE delivery SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE deleted_at IS NULL \
                 AND (id = ?1 OR (?2 = 'txn_id' AND bill_id IN \
                 (SELECT b.id FROM bill b WHERE b.txn_id = ?3 AND b.link_state = 'linked' AND b.deleted_at IS NULL)))"
            ),
            params![old.as_ref().map(|o| &o.0), column, id],
        )?;
        return Ok(json!({ column: id }));
    }
    let state = match a.action {
        Action::Received => "received",
        Action::NotOnline => "not_online",
        _ => "waiting",
    };
    // "Received" and "Not yet" keep a date set by hand.
    let due = match a.action {
        Action::Received | Action::NotYet => old.as_ref().and_then(|o| o.1.clone()),
        _ => due.map(|d| d.to_string()),
    };
    let snooze = (a.action == Action::NotYet)
        .then(|| today(tx).map(|d| d.add_days(core::SNOOZE_DAYS)))
        .transpose()?
        .flatten()
        .map(|d| d.to_string());
    match old {
        Some((row, _)) => tx.execute(
            &format!(
                "UPDATE delivery SET state = ?2, due_on = ?3, snooze_until = ?4, updated_at = {NOW_SQL} WHERE id = ?1"
            ),
            params![row, state, due, snooze],
        )?,
        None => tx.execute(
            &format!(
                "INSERT INTO delivery (id, {column}, state, due_on, snooze_until, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, {NOW_SQL}, {NOW_SQL})"
            ),
            params![new_id(), id, state, due, snooze],
        )?,
    };
    Ok(json!({ column: id, "state": state }))
}

/// The column and id the answer is stored on: the payment when there is one.
fn target(tx: &Transaction, a: &Set) -> R<(&'static str, String)> {
    match (&a.txn_id, &a.bill_id) {
        (Some(t), None) => {
            let ok: bool = tx.query_row(
                "SELECT count(*) > 0 FROM txn WHERE id = ?1 AND deleted_at IS NULL",
                [t],
                |r| r.get(0),
            )?;
            if !ok {
                return Err(rejected("that payment no longer exists"));
            }
            Ok(("txn_id", t.clone()))
        }
        (None, Some(b)) => {
            // A page answers for its main bill.
            let b = crate::bill_page::main_of(tx, b)?.unwrap_or_else(|| b.clone());
            let linked: Option<Option<String>> = tx
                .query_row(
                    "SELECT CASE WHEN link_state = 'linked' THEN txn_id END FROM bill \
                     WHERE id = ?1 AND deleted_at IS NULL",
                    [&b],
                    |r| r.get(0),
                )
                .optional()?;
            match linked {
                None => Err(rejected("that bill no longer exists")),
                Some(Some(t)) => Ok(("txn_id", t)),
                Some(None) => Ok(("bill_id", b)),
            }
        }
        _ => Err(rejected("name one payment or one bill")),
    }
}

struct Answer {
    state: String,
    due_on: Option<Date>,
    snooze_until: Option<Date>,
}

fn date(r: &Row, i: usize) -> rusqlite::Result<Option<Date>> {
    Ok(r.get::<_, Option<String>>(i)?
        .as_deref()
        .and_then(Date::parse))
}

struct BillRow {
    id: String,
    txn_id: Option<String>,
    linked: bool,
    ignored: bool,
    day: Option<Date>,
    total_minor: Option<i64>,
    says: Bill,
}

/// One order that waits, came, or that the user said is none.
#[derive(Debug, Serialize)]
pub struct Delivery {
    pub txn_id: Option<String>,
    pub bill_id: Option<String>,
    /// `waiting`, `received` or `not_online`.
    pub state: String,
    pub due_on: String,
    /// The day is here: ask "Received it?".
    pub ask: bool,
    /// The user answered (else it is a guess).
    pub by_user: bool,
    pub name: String,
    pub bought_on: String,
    pub amount_minor: Option<i64>,
}

/// Every order with an answer, and the guessed ones of the last days.
/// Waiting ones first, the soonest on top.
pub fn list(conn: &Connection, today: Date) -> crate::Result<Vec<Delivery>> {
    let from = today.add_days(-core::GUESS_DAYS).unwrap_or(today);
    let (mut on_txn, mut on_bill) = (HashMap::new(), HashMap::new());
    let mut st = conn.prepare(
        "SELECT txn_id, bill_id, state, due_on, snooze_until FROM delivery WHERE deleted_at IS NULL",
    )?;
    let mut q = st.query([])?;
    while let Some(r) = q.next()? {
        let a = Answer {
            state: r.get(2)?,
            due_on: date(r, 3)?,
            snooze_until: date(r, 4)?,
        };
        match r.get::<_, Option<String>>(0)? {
            Some(t) => on_txn.insert(t, a),
            None => on_bill.insert(r.get::<_, String>(1)?, a),
        };
    }
    let bills = bills(conn, from)?;
    let mut by_txn: HashMap<&str, Vec<&BillRow>> = HashMap::new();
    for b in bills.iter().filter(|b| b.linked) {
        if let Some(t) = &b.txn_id {
            by_txn.entry(t).or_default().push(b);
        }
    }

    let mut out = Vec::new();
    let mut shown: HashSet<String> = HashSet::new();
    // Payments: money out that is no transfer and was not paid back.
    let mut st = conn.prepare(
        "SELECT t.id, t.booked_on, t.amount_minor, t.text, p.name, \
         EXISTS (SELECT 1 FROM transfer_link l WHERE (l.out_txn_id = t.id OR l.in_txn_id = t.id) \
          AND l.state = 'linked' AND l.deleted_at IS NULL) \
         OR EXISTS (SELECT 1 FROM refund_link f WHERE f.purchase_txn_id = t.id \
          AND f.state IN ('linked', 'pending') AND f.deleted_at IS NULL) \
         FROM txn t LEFT JOIN d_txn d ON d.txn_id = t.id \
          AND d.line_no = (SELECT min(x.line_no) FROM d_txn x WHERE x.txn_id = t.id) \
         LEFT JOIN payee p ON p.id = d.payee_id \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' AND t.amount_minor < 0 \
         AND (t.booked_on >= ?1 OR EXISTS (SELECT 1 FROM delivery v WHERE v.txn_id = t.id AND v.deleted_at IS NULL) \
          OR EXISTS (SELECT 1 FROM delivery v JOIN bill b ON b.id = v.bill_id WHERE b.txn_id = t.id \
           AND b.link_state = 'linked' AND b.deleted_at IS NULL AND v.deleted_at IS NULL))",
    )?;
    let mut q = st.query([from.to_string()])?;
    while let Some(r) = q.next()? {
        let id: String = r.get(0)?;
        let Some(bought) = date(r, 1)? else { continue };
        let amount: i64 = r.get(2)?;
        let text: String = r.get(3)?;
        let payee: Option<String> = r.get(4)?;
        let no_goods: bool = r.get(5)?;
        let mine = by_txn.get(id.as_str()).map_or(&[][..], Vec::as_slice);
        // The bill that is the order, else any bill of the payment.
        let bill = mine
            .iter()
            .find(|b| b.says.is_order())
            .or(mine.first())
            .copied();
        let answer = on_txn
            .get(&id)
            .or_else(|| mine.iter().find_map(|b| on_bill.get(&b.id)));
        if answer.is_none() {
            let words = format!("{text} {}", payee.as_deref().unwrap_or_default());
            if no_goods || bought < from || !core::looks_online(&words, bill.map(|b| &b.says)) {
                continue;
            }
        }
        let name = bill
            .map(|b| b.says.merchant.clone())
            .filter(|n| !n.is_empty())
            .or(payee)
            .unwrap_or(text);
        shown.insert(id.clone());
        out.push(entry(
            Some(id),
            bill.map(|b| b.id.clone()),
            name,
            bought,
            Some(-amount),
            bill.and_then(|b| b.says.delivery_on),
            answer,
            today,
        ));
    }
    // Bills whose payment is not here yet.
    for b in bills.iter().filter(|b| !b.linked) {
        let answer = on_bill.get(&b.id);
        let bought = b.day.unwrap_or(today);
        if answer.is_none()
            && (b.ignored
                || b.day.is_none_or(|d| d < from)
                || !b.says.is_order()
                // Its suggested payment shows already.
                || b.txn_id.as_ref().is_some_and(|t| shown.contains(t)))
        {
            continue;
        }
        out.push(entry(
            None,
            Some(b.id.clone()),
            b.says.merchant.clone(),
            bought,
            b.total_minor,
            b.says.delivery_on,
            answer,
            today,
        ));
    }
    out.sort_by(|a, b| {
        (a.state != "waiting", &a.due_on, &a.name).cmp(&(b.state != "waiting", &b.due_on, &b.name))
    });
    Ok(out)
}

#[allow(clippy::too_many_arguments)] // one row of the answer, built in two places
fn entry(
    txn_id: Option<String>,
    bill_id: Option<String>,
    name: String,
    bought: Date,
    amount_minor: Option<i64>,
    on_bill: Option<Date>,
    answer: Option<&Answer>,
    today: Date,
) -> Delivery {
    let state = answer.map_or("waiting", |a| a.state.as_str()).to_string();
    let due = core::due_on(
        bought,
        on_bill,
        answer.and_then(|a| a.due_on),
        answer.and_then(|a| a.snooze_until),
    );
    Delivery {
        ask: state == "waiting" && due <= today,
        txn_id,
        bill_id,
        state,
        due_on: due.to_string(),
        by_user: answer.is_some(),
        name,
        bought_on: bought.to_string(),
        amount_minor,
    }
}

/// Read bills that can matter: recent ones, and those with an answer or a payment.
fn bills(conn: &Connection, from: Date) -> crate::Result<Vec<BillRow>> {
    let mut st = conn.prepare(
        "SELECT b.id, b.txn_id, b.link_state = 'linked', b.filed_as IS 'ignored', b.bill_on, b.total_minor, \
         coalesce(b.merchant, ''), coalesce(json_extract(b.details, '$.platform'), ''), \
         coalesce(json_extract(b.details, '$.order_id'), '') <> '', json_extract(b.details, '$.delivery_date'), \
         (SELECT json_group_array(c.label) FROM d_bill_charge c WHERE c.bill_id = b.id AND c.kind = 'fee') \
         FROM bill b WHERE b.deleted_at IS NULL AND b.state = 'read' \
         AND coalesce(json_extract(b.details, '$.kind'), 'bill') = 'bill' \
         AND NOT EXISTS (SELECT 1 FROM bill_page p WHERE p.page_id = b.id AND p.deleted_at IS NULL) \
         AND (b.bill_on >= ?1 OR b.txn_id IS NOT NULL \
          OR EXISTS (SELECT 1 FROM delivery v WHERE v.bill_id = b.id AND v.deleted_at IS NULL)) \
         ORDER BY b.created_at, b.id",
    )?;
    let rows = st.query_map([from.to_string()], |r| {
        Ok(BillRow {
            id: r.get(0)?,
            txn_id: r.get(1)?,
            linked: r.get(2)?,
            ignored: r.get(3)?,
            day: date(r, 4)?,
            total_minor: r.get(5)?,
            says: Bill {
                merchant: r.get(6)?,
                platform: r.get(7)?,
                has_order_id: r.get(8)?,
                delivery_on: date(r, 9)?,
                fee_labels: serde_json::from_str(&r.get::<_, String>(10)?).unwrap_or_default(),
            },
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
