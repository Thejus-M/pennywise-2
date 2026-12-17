//! Transfers between the user's own accounts, UPI Lite top-ups and card bill
//! payments (build step 5, `docs/FEATURES.md`). They are money that moves:
//! never income, never spending.
//!
//! [`scan`] runs the core detector over payments with no transfer decision:
//! a sure finding (3 dots) is linked at once, a weaker one is a suggestion
//! the user confirms or rejects. A rejected link stays, so the same pair is
//! never suggested again. Every change is a command: history and undo.
//! `derive.rs` reads linked rows and counts both sides as moved.

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::Date;
use pennywise_core::transfer::{self as core, Kind};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

/// How far back a scan looks, in days before the newest payment.
const SCAN_DAYS: i64 = 120;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub out_txn_id: String,
    #[serde(default)]
    pub in_txn_id: Option<String>,
    pub kind: Kind,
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
    /// Look at every payment, not only the last [`SCAN_DAYS`] days.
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
    let mut r = scan(tx, a.all.then_some("0001-01-01"))?;
    r["copies"] = json!(copies);
    Ok(r)
}

/// Also run after every import: find and record transfers. `from`: the oldest
/// day to look at, when it is before the last [`SCAN_DAYS`] days.
pub fn scan(tx: &Transaction, from: Option<&str>) -> R<Value> {
    let newest: Option<String> = tx.query_row(
        "SELECT max(booked_on) FROM txn WHERE deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let Some(since) = newest
        .as_deref()
        .and_then(Date::parse)
        .and_then(|d| d.add_days(-SCAN_DAYS))
    else {
        return Ok(json!({ "linked": 0, "suggested": 0 }));
    };
    let since = match from {
        Some(f) if f < since.to_string().as_str() => f.to_string(),
        _ => since.to_string(),
    };
    // Payments nobody decided about: no transfer row, and no category or flow
    // the user set (the user's word wins over a guess), unless that category is
    // itself a move between the user's accounts: then the other side is wanted.
    // A one-sided automatic link stays open: its other side can come later.
    let mut st = tx.prepare(
        "SELECT t.id, t.account_id, t.booked_on, t.amount_minor, t.text, a.last4, \
         lower(coalesce(a.institution, '') || ' ' || a.name), a.kind = 'credit_card', \
         coalesce((SELECT c.key FROM category c WHERE c.id = u.category_id), (SELECT l.kind FROM transfer_link l \
           WHERE l.deleted_at IS NULL AND l.state = 'linked' AND l.in_txn_id IS NULL AND l.out_txn_id = t.id)) FROM txn t \
         JOIN account a ON a.id = t.account_id \
         LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status IN ('settled', 'pending') \
         AND t.booked_on >= ?1 AND LOCKFREE \
         AND (u.category_id IS NULL OR u.category_id IN (SELECT c.id FROM category c \
              WHERE c.key IN ('transfer.own', 'transfer.card_bill'))) \
         AND (u.flow IS NULL OR u.flow = 'transfer') \
         AND NOT EXISTS (SELECT 1 FROM txn_alloc a WHERE a.txn_id = t.id AND a.deleted_at IS NULL) \
         AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE l.deleted_at IS NULL \
              AND NOT (l.source = 'auto' AND (l.state = 'suggested' \
                   OR (l.state = 'linked' AND l.in_txn_id IS NULL AND l.kind <> 'upi_lite'))) \
              AND (l.out_txn_id = t.id OR l.in_txn_id = t.id)) \
         AND NOT EXISTS (SELECT 1 FROM refund_link f WHERE f.deleted_at IS NULL AND f.state <> 'rejected' \
              AND (f.refund_txn_id = t.id OR (f.purchase_txn_id = t.id AND f.state = 'linked'))) \
         ORDER BY t.booked_on, t.id".replace("LOCKFREE", crate::lock::NOT_LOCKED).as_str(),
    )?;
    let txns: Vec<core::Tx> = st
        .query_map([since], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, bool>(7)?,
                r.get::<_, Option<String>>(8)?,
            ))
        })?
        .filter_map(|r| match r {
            Ok((id, account_id, day, amount_minor, text, last4, names, credit, category)) => {
                Date::parse(&day).map(|day| {
                    Ok(core::Tx {
                        id,
                        account_id,
                        last4,
                        day,
                        amount_minor,
                        text,
                        bank: bank_of(&names),
                        credit,
                        marked: match category.as_deref() {
                            Some("transfer.own" | "own") => Some(Kind::Own),
                            Some("transfer.card_bill" | "card_bill") => Some(Kind::CardBill),
                            _ => None,
                        },
                    })
                })
            }
            Err(e) => Some(Err(e)),
        })
        .collect::<Result<_, _>>()?;
    drop(st);
    // Payments that already carry an automatic suggestion (or a one-sided
    // link): a sure finding replaces it; a weaker one leaves it as it is.
    let pending: std::collections::HashMap<String, (String, String, Option<String>)> = {
        let mut st = tx.prepare(
            "SELECT id, out_txn_id, in_txn_id FROM transfer_link \
             WHERE deleted_at IS NULL AND source = 'auto' AND (state = 'suggested' \
                OR (state = 'linked' AND in_txn_id IS NULL AND kind <> 'upi_lite'))",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?;
        let mut m = std::collections::HashMap::new();
        for row in rows {
            let (id, o, i) = row?;
            for t in std::iter::once(o.clone()).chain(i.clone()) {
                m.insert(t, (id.clone(), o.clone(), i.clone()));
            }
        }
        m
    };
    let linked_ids: std::collections::HashSet<String> = tx
        .prepare("SELECT id FROM transfer_link WHERE deleted_at IS NULL AND state = 'linked'")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let (mut linked, mut suggested) = (0, 0);
    for f in core::detect(&txns) {
        let olds: Vec<&(String, String, Option<String>)> = std::iter::once(&f.out_id)
            .chain(f.in_id.as_ref())
            .filter_map(|t| pending.get(t))
            .collect();
        if !olds.is_empty() {
            // ... and one that finds no more than what is linked adds nothing.
            let known = f.in_id.is_none() && olds.iter().all(|(id, _, _)| linked_ids.contains(id));
            if f.certainty < 3 || known {
                continue;
            }
            for (id, _, _) in olds {
                tx.execute(
                    &format!("UPDATE transfer_link SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
                    [id],
                )?;
            }
        }
        let mut kind = f.kind;
        // Money into a credit card account is a card bill, whatever the text.
        if let Some(in_id) = &f.in_id
            && account_kind_of(tx, in_id)?.as_deref() == Some("credit_card")
        {
            kind = Kind::CardBill;
        }
        let state = if f.certainty >= 3 {
            "linked"
        } else {
            "suggested"
        };
        if state == "linked" {
            linked += 1;
        } else {
            suggested += 1;
        }
        tx.execute(
            &format!(
                "INSERT INTO transfer_link (id, out_txn_id, in_txn_id, kind, fee_minor, certainty, state, source, \
                 created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'auto', {NOW_SQL}, {NOW_SQL})"
            ),
            params![new_id(), f.out_id, f.in_id, kind.as_str(), f.fee_minor, f.certainty, state],
        )?;
    }
    Ok(json!({ "linked": linked, "suggested": suggested }))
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

fn account_kind_of(tx: &Transaction, txn_id: &str) -> R<Option<String>> {
    Ok(tx
        .query_row(
            "SELECT a.kind FROM txn t JOIN account a ON a.id = t.account_id WHERE t.id = ?1",
            [txn_id],
            |r| r.get(0),
        )
        .optional()?)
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
    set_state(tx, &a.id, "rejected")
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
