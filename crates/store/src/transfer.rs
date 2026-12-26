//! Transfers between the user's own accounts, UPI Lite top-ups and card bill
//! payments (build step 5, `docs/FEATURES.md`). They are money that moves:
//! never income, never spending.
//!
//! [`scan`] runs the core detector over all payments after every fetch, as the
//! widget does: a sure finding is linked at once, also when the payment has a
//! category; a weaker one is a suggestion the user confirms or rejects. A
//! rejected link stays, so the same pair never comes back. Every change is a command: history and undo.
//! `derive.rs` reads linked rows and counts both sides as moved.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::Date;
use pennywise_core::transfer::{self as core, Kind};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub out_txn_id: String,
    #[serde(default)]
    pub in_txn_id: Option<String>,
    pub kind: Kind,
    /// A card bill whose card side is not here: the card it paid. "" is a card that is not in the app.
    #[serde(default)]
    pub card_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkId {
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetKind {
    pub id: String,
    pub kind: Kind,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Scan {}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Find {
    /// Also hide proven copies first.
    #[serde(default)]
    pub all: bool,
}

/// `transfer.scan`: the user's "Find transfers".
pub fn find(tx: &Transaction, a: &Find) -> R<Value> {
    let copies = if a.all {
        crate::refund::merge_proven(tx)?
    } else {
        0
    };
    let mut r = scan(tx)?;
    r["copies"] = json!(copies);
    Ok(r)
}

/// An automatic link as it is saved.
struct Auto {
    id: String,
    out: String,
    inn: Option<String>,
    kind: String,
    fee: Option<i64>,
    state: String,
}

/// Also run after every import: work out every automatic transfer again, over
/// all payments, as the widget does after every fetch. New ones are added, and
/// one that no longer holds (a one-sided one whose other side came, a guess of
/// an older version) goes. What the user decided about a payment always stays.
pub fn scan(tx: &Transaction) -> R<Value> {
    join_card_sides(tx)?;
    // Payments the user decided about: "not a transfer", a transfer or a refund
    // of their own.
    let decided: HashSet<String> = tx
        .prepare(
            "SELECT out_txn_id FROM transfer_link WHERE deleted_at IS NULL AND (source = 'user' OR state = 'rejected') \
             UNION SELECT in_txn_id FROM transfer_link WHERE deleted_at IS NULL AND in_txn_id IS NOT NULL \
               AND (source = 'user' OR state = 'rejected') \
             UNION SELECT refund_txn_id FROM refund_link WHERE deleted_at IS NULL AND state = 'linked' \
             UNION SELECT purchase_txn_id FROM refund_link WHERE deleted_at IS NULL AND state = 'linked'",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut st = tx.prepare(
        "SELECT t.id, t.account_id, t.booked_on, t.amount_minor, t.text, a.last4, \
         lower(coalesce(a.institution, '') || ' ' || a.name), a.kind = 'credit_card', \
         (SELECT c.key FROM category c WHERE c.id = u.category_id), \
         u.category_id IS NOT NULL OR u.flow IS NOT NULL \
           OR EXISTS (SELECT 1 FROM txn_alloc x WHERE x.txn_id = t.id AND x.deleted_at IS NULL), \
         coalesce(u.note, '') \
         FROM txn t JOIN account a ON a.id = t.account_id \
         LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status IN ('settled', 'pending') \
         AND LOCKFREE ORDER BY t.booked_on, t.id"
            .replace("LOCKFREE", crate::lock::NOT_LOCKED)
            .as_str(),
    )?;
    let txns: Vec<core::Tx> = st
        .query_map([], |r| {
            let day: String = r.get(2)?;
            let names: String = r.get(6)?;
            let category: Option<String> = r.get(8)?;
            Ok(Date::parse(&day).map(|day| {
                Ok::<_, rusqlite::Error>(core::Tx {
                    id: r.get(0)?,
                    account_id: r.get(1)?,
                    day,
                    amount_minor: r.get(3)?,
                    text: r.get(4)?,
                    last4: r.get(5)?,
                    bank: bank_of(&names),
                    credit: r.get(7)?,
                    marked: match category.as_deref() {
                        Some("transfer.own") => Some(Kind::Own),
                        Some("transfer.card_bill") => Some(Kind::CardBill),
                        _ => None,
                    },
                    decided: r.get(9)?,
                    note: r.get(10)?,
                })
            }))
        })?
        .filter_map(|r| r.transpose().map(|r| r.and_then(|x| x)))
        .collect::<Result<_, _>>()?;
    drop(st);
    let seen: HashSet<&str> = txns.iter().map(|t| t.id.as_str()).collect();
    // A locked account's payments are not looked at, so their links stay.
    let hidden: HashSet<String> = tx
        .prepare(
            "SELECT id FROM txn WHERE deleted_at IS NULL AND merged_into IS NULL \
             AND status IN ('settled', 'pending')",
        )?
        .query_map([], |r| r.get::<_, String>(0))?
        .filter(|r| r.as_ref().map_or(true, |id| !seen.contains(id.as_str())))
        .collect::<Result<_, _>>()?;
    let mut autos: Vec<Auto> = tx
        .prepare(
            "SELECT id, out_txn_id, in_txn_id, kind, fee_minor, state FROM transfer_link \
             WHERE deleted_at IS NULL AND source = 'auto' AND state <> 'rejected'",
        )?
        .query_map([], |r| {
            Ok(Auto {
                id: r.get(0)?,
                out: r.get(1)?,
                inn: r.get(2)?,
                kind: r.get(3)?,
                fee: r.get(4)?,
                state: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut taken: HashSet<String> = decided;
    autos.retain(|a| {
        let keep = hidden.contains(&a.out) || a.inn.as_ref().is_some_and(|i| hidden.contains(i));
        if keep {
            taken.insert(a.out.clone());
            taken.extend(a.inn.clone());
        }
        !keep
    });

    // Bills that are paid already: by the user's word, or by a payment of a locked account.
    let settled = |id: &String| taken.contains(id) || hidden.contains(id);
    let mut paid = Vec::new();
    let to_card: HashMap<String, String> = went(tx)?
        .into_iter()
        .filter_map(|(id, w)| Some((id, w.account_id?)))
        .collect();
    let rows: Vec<(String, String, i64, Option<String>)> = tx
        .prepare(
            "SELECT o.id, o.booked_on, -o.amount_minor, i.account_id FROM transfer_link l \
             JOIN txn o ON o.id = l.out_txn_id LEFT JOIN txn i ON i.id = l.in_txn_id \
             WHERE l.deleted_at IS NULL AND l.state = 'linked' AND o.deleted_at IS NULL \
             AND o.merged_into IS NULL AND o.status IN ('settled', 'pending') ORDER BY o.booked_on, o.id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    for (id, day, amount, pair) in rows {
        if settled(&id)
            && let Some(day) = Date::parse(&day)
            && let Some(card) = pair.or_else(|| to_card.get(&id).cloned())
        {
            paid.push((card, day, amount));
        }
    }
    let ruled = core::Ruled {
        ids: taken.clone(),
        paid,
    };
    let found: Vec<core::Found> = core::detect_with(&txns, &cards(tx)?, &ruled)
        .into_iter()
        .filter(|f| {
            !taken.contains(&f.out_id) && f.in_id.as_ref().is_none_or(|i| !taken.contains(i))
        })
        .collect();
    let state = |f: &core::Found| {
        if f.certainty >= 3 {
            "linked"
        } else {
            "suggested"
        }
    };
    let same = |a: &Auto, f: &core::Found| {
        a.out == f.out_id
            && a.inn == f.in_id
            && a.kind == f.kind.as_str()
            && a.fee == f.fee_minor
            && a.state == state(f)
    };
    let by_out: HashMap<&str, &Auto> = autos.iter().map(|a| (a.out.as_str(), a)).collect();
    let (fresh, kept): (Vec<_>, Vec<_>) = found
        .iter()
        .partition(|f| by_out.get(f.out_id.as_str()).is_none_or(|a| !same(a, f)));
    let kept: HashSet<&str> = kept.iter().map(|f| f.out_id.as_str()).collect();
    let mut removed = 0;
    for a in autos.iter().filter(|a| !kept.contains(a.out.as_str())) {
        removed += 1;
        tx.execute(
            &format!("UPDATE transfer_link SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1"),
            [&a.id],
        )?;
    }
    let (mut linked, mut suggested) = (0, 0);
    for f in fresh {
        if f.certainty >= 3 {
            linked += 1;
            // A move is not a refund: an open suggestion goes.
            for id in std::iter::once(&f.out_id).chain(&f.in_id) {
                tx.execute(
                    &format!(
                        "UPDATE refund_link SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE deleted_at IS NULL \
                         AND state = 'suggested' AND (refund_txn_id = ?1 OR purchase_txn_id = ?1)"
                    ),
                    [id],
                )?;
            }
        } else {
            suggested += 1;
        }
        tx.execute(
            &format!(
                "INSERT INTO transfer_link (id, out_txn_id, in_txn_id, kind, fee_minor, certainty, state, source, \
                 created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'auto', {NOW_SQL}, {NOW_SQL})"
            ),
            params![new_id(), f.out_id, f.in_id, f.kind.as_str(), f.fee_minor, f.certainty, state(f)],
        )?;
    }
    Ok(json!({ "linked": linked, "suggested": suggested, "removed": removed }))
}

/// The user's cards with the bills of the last months, for [`core::card_of`]. A bill can be paid from
/// the day it closes to two weeks after its due day.
pub fn cards(conn: &Connection) -> crate::Result<Vec<core::Card>> {
    let mut out: Vec<core::Card> = conn
        .prepare_cached(
            "SELECT id, lower(coalesce(institution, '') || ' ' || name), last4 FROM account \
             WHERE kind = 'credit_card' AND deleted_at IS NULL AND archived_at IS NULL ORDER BY id",
        )?
        .query_map([], |r| {
            Ok(core::Card {
                account_id: r.get(0)?,
                bank: bank_of(&r.get::<_, String>(1)?),
                last4: r.get(2)?,
                bills: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut st = conn.prepare_cached(
        "SELECT closes_on, due_on, amount_minor FROM card_statement \
         WHERE account_id = ?1 AND deleted_at IS NULL ORDER BY closes_on DESC LIMIT 12",
    )?;
    for c in &mut out {
        c.bills = st
            .query_map([&c.account_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter_map(|(from, due, amount)| {
                Some((
                    Date::parse(&from)?,
                    Date::parse(&due)?.add_days(14)?,
                    amount,
                ))
            })
            .collect();
        // The bank's page also names the last payment it got.
        if let Some(s) = crate::card::state(conn, &c.account_id)?
            && let (Some(paid), Some(on)) = (s.read.last_payment, &s.read.last_payment_on)
            && let Some(on) = Date::parse(on)
            && let (Some(from), Some(to)) = (on.add_days(-4), on.add_days(1))
        {
            c.bills.push((from, to, paid.abs()));
        }
    }
    Ok(out)
}

/// Where a card bill went whose card side is not here: the card, or only its bank.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Went {
    pub account_id: Option<String>,
    pub bank: Option<String>,
    pub last4: Option<String>,
    /// The user said: a card that is not in the app.
    pub other: bool,
}

/// Every linked card bill with one side, and where it went as far as the payment tells.
pub fn went(conn: &Connection) -> crate::Result<HashMap<String, Went>> {
    type Row = (String, String, String, i64, String);
    let rows: Vec<Row> = conn
        .prepare_cached(
            "SELECT t.id, t.text, coalesce(u.note, ''), t.amount_minor, t.booked_on FROM transfer_link l \
             JOIN txn t ON t.id = l.out_txn_id AND t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' \
             LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
             WHERE l.deleted_at IS NULL AND l.kind = 'card_bill' AND l.state <> 'rejected' AND l.in_txn_id IS NULL",
        )?
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<_, _>>()?;
    if rows.is_empty() {
        return Ok(HashMap::new());
    }
    let cards = cards(conn)?;
    let mut chosen = HashMap::new();
    for (id, ..) in &rows {
        if let Some(c) = paid_card(conn, id)? {
            chosen.insert(id.clone(), c);
        }
    }
    Ok(rows
        .into_iter()
        .filter_map(|(id, text, note, amount, day)| {
            let day = Date::parse(&day)?;
            let said = chosen
                .get(&id)
                .and_then(|c| cards.iter().find(|k| &k.account_id == c));
            let elsewhere = chosen.get(&id).is_some_and(|c| c.is_empty());
            let guess = || {
                core::card_of(&text, &note, day, amount, &cards).or_else(|| {
                    match cards.as_slice() {
                        [c] if !core::names_another_bank(&text, &note, c.bank.as_deref()) => {
                            Some(c)
                        }
                        _ => None,
                    }
                })
            };
            let w = match said.or_else(|| (!elsewhere).then(guess).flatten()) {
                Some(c) => Went {
                    account_id: Some(c.account_id.clone()),
                    bank: c.bank.clone(),
                    last4: c.last4.clone(),
                    other: false,
                },
                None if elsewhere => Went {
                    bank: core::card_bank(&note).map(Into::into),
                    other: true,
                    ..Default::default()
                },
                None => Went {
                    bank: Some(core::card_bank(&note)?.into()),
                    ..Default::default()
                },
            };
            Some((id, w))
        })
        .collect())
}

/// The bank of an account, from its bank name and its own name.
fn bank_of(names: &str) -> Option<String> {
    let words: Vec<&str> = names.split(|c: char| !c.is_alphanumeric()).collect();
    let has = |w: &str| words.contains(&w);
    let bank = if has("sbi") || names.contains("state bank") {
        "sbi"
    } else if has("hdfc") {
        "hdfc"
    } else if has("icici") {
        "icici"
    } else if has("axis") {
        "axis"
    } else {
        return None;
    };
    Some(bank.into())
}

struct Side {
    account_id: String,
    amount: i64,
}

fn side(tx: &Transaction, id: &str) -> R<Side> {
    tx.query_row(
        "SELECT account_id, amount_minor FROM txn WHERE id = ?1 AND deleted_at IS NULL \
         AND merged_into IS NULL AND status <> 'void'",
        [id],
        |r| {
            Ok(Side {
                account_id: r.get(0)?,
                amount: r.get(1)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| rejected("that payment no longer exists"))
}

/// The fee of a pair, checked against the kind.
fn fee_for(kind: Kind, out: &Side, inn: Option<&Side>) -> R<Option<i64>> {
    if out.amount >= 0 {
        return Err(rejected("a transfer starts with money going out"));
    }
    let Some(inn) = inn else {
        return match kind {
            Kind::FeeOnly => Err(rejected(
                "a transfer with a fee needs the money that came in",
            )),
            _ => Ok(None),
        };
    };
    if inn.amount <= 0 {
        return Err(rejected("the other side must be money coming in"));
    }
    if inn.account_id == out.account_id {
        return Err(rejected(
            "a transfer moves money between two different accounts",
        ));
    }
    let gap = -out.amount - inn.amount;
    match kind {
        Kind::FeeOnly if gap > 0 => Ok(Some(gap)),
        Kind::FeeOnly => Err(rejected("money in must be a little less than money out")),
        _ if gap != 0 => Err(rejected(
            "both sides must be the same amount; use a transfer with a fee",
        )),
        _ => Ok(None),
    }
}

/// Soft-remove any other decision about these payments, so the new one is the
/// only one (undo brings them back).
fn clear(tx: &Transaction, keep: Option<&str>, ids: &[&str]) -> R<()> {
    for id in ids {
        tx.execute(
            &format!(
                "UPDATE transfer_link SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
                 WHERE deleted_at IS NULL AND (out_txn_id = ?1 OR in_txn_id = ?1) AND id IS NOT ?2"
            ),
            params![id, keep],
        )?;
    }
    Ok(())
}

fn paid_card_key(txn_id: &str) -> String {
    format!("card_bill.to:{txn_id}")
}

/// The card that the user chose for a bill payment.
fn save_paid_card(tx: &Transaction, txn_id: &str, card: Option<&str>) -> R<()> {
    let key = paid_card_key(txn_id);
    match card {
        Some(c) => tx.execute(
            &format!(
                "INSERT INTO setting (key, value, updated_at) VALUES (?1, ?2, {NOW_SQL}) \
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at, deleted_at = NULL"
            ),
            params![key, json!(c).to_string()],
        )?,
        None => tx.execute(
            &format!(
                "UPDATE setting SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE key = ?1 AND deleted_at IS NULL"
            ),
            [key],
        )?,
    };
    Ok(())
}

fn paid_card(conn: &Connection, txn_id: &str) -> crate::Result<Option<String>> {
    let v: Option<String> = conn
        .prepare_cached("SELECT value FROM setting WHERE key = ?1 AND deleted_at IS NULL")?
        .query_row([paid_card_key(txn_id)], |r| r.get(0))
        .optional()?;
    Ok(v.and_then(|s| serde_json::from_str(&s).ok()))
}

/// A bill payment the user marked by hand gets its card side when the card is read: the one free
/// payment into the chosen card (or into any card) of the same amount, three days away at most.
fn join_card_sides(tx: &Transaction) -> R<usize> {
    let alone: Vec<(String, String)> = tx
        .prepare(
            "SELECT id, out_txn_id FROM transfer_link WHERE deleted_at IS NULL AND state = 'linked' \
             AND source = 'user' AND kind = 'card_bill' AND in_txn_id IS NULL ORDER BY id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut joined = 0;
    for (link, out) in alone {
        let card = paid_card(tx, &out).map_err(CmdError::from)?;
        if card.as_deref() == Some("") {
            continue; // the user paid a card that is not in the app
        }
        let fits: Vec<String> = tx
            .prepare_cached(
                "SELECT i.id FROM txn o JOIN txn i ON i.amount_minor = -o.amount_minor \
                 AND abs(julianday(i.booked_on) - julianday(o.booked_on)) <= 3 \
                 JOIN account a ON a.id = i.account_id AND a.kind = 'credit_card' AND a.deleted_at IS NULL \
                 WHERE o.id = ?1 AND o.amount_minor < 0 AND (?2 IS NULL OR a.id = ?2) \
                 AND i.deleted_at IS NULL AND i.merged_into IS NULL AND i.status IN ('settled', 'pending') \
                 AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE l.deleted_at IS NULL AND l.in_txn_id = i.id) \
                 AND NOT EXISTS (SELECT 1 FROM refund_link f WHERE f.deleted_at IS NULL AND f.state = 'linked' AND f.refund_txn_id = i.id) \
                 LIMIT 2",
            )?
            .query_map(params![out, card], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        if let [inn] = fits.as_slice() {
            tx.execute(
                &format!(
                    "UPDATE transfer_link SET in_txn_id = ?2, updated_at = {NOW_SQL} WHERE id = ?1"
                ),
                params![link, inn],
            )?;
            joined += 1;
        }
    }
    Ok(joined)
}

/// `transfer.link`: the user says these payments are a transfer.
pub fn link(tx: &Transaction, a: &Link) -> R<Value> {
    crate::lock::check(tx, &a.out_txn_id)?;
    if let Some(i) = &a.in_txn_id {
        crate::lock::check(tx, i)?;
    }
    let out = side(tx, &a.out_txn_id)?;
    let inn = a.in_txn_id.as_deref().map(|i| side(tx, i)).transpose()?;
    let fee = fee_for(a.kind, &out, inn.as_ref())?;
    let mut ids = vec![a.out_txn_id.as_str()];
    ids.extend(a.in_txn_id.as_deref());
    clear(tx, None, &ids)?;
    // A transfer is not a refund.
    for t in &ids {
        tx.execute(
            &format!(
                "UPDATE refund_link SET state = 'rejected', source = 'user', updated_at = {NOW_SQL} \
                 WHERE deleted_at IS NULL AND refund_txn_id = ?1 AND state IN ('linked', 'suggested')"
            ),
            [t],
        )?;
    }
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO transfer_link (id, out_txn_id, in_txn_id, kind, fee_minor, certainty, state, source, \
             created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 3, 'linked', 'user', {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, a.out_txn_id, a.in_txn_id, a.kind.as_str(), fee],
    )?;
    if a.kind == Kind::CardBill && a.in_txn_id.is_none() {
        if let Some(c) = a.card_id.as_ref().filter(|c| !c.is_empty()) {
            let card: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM account WHERE id = ?1 AND kind = 'credit_card' AND deleted_at IS NULL)",
                [c],
                |r| r.get(0),
            )?;
            if !card {
                return Err(rejected("that card no longer exists"));
            }
        }
        save_paid_card(tx, &a.out_txn_id, a.card_id.as_deref())?;
    }
    // The bill that this one does not pay, or pays now, changes what the other payments are.
    scan(tx)?;
    Ok(json!({ "id": id }))
}

fn live_link(tx: &Transaction, id: &str) -> R<(String, Option<String>, String)> {
    tx.query_row(
        "SELECT out_txn_id, in_txn_id, state FROM transfer_link WHERE id = ?1 AND deleted_at IS NULL",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()?
    .ok_or_else(|| rejected("that transfer no longer exists"))
}

fn set_state(tx: &Transaction, id: &str, state: &str) -> R<Value> {
    let (_, _, now) = live_link(tx, id)?;
    if now == state {
        return Ok(json!({ "id": id }));
    }
    tx.execute(
        &format!(
            "UPDATE transfer_link SET state = ?2, source = 'user', certainty = 3, updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        params![id, state],
    )?;
    Ok(json!({ "id": id }))
}

/// `transfer.confirm`: a suggestion is right.
pub fn confirm(tx: &Transaction, a: &LinkId) -> R<Value> {
    set_state(tx, &a.id, "linked")
}

/// `transfer.reject`: "not a transfer". The row stays, so it is not suggested again.
pub fn reject(tx: &Transaction, a: &LinkId) -> R<Value> {
    let v = set_state(tx, &a.id, "rejected")?;
    scan(tx)?; // the bill is open again for the real payment
    Ok(v)
}

/// `transfer.set_kind`: own transfer, with a fee, UPI Lite or card bill.
pub fn set_kind(tx: &Transaction, a: &SetKind) -> R<Value> {
    let (out_id, in_id, _) = live_link(tx, &a.id)?;
    let out = side(tx, &out_id)?;
    let inn = in_id.as_deref().map(|i| side(tx, i)).transpose()?;
    let fee = fee_for(a.kind, &out, inn.as_ref())?;
    tx.execute(
        &format!(
            "UPDATE transfer_link SET kind = ?2, fee_minor = ?3, state = 'linked', source = 'user', certainty = 3, \
             updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        params![a.id, a.kind.as_str(), fee],
    )?;
    Ok(json!({ "id": a.id }))
}

/// After `txn.categorise`: the user's category wins over a transfer. A
/// category that is not a transfer rejects the payment's link; a transfer
/// category confirms a suggestion. Same command, so one undo reverts both.
pub fn follow_category(tx: &Transaction, txn_id: &str, flow: Option<&str>) -> R<()> {
    let Some(flow) = flow else {
        return Ok(());
    };
    // The same for a refund: only a refund category keeps the refund link.
    if !matches!(flow, "refund" | "reimbursement") {
        tx.execute(
            &format!(
                "UPDATE refund_link SET state = 'rejected', source = 'user', updated_at = {NOW_SQL} \
                 WHERE deleted_at IS NULL AND refund_txn_id = ?1 AND state IN ('linked', 'suggested')"
            ),
            [txn_id],
        )?;
    }
    let (from, to) = if flow == "transfer" {
        ("suggested", "linked")
    } else {
        ("live", "rejected")
    };
    tx.execute(
        &format!(
            "UPDATE transfer_link SET state = ?3, source = 'user', certainty = 3, updated_at = {NOW_SQL} \
             WHERE deleted_at IS NULL AND (out_txn_id = ?1 OR in_txn_id = ?1) \
             AND (state = ?2 OR (?2 = 'live' AND state IN ('linked', 'suggested')))"
        ),
        params![txn_id, from, to],
    )?;
    Ok(())
}

// ------------------------------------------------------------------ views

/// A payment's transfer, as the lists and the payment sheet show it.
#[derive(Debug, Serialize, Clone)]
pub struct TransferView {
    pub id: String,
    pub kind: String,
    pub state: String,
    pub certainty: i64,
    pub fee_minor: Option<i64>,
    /// This payment is the money out.
    pub is_out: bool,
    pub other: Option<OtherSide>,
}

#[derive(Debug, Serialize, Clone)]
pub struct OtherSide {
    pub txn_id: String,
    pub account_id: String,
    pub booked_on: String,
    pub amount_minor: i64,
    pub text: String,
}

/// The live (not rejected) transfer of a payment, if any.
pub fn of_txn(conn: &Connection, txn_id: &str) -> crate::Result<Option<TransferView>> {
    type LinkRow = (
        String,
        String,
        String,
        i64,
        Option<i64>,
        String,
        Option<String>,
    );
    let row: Option<LinkRow> = conn
        .query_row(
            "SELECT id, kind, state, certainty, fee_minor, out_txn_id, in_txn_id FROM transfer_link \
             WHERE deleted_at IS NULL AND state <> 'rejected' AND (out_txn_id = ?1 OR in_txn_id = ?1)",
            [txn_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
        )
        .optional()?;
    let Some((id, kind, state, certainty, fee_minor, out_id, in_id)) = row else {
        return Ok(None);
    };
    let is_out = out_id == txn_id;
    let other_id = if is_out { in_id } else { Some(out_id) };
    let other = match other_id {
        Some(o) => conn
            .query_row(
                "SELECT id, account_id, booked_on, amount_minor, text FROM txn WHERE id = ?1",
                [&o],
                |r| {
                    Ok(OtherSide {
                        txn_id: r.get(0)?,
                        account_id: r.get(1)?,
                        booked_on: r.get(2)?,
                        amount_minor: r.get(3)?,
                        text: r.get(4)?,
                    })
                },
            )
            .optional()?,
        None => None,
    };
    Ok(Some(TransferView {
        id,
        kind,
        state,
        certainty,
        fee_minor,
        is_out,
        other,
    }))
}

/// How many suggestions wait for the user.
pub fn suggested_count(conn: &Connection) -> crate::Result<i64> {
    Ok(conn.query_row(
        "SELECT count(*) FROM transfer_link WHERE deleted_at IS NULL AND state = 'suggested'",
        [],
        |r| r.get(0),
    )?)
}
