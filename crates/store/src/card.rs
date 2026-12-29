//! Credit card bills: the bill from the bank's page (or typed in), the payments
//! to the card found in the bank lines, and the state worked out from the
//! numbers (paid, part paid, not paid, overdue, in credit). The rules are in
//! `pennywise_core::card`.
//!
//! What the bank's card page said last is kept in the setting
//! `card.state.<account id>`. A user cannot write that key (`settings::set`
//! refuses the hyphens of an id); a fetch writes it inside `import.commit`, so
//! it has history and undo.

use crate::command::CmdError;
use crate::opening::Unsure;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::Date;
use pennywise_core::card::{self as rule, BankFigures, on_day};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

fn card(tx: &Connection, id: &str) -> R<()> {
    let kind: Option<String> = tx
        .query_row(
            "SELECT kind FROM account WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    match kind.as_deref() {
        Some("credit_card") => Ok(()),
        Some(_) => Err(rejected("this account is not a credit card")),
        None => Err(rejected("no such account")),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatementSet {
    pub account_id: String,
    pub closes_on: String,
    pub due_on: String,
    pub amount_minor: i64,
    #[serde(default)]
    pub min_due_minor: Option<i64>,
}

/// `card.statement_set`: the bill of one cycle (replaces the one for the same day).
pub fn statement_set(tx: &Transaction, a: &StatementSet) -> R<Value> {
    card(tx, &a.account_id)?;
    let c = Date::parse(&a.closes_on).ok_or_else(|| rejected("closes_on: use YYYY-MM-DD"))?;
    let d = Date::parse(&a.due_on).ok_or_else(|| rejected("due_on: use YYYY-MM-DD"))?;
    if d < c {
        return Err(rejected("the due day comes after the bill day"));
    }
    if a.min_due_minor
        .is_some_and(|m| m < 0 || m > a.amount_minor.max(0))
    {
        return Err(rejected("the minimum due is between ₹0 and the bill"));
    }
    tx.execute(
        &format!(
            "UPDATE card_statement SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
             WHERE account_id = ?1 AND closes_on = ?2 AND deleted_at IS NULL"
        ),
        params![a.account_id, c.to_string()],
    )?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO card_statement (id, account_id, closes_on, due_on, amount_minor, min_due_minor, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, a.account_id, c.to_string(), d.to_string(), a.amount_minor, a.min_due_minor],
    )?;
    Ok(json!({ "id": id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Id {
    pub id: String,
}

/// `card.statement_remove`.
pub fn statement_remove(tx: &Transaction, a: &Id) -> R<Value> {
    let n = tx.execute(
        &format!("UPDATE card_statement SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE id = ?1 AND deleted_at IS NULL"),
        [&a.id],
    )?;
    if n == 0 {
        return Err(rejected("no such bill"));
    }
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkPaid {
    pub id: String,
    pub paid: bool,
}

/// `card.mark_paid`: paid in a way Pennywise cannot see (or not, after all).
pub fn mark_paid(tx: &Transaction, a: &MarkPaid) -> R<Value> {
    let n = tx.execute(
        &format!(
            "UPDATE card_statement SET paid_marked_at = CASE WHEN ?2 THEN {NOW_SQL} END, updated_at = {NOW_SQL} \
             WHERE id = ?1 AND deleted_at IS NULL"
        ),
        params![a.id, a.paid],
    )?;
    if n == 0 {
        return Err(rejected("no such bill"));
    }
    Ok(json!({ "id": a.id }))
}

// ------------------------------------------------------------------ the bank's page

/// One card as a fetch read it (`card_state` and `card_cycle` in docs/PROTOCOL.md).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ReadCard {
    pub ext_ref: String,
    #[serde(flatten)]
    pub figures: BankFigures,
    /// The total is worked out, not printed by the bank: shown, never compared.
    pub estimated: bool,
    pub status: String,
    pub last_payment: Option<i64>,
    pub last_payment_on: Option<String>,
    /// The day of the month a bill closes.
    pub statement_day: Option<i64>,
    /// The last bill's own days and minimum.
    pub closes_on: Option<String>,
    pub due_on: Option<String>,
    pub min_due: Option<i64>,
}

/// What the bank said last about a card, and since when the payments differ.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct State {
    /// The day of the figures.
    pub as_of: String,
    /// When the fetch ran.
    pub fetched_at: String,
    #[serde(flatten)]
    pub read: ReadCard,
    /// The opening balance holds no unsettled spends (see `settle_opening`).
    pub opening_settled: bool,
    /// See `PageView::rest`.
    #[serde(default)]
    pub rest: Option<(i64, i64)>,
    /// The fetch that first showed the difference there is now.
    pub gap_since: Option<String>,
    /// A read once gave a total the bank printed, so the opening came from one.
    #[serde(default)]
    had_total: bool,
    /// The reading the opening was worked out from (day, when it was saved), when that is
    /// not the first one: the first total ICICI prints, or a figure the user accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) opened_by: Option<(String, String)>,
    /// The day that figure was read: SBI's own day is only the one of its newest row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opened_on: Option<String>,
    /// The day of the first fetch of this card: its total made the starting balance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_on: Option<String>,
    /// The page did not print the closing day of its bill.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    closes_unprinted: bool,
    /// That day came from the bill day alone, so a corrected bill day corrects it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    closes_worked_out: bool,
    /// Payments the opening may hold too; no figure told yet (`opening::hold`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unsure: Vec<Unsure>,
}

/// Days a payment waits for a figure that tells whether the opening holds it.
const WAIT_DAYS: i64 = 25;

/// An undo of a change to a card's state after a later fetch wrote it again: what the
/// bank said stays, and what is known about the opening goes back with the opening.
/// `after` is the state the undone command left: what is new since then came from a fetch and stays.
pub(crate) fn undo_state(now: &str, old: Option<&str>, after: Option<&str>) -> R<String> {
    let mut now: State = serde_json::from_str(now)?;
    let old: Option<State> = old.map(serde_json::from_str).transpose()?;
    let old = old.unwrap_or_default();
    let after: Option<State> = after.map(serde_json::from_str).transpose()?;
    let after = after.unwrap_or_default();
    let known = |u: &Unsure| {
        let mut all = old.unsure.iter().chain(&after.unsure);
        all.any(|o| o.txn_id == u.txn_id)
    };
    let has = |l: &[Unsure], u: &Unsure| l.iter().any(|o| o.txn_id == u.txn_id);
    // One that the command left and a later fetch cleared stays cleared.
    let mut unsure: Vec<Unsure> = old
        .unsure
        .iter()
        .filter(|u| has(&now.unsure, u) || !has(&after.unsure, u))
        .cloned()
        .collect();
    unsure.extend(now.unsure.iter().filter(|u| !known(u)).cloned());
    unsure.sort_by(|a, b| a.booked_on.cmp(&b.booked_on));
    now.unsure = unsure;
    // A figure taken after the command (`card.accept_bank`) keeps its place.
    if after.opened_by != old.opened_by {
        now.opened_by = old.opened_by;
        now.opened_on = old.opened_on;
    }
    // A difference that only a later fetch showed has the day of that fetch.
    now.gap_since = old.gap_since.or_else(|| {
        let since = now.gap_since.take().filter(|d| *d > old.as_of);
        (now.as_of > old.as_of).then(|| since.unwrap_or_else(|| now.as_of.clone()))
    });
    Ok(serde_json::to_string(&now)?)
}

fn local_day(conn: &Connection, at: &str) -> crate::Result<Option<String>> {
    Ok(conn.query_row("SELECT date(?1, 'localtime')", [at], |r| r.get(0))?)
}

/// The newest reading of a day, as `opened_by` keeps it.
fn reading_of(
    conn: &Connection,
    account_id: &str,
    as_of: &str,
) -> crate::Result<Option<(String, String)>> {
    let at: Option<String> = conn.query_row(
        "SELECT max(created_at) FROM balance_reading WHERE account_id = ?1 AND as_of = ?2 AND deleted_at IS NULL",
        params![account_id, as_of],
        |r| r.get(0),
    )?;
    Ok(at.map(|at| (as_of.to_string(), at)))
}

fn state_key(account_id: &str) -> String {
    format!("card.state.{account_id}")
}

pub fn state(conn: &Connection, account_id: &str) -> crate::Result<Option<State>> {
    let v: Option<String> = conn
        .prepare_cached("SELECT value FROM setting WHERE key = ?1 AND deleted_at IS NULL")?
        .query_row([state_key(account_id)], |r| r.get(0))
        .optional()?;
    Ok(v.and_then(|s| serde_json::from_str(&s).ok()))
}

fn save_state(tx: &Transaction, account_id: &str, s: &State) -> R<()> {
    tx.execute(
        &format!(
            "INSERT INTO setting (key, value, updated_at) VALUES (?1, ?2, {NOW_SQL}) \
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at, deleted_at = NULL"
        ),
        params![state_key(account_id), serde_json::to_string(s)?],
    )?;
    Ok(())
}

/// Is this an ICICI card? Its page prints no total, only the limit and what is
/// left of it.
fn prints_no_total(conn: &Connection, account_id: &str) -> crate::Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM connector_account WHERE account_id = ?1 AND deleted_at IS NULL \
         AND ext_ref LIKE 'icici:card:%')",
        [account_id],
        |r| r.get(0),
    )?)
}

/// The balance to show for a card (`rule::shown_balance`). `ledger` and `gap`
/// come from `d_balance`. Every screen and total uses this, so a card has one
/// figure everywhere.
pub fn balance(
    conn: &Connection,
    account_id: &str,
    ledger: i64,
    gap: Option<i64>,
) -> crate::Result<i64> {
    let st = state(conn, account_id)?;
    // A total that is worked out is no figure of the bank: the payments know
    // better. Older versions saved ICICI's that way and kept no page.
    let worked_out = match &st {
        Some(s) => s.read.estimated,
        None => prints_no_total(conn, account_id)?,
    };
    if worked_out {
        return Ok(ledger);
    }
    Ok(rule::shown_balance(
        ledger,
        gap,
        st.as_ref().map(|s| &s.read.figures),
    ))
}

/// SBI shows a card's payments some days after its total has them.
fn lists_late(conn: &Connection, account_id: &str) -> crate::Result<bool> {
    Ok(conn
        .prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM connector_account WHERE account_id = ?1 AND deleted_at IS NULL \
             AND ext_ref LIKE 'sbi:card:%')",
        )?
        .query_row([account_id], |r| r.get(0))?)
}

/// The payments of this card's bills from other accounts (id, day, amount) that have no line on the
/// card. The card can show one with no link to it: one such line stands for one payment. `held`: the
/// day of the figure behind the starting balance. A payment up to then goes with a line up to then
/// first, so a later payment keeps its own line.
fn unlisted(
    conn: &Connection,
    account_id: &str,
    went: &std::collections::HashMap<String, crate::transfer::Went>,
    held: Option<&str>,
) -> crate::Result<Vec<(String, String, i64)>> {
    let ids: Vec<&String> = went
        .iter()
        .filter(|(_, w)| w.account_id.as_deref() == Some(account_id))
        .map(|(id, _)| id)
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut out: Vec<(String, String, i64)> = conn
        .prepare_cached(
            "SELECT t.id, t.booked_on, -t.amount_minor FROM txn t \
             JOIN transfer_link l ON l.out_txn_id = t.id AND l.deleted_at IS NULL AND l.state = 'linked' \
             WHERE t.id IN (SELECT value FROM json_each(?1)) AND t.status <> 'void' ORDER BY t.booked_on, t.id",
        )?
        .query_map([serde_json::to_string(&ids)?], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut lines: Vec<(String, i64)> = conn
        .prepare_cached(
            "SELECT c.booked_on, c.amount_minor FROM txn c WHERE c.account_id = ?1 AND c.amount_minor > 0 \
             AND c.deleted_at IS NULL AND c.merged_into IS NULL AND c.status <> 'void' \
             AND NOT EXISTS (SELECT 1 FROM transfer_link m JOIN txn o ON o.id = m.out_txn_id WHERE m.in_txn_id = c.id \
               AND m.deleted_at IS NULL AND m.state = 'linked' AND o.status <> 'void') ORDER BY c.booked_on, c.id",
        )?
        .query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let near = |a: &str, b: &str| {
        Date::parse(a)
            .zip(Date::parse(b))
            .is_some_and(|(a, b)| a.days_until(b).abs() <= 3)
    };
    // Both in the order of their days, and each payment takes the first line it fits: no other
    // way gives more pairs.
    let mut pair = |of: &dyn Fn(&str) -> bool, line: &dyn Fn(&str) -> bool| {
        out.retain(|(_, day, amount)| {
            let fit = |(on, m): &(String, i64)| m == amount && near(day, on) && line(on);
            let at = of(day).then(|| lines.iter().position(fit)).flatten();
            at.map(|i| lines.remove(i)).is_none()
        });
    };
    if let Some(h) = held {
        pair(&|day| day <= h, &|on| on <= h);
        pair(&|day| day > h, &|_| true);
    }
    pair(&|_| true, &|_| true);
    Ok(out)
}

/// What other accounts paid to this card and the card's own list does not show: the list still
/// counts those purchases as owed. What the starting balance holds already is not in it.
fn paid_elsewhere(
    conn: &Connection,
    account_id: &str,
    state: Option<&State>,
) -> crate::Result<i64> {
    // The first total made the starting balance (or the one the user took later): it had every
    // payment up to then.
    let anew = state.and_then(|s| s.opened_by.clone());
    let first: Option<(String, i64, String)> = conn
        .query_row(
            "SELECT date(created_at, 'localtime'), -amount_minor, created_at FROM balance_reading \
             WHERE account_id = ?1 AND deleted_at IS NULL AND (?2 IS NULL OR (as_of = ?2 AND created_at = ?3)) \
             ORDER BY created_at, as_of LIMIT 1",
            params![
                account_id,
                anew.as_ref().map(|a| &a.0),
                anew.as_ref().map(|a| &a.1)
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((read_on, total, at)) = first else {
        return Ok(0); // No figure of the bank yet: the starting balance holds nothing to compare.
    };
    let day = match &anew {
        Some((as_of, _)) => state
            .and_then(|s| s.opened_on.clone())
            .unwrap_or_else(|| as_of.clone().max(read_on)),
        None => state.and_then(|s| s.first_on.clone()).unwrap_or(read_on),
    };
    let left = unlisted(conn, account_id, &crate::transfer::went(conn)?, Some(&day))?;
    let sum = |l: &[(String, String, i64)]| l.iter().map(|(.., m)| m).sum::<i64>();
    let (early, late): (Vec<_>, Vec<_>) = left.into_iter().partition(|(_, on, _)| *on <= day);
    // The bank takes days to count a payment, so those of the last days can be in the figure or not.
    let from = Date::parse(&day)
        .and_then(|d| d.add_days(-crate::opening::UNSETTLED_DAYS))
        .map(|d| d.to_string())
        .unwrap_or_default();
    let mut open: Vec<_> = early.into_iter().filter(|(_, on, _)| *on >= from).collect();
    if open.is_empty() {
        return Ok(sum(&late));
    }
    open.drain(..open.len().saturating_sub(6)); // each doubles the ways to look at

    // A later total of the bank tells: it agrees to the rupee with some of them off, or with none.
    let later: Vec<(String, String, i64, String)> = conn
        .prepare_cached(
            "SELECT as_of, created_at, -amount_minor, date(created_at, 'localtime') FROM balance_reading \
             WHERE account_id = ?1 AND deleted_at IS NULL AND created_at > ?2 ORDER BY created_at DESC LIMIT 12",
        )?
        .query_map(params![account_id, at], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<std::result::Result<_, _>>()?;
    for (as_of, at, bank, on) in later {
        let list = -crate::opening::balance_when(conn, account_id, &as_of, &at)?;
        let known: i64 = late
            .iter()
            .filter(|(_, d, _)| *d <= on)
            .map(|(.., m)| m)
            .sum();
        let off = (0..1usize << open.len())
            .map(|pick| {
                let some = open.iter().enumerate().filter(|(i, _)| pick >> i & 1 == 1);
                some.map(|(_, (.., m))| m).sum::<i64>()
            })
            .find(|off| (list - known - off - bank).abs() < rule::GAP_FROM_MINOR);
        if let Some(off) = off {
            return Ok(sum(&late) + off);
        }
    }

    // No total tells yet. Before the day: the figure has it. On the day: it has it when it is below
    // the payment, or still so much below the list.
    let mut less: i64 = conn.query_row(
        "SELECT opening_minor FROM account WHERE id = ?1",
        [account_id],
        |r| r.get(0),
    )?;
    let mut off = 0;
    for (_, on, amount) in &open {
        if *on < day || less >= *amount {
            less -= amount;
        } else if amount - total < rule::GAP_FROM_MINOR {
            off += amount;
        }
    }
    Ok(sum(&late) + off)
}

/// `balance` for any account: another kind than a card keeps its ledger.
pub fn balance_of(
    conn: &Connection,
    account_id: &str,
    kind: &str,
    ledger: i64,
    gap: Option<i64>,
) -> crate::Result<i64> {
    if kind != "credit_card" {
        return Ok(ledger);
    }
    let shown = balance(conn, account_id, ledger, gap)?;
    // A bill paid from another account that the card does not show yet.
    let waits: bool = conn
        .prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM transfer_link WHERE deleted_at IS NULL AND state = 'linked' \
             AND kind = 'card_bill' AND in_txn_id IS NULL)",
        )?
        .query_row([], |r| r.get(0))?;
    if !waits && !lists_late(conn, account_id)? {
        return Ok(shown);
    }
    Ok(cards(conn, crate::delivery::today(conn)?)?
        .iter()
        .find(|c| c.account_id == account_id)
        .map_or(shown, |c| -c.parts.owed_minor))
}

/// How much more the bank says is owed than the payments up to its figure add
/// up to (`rule::compare`). `None` too when the bank printed no total.
fn difference(conn: &Connection, account_id: &str, s: &State) -> crate::Result<Option<i64>> {
    if s.read.estimated {
        return Ok(None);
    }
    Ok(rule::compare(
        balance_then(conn, account_id, &s.as_of, &s.read.figures)?,
        &s.read.figures,
    ))
}

/// The payments' balance when the bank gave its figure of this day.
pub(crate) fn balance_then(
    conn: &Connection,
    account_id: &str,
    as_of: &str,
    figures: &BankFigures,
) -> crate::Result<i64> {
    let at: Option<String> = conn.query_row(
        "SELECT max(created_at) FROM balance_reading WHERE account_id = ?1 AND as_of = ?2 AND deleted_at IS NULL",
        params![account_id, as_of],
        |r| r.get(0),
    )?;
    match at {
        Some(at) => crate::opening::balance_for(conn, account_id, as_of, &at, |b| {
            figures.outstanding.is_some() && rule::compare(b, figures).is_none()
        }),
        None => crate::lock::balance_at(conn, account_id, as_of),
    }
}

/// Payments came or went. The opening moved for the ones the first figure held for
/// sure; `back` undoes that. The `unsure` ones did not move it. The bank's own figure
/// knows better: when the other choice, and only that, makes the card agree to the
/// paisa, take it. What no figure tells yet waits for the next one.
pub(crate) fn explain(
    tx: &Transaction,
    account_id: &str,
    back: Option<i64>,
    unsure: Vec<Unsure>,
    added: bool,
) -> R<()> {
    let Some(mut s) = state(tx, account_id)? else {
        return Ok(());
    };
    let was = (s.gap_since.clone(), s.unsure.clone());
    let mut waiting = std::mem::take(&mut s.unsure);
    if added {
        waiting.extend(unsure.into_iter().map(|u| Unsure {
            since: s.as_of.clone(),
            ..u
        }));
        waiting.sort_by(|a, b| a.booked_on.cmp(&b.booked_on));
    } else if let Some(at) = waiting
        .iter()
        .position(|w| unsure.iter().any(|u| u.txn_id == w.txn_id))
    {
        waiting.remove(at); // it never was in the opening: nothing to move
    } else if let Some(more) = difference(tx, account_id, &s)?
        && !unsure.is_empty()
        && more == unsure.iter().map(|u| u.amount_minor).sum::<i64>()
    {
        move_opening(tx, account_id, -more)?;
    }
    if let Some(more) = difference(tx, account_id, &s)? {
        if back.is_some_and(|b| more == -b) {
            move_opening(tx, account_id, -more)?;
        } else {
            // A payment with a like one beside it can be a copy: a difference it
            // makes is real, and the user has to see it.
            let mut sure = Vec::new();
            let mut other_day = Vec::new();
            for u in &waiting {
                if !has_twin(tx, account_id, u, 3)? {
                    sure.push(u.clone());
                }
                if !has_twin(tx, account_id, u, 0)? {
                    other_day.push(u.clone());
                }
            }
            // But an opening that holds exactly this and nothing else says that it was
            // waiting for these payments, also with a like one on another day. The
            // same amount on the same day stays a question for the user.
            let opening: i64 = tx.query_row(
                "SELECT opening_minor FROM account WHERE id = ?1",
                [account_id],
                |r| r.get(0),
            )?;
            let held = held_ones(&sure, more).or_else(|| {
                (opening == more)
                    .then(|| held_ones(&other_day, more))
                    .flatten()
            });
            if let Some(held) = held {
                move_opening(tx, account_id, -more)?;
                waiting.retain(|w| !held.contains(&w.txn_id));
            }
        }
    }
    let now = difference(tx, account_id, &s)?;
    // The bank agrees, with a total of its own: nothing is unsure any more.
    if now.is_none() && !s.read.estimated && s.read.figures.outstanding.is_some() {
        waiting.clear();
    }
    s.gap_since = now.map(|_| s.gap_since.clone().unwrap_or_else(|| s.as_of.clone()));
    s.unsure = waiting;
    if (&s.gap_since, &s.unsure) != (&was.0, &was.1) {
        save_state(tx, account_id, &s)?;
    }
    Ok(())
}

/// The payments (in day order) that add up to `more`: one of them, or all up to a day.
fn held_ones(unsure: &[Unsure], more: i64) -> Option<Vec<String>> {
    if let Some(u) = unsure.iter().find(|u| u.amount_minor == more) {
        return Some(vec![u.txn_id.clone()]);
    }
    let mut sum = 0;
    for (i, u) in unsure.iter().enumerate() {
        sum += u.amount_minor;
        let day_ends = unsure.get(i + 1).is_none_or(|n| n.booked_on != u.booked_on);
        if day_ends && sum == more {
            return Some(unsure[..=i].iter().map(|u| u.txn_id.clone()).collect());
        }
    }
    None
}

/// Another live payment of the same amount within so many days.
fn has_twin(tx: &Transaction, account_id: &str, u: &Unsure, days: i64) -> R<bool> {
    Ok(tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM txn WHERE account_id = ?1 AND id <> ?2 AND amount_minor = ?3 \
         AND deleted_at IS NULL AND merged_into IS NULL AND status IN ('settled', 'pending') \
         AND abs(julianday(booked_on) - julianday(?4)) <= ?5)",
        params![account_id, u.txn_id, u.amount_minor, u.booked_on, days],
        |r| r.get(0),
    )?)
}

fn move_opening(tx: &Transaction, account_id: &str, by: i64) -> R<()> {
    let opening: i64 = tx.query_row(
        "SELECT opening_minor FROM account WHERE id = ?1",
        [account_id],
        |r| r.get(0),
    )?;
    shift_opening(tx, account_id, opening + by)
}

pub(crate) fn shift_opening(tx: &Transaction, account_id: &str, opening: i64) -> R<()> {
    tx.execute(
        &format!("UPDATE account SET opening_minor = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![account_id, opening],
    )?;
    Ok(())
}

/// Once per card: take the unsettled spends out of an opening balance that an
/// older version worked out from the card's whole total (`rule::repair_opening`).
fn settle_opening(tx: &Transaction, account_id: &str, s: &State) -> R<bool> {
    let first: Option<(i64, String)> = tx
        .query_row(
            "SELECT amount_minor, as_of FROM balance_reading WHERE account_id = ?1 AND deleted_at IS NULL \
             AND source = 'import' ORDER BY as_of, created_at LIMIT 1",
            [account_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((bank, day)) = first else {
        return Ok(false);
    };
    let opening: Option<i64> = tx
        .query_row(
            "SELECT opening_minor FROM account WHERE id = ?1 AND opening_date <= ?2",
            params![account_id, day],
            |r| r.get(0),
        )
        .optional()?;
    let Some(opening) = opening else {
        return Ok(false); // the opening is newer than that figure
    };
    let gap_then = crate::lock::balance_at(tx, account_id, &day)? - bank;
    if gap_then == 0 {
        return Ok(true);
    }
    // Payments dated on that very day that only a later fetch brought.
    let new_that_day: i64 = tx.query_row(
        "SELECT coalesce(sum(t.amount_minor), 0) FROM txn t WHERE t.account_id = ?1 AND t.booked_on = ?2 \
         AND t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' \
         AND (SELECT min(r.started_at) FROM observation o JOIN import_run r ON r.id = o.run_id WHERE o.txn_id = t.id) \
           > (SELECT min(r.started_at) FROM observation o JOIN import_run r ON r.id = o.run_id WHERE o.account_id = ?1)",
        params![account_id, day],
        |r| r.get(0),
    )?;
    let more_now = difference(tx, account_id, s)?.unwrap_or(0);
    let fixed = rule::repair_opening(opening, gap_then, new_that_day, more_now);
    shift_opening(tx, account_id, fixed)?;
    Ok(true)
}

/// Keep what this read says about a card: its terms, its last bill and its
/// figures. Runs after the read's payments and its balance are in the ledger.
/// An older read never replaces a newer one. True: this read set the opening, from
/// every payment there is.
pub(crate) fn keep_read(
    tx: &Transaction,
    account_id: &str,
    is_new: bool,
    fetched_at: &str,
    as_of: &str,
    r: &ReadCard,
) -> R<bool> {
    let before = state(tx, account_id)?;
    if before
        .as_ref()
        .is_some_and(|b| (b.as_of.as_str(), b.fetched_at.as_str()) > (as_of, fetched_at))
    {
        return Ok(false);
    }
    let day = |s: &Option<String>| s.as_deref().and_then(Date::parse);
    let (closes, due) = (day(&r.closes_on), day(&r.due_on));
    let (known, known_due): (Option<i64>, Option<i64>) = tx
        .query_row(
            "SELECT statement_day, due_day FROM card_terms WHERE account_id = ?1 AND deleted_at IS NULL",
            [account_id],
            |x| Ok((x.get(0)?, x.get(1)?)),
        )
        .optional()?
        .unwrap_or_default();
    // On the last day of a month a later day that is known stays: a short month ends early.
    let of_month = |d: Date, known: Option<i64>| {
        let day = d.day() as i64;
        let last = d.add_days(1).is_some_and(|n| n.day() == 1);
        known.filter(|_| last).unwrap_or(day).max(day)
    };
    // A page that prints only the date of its last bill tells the day too.
    let statement_day = r
        .statement_day
        .filter(|d| (1..=31).contains(d))
        .or(closes.map(|d| of_month(d, known)));
    let printed = closes;
    let was_worked_out = before
        .as_ref()
        .filter(|b| b.closes_worked_out)
        .and_then(|b| day(&b.read.closes_on));
    // Some banks (SBI) date the figure by its last line: the fetch itself can be later.
    let read_on: String = tx.query_row(
        "SELECT max(?1, coalesce(date(?2, 'localtime'), ?1))",
        [as_of, fetched_at],
        |x| x.get(0),
    )?;
    let (closes, worked_out) = bill_closes(
        tx,
        account_id,
        printed,
        due,
        statement_day.or(known),
        &read_on,
        was_worked_out,
    )?;
    let unprinted = closes.is_some() && closes != printed;
    let limit = r.figures.limit.filter(|l| *l > 0);
    if statement_day.is_some() || limit.is_some() || due.is_some() {
        tx.execute(
            &format!(
                "INSERT INTO card_terms (account_id, limit_minor, statement_day, due_day, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, {NOW_SQL}, {NOW_SQL}) \
                 ON CONFLICT (account_id) DO UPDATE SET \
                 limit_minor = coalesce(excluded.limit_minor, iif(deleted_at IS NULL, limit_minor, NULL)), \
                 statement_day = coalesce(excluded.statement_day, iif(deleted_at IS NULL, statement_day, NULL)), \
                 due_day = coalesce(excluded.due_day, iif(deleted_at IS NULL, due_day, NULL)), \
                 updated_at = excluded.updated_at, deleted_at = NULL \
                 WHERE deleted_at IS NOT NULL \
                 OR coalesce(excluded.limit_minor, limit_minor) IS NOT limit_minor \
                 OR coalesce(excluded.statement_day, statement_day) IS NOT statement_day \
                 OR coalesce(excluded.due_day, due_day) IS NOT due_day"
            ),
            params![account_id, limit, statement_day, due.map(|d| of_month(d, known_due))],
        )?;
    }
    if let (Some(c), Some(d), Some(amount)) = (closes, due, r.figures.statement)
        && d >= c
        && amount > 0
    {
        keep_statement(tx, account_id, (c, d), amount, r.min_due, unprinted)?;
    }
    let mut s = State {
        as_of: as_of.into(),
        fetched_at: fetched_at.into(),
        read: ReadCard {
            closes_on: closes.map(|d| d.to_string()),
            ..r.clone()
        },
        opening_settled: before.as_ref().is_some_and(|b| b.opening_settled),
        rest: r
            .figures
            .available
            .zip(r.figures.outstanding)
            .or(before.as_ref().and_then(|b| b.rest)),
        gap_since: None,
        had_total: false,
        unsure: before
            .as_ref()
            .map(|b| b.unsure.clone())
            .unwrap_or_default(),
        first_on: match &before {
            Some(b) => b.first_on.clone(),
            None if is_new => local_day(tx, fetched_at)?,
            None => None,
        },
        opened_by: before.as_ref().and_then(|b| b.opened_by.clone()),
        opened_on: before.as_ref().and_then(|b| b.opened_on.clone()),
        closes_unprinted: unprinted,
        closes_worked_out: worked_out,
    };
    // An unsettled spend gets its line within days. One that still waits after that must
    // not take the blame for a new difference.
    if let Some(d) = Date::parse(as_of) {
        s.unsure.retain(|u| {
            // Kept before `since` was: its own day tells.
            let from = Date::parse(&u.since).or_else(|| Date::parse(&u.booked_on));
            from.is_some_and(|b| b.days_until(d) <= WAIT_DAYS)
        });
    }
    let mut opening_set = false;
    if !s.opening_settled && r.figures.unsettled.is_some() && r.figures.outstanding.is_some() {
        // A card first read now got a settled opening (`bank::account_for`).
        if !is_new {
            opening_set = settle_opening(tx, account_id, &s)?;
        }
        s.opening_settled = true;
    }
    // The first total ICICI's page gives (limit less what is left of it) sets
    // the opening: until then it came from a figure that was worked out.
    let had_total = before
        .as_ref()
        .is_some_and(|b| b.had_total || !b.read.estimated);
    s.had_total = had_total || !r.estimated;
    if !r.estimated
        && !had_total
        && prints_no_total(tx, account_id)?
        && let Some(owed) = r.figures.outstanding
    {
        let more = owed + balance_then(tx, account_id, as_of, &r.figures)?;
        let opening: i64 = tx.query_row(
            "SELECT opening_minor FROM account WHERE id = ?1",
            [account_id],
            |x| x.get(0),
        )?;
        shift_opening(tx, account_id, opening - more)?;
        s.opened_by = reading_of(tx, account_id, as_of)?;
        s.opened_on = local_day(tx, fetched_at)?;
        opening_set = true;
    }
    if opening_set {
        s.unsure.clear(); // worked out from all the payments there are now
    }
    if difference(tx, account_id, &s)?.is_some() {
        s.gap_since = before
            .and_then(|b| b.gap_since)
            .or_else(|| Some(as_of.into()));
    }
    save_state(tx, account_id, &s)?;
    Ok(opening_set)
}

/// The most days a bank gives between the day a bill closes and the day it is due.
const MAX_CREDIT_DAYS: i64 = 31;

/// The day the bill on the page closed. A page may print only when it is due (ICICI), or a
/// closing day from a list that is still one bill behind: then the known bill day tells.
/// True: the day is worked out from the bill day alone. `was_worked_out`: such a day of the read before.
fn bill_closes(
    tx: &Transaction,
    account_id: &str,
    closes: Option<Date>,
    due: Option<Date>,
    statement_day: Option<i64>,
    read_on: &str,
    was_worked_out: Option<Date>,
) -> R<(Option<Date>, bool)> {
    let Some(due) = due else {
        return Ok((closes, false));
    };
    let fits = |c: &Date| (0..=MAX_CREDIT_DAYS).contains(&c.days_until(due));
    if closes.as_ref().is_some_and(fits) {
        return Ok((closes, false));
    }
    let day_before = due.add_days(-1);
    let worked_out = statement_day
        .and_then(|d| rule::last_close(day_before?, d))
        .filter(|c| fits(c) && c.to_string().as_str() <= read_on);
    let saved: Option<String> = tx
        .query_row(
            "SELECT closes_on FROM card_statement WHERE account_id = ?1 AND due_on = ?2 AND deleted_at IS NULL \
             ORDER BY closes_on DESC LIMIT 1",
            params![account_id, due.to_string()],
            |x| x.get(0),
        )
        .optional()?;
    if let Some(c) = saved.as_deref().and_then(Date::parse) {
        let again = was_worked_out == Some(c);
        return Ok((worked_out.filter(|_| again).or(Some(c)), again));
    }
    Ok((worked_out, worked_out.is_some()))
}

/// The bank's own bill, kept in the list of bills. A bill already there for
/// the same day keeps the user's mark and a minimum the page does not show. Two bills of
/// a card are never due on one day: another closing day for the same due day is the same bill.
/// `asks_rest`: the page shows what it asks for now, which gets smaller with a part payment.
fn keep_statement(
    tx: &Transaction,
    account_id: &str,
    (closes, due): (Date, Date),
    amount: i64,
    min_due: Option<i64>,
    asks_rest: bool,
) -> R<()> {
    let days = params![account_id, closes.to_string(), due.to_string()];
    let live = "account_id = ?1 AND deleted_at IS NULL";
    let twins = format!("{live} AND closes_on <> ?2 AND due_on = ?3");
    let (saved, saved_min): (Option<i64>, Option<i64>) = tx.query_row(
        &format!("SELECT max(amount_minor), max(min_due_minor) FROM card_statement WHERE {live} AND (closes_on = ?2 OR due_on = ?3)"),
        days,
        |x| Ok((x.get(0)?, x.get(1)?)),
    )?;
    let there: bool = tx.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM card_statement WHERE {live} AND closes_on = ?2 AND ?3 = ?3)"),
        days,
        |x| x.get(0),
    )?;
    if there {
        tx.execute(
            &format!(
                "UPDATE card_statement SET paid_marked_at = (SELECT max(paid_marked_at) FROM card_statement WHERE {twins}), \
                 updated_at = {NOW_SQL} WHERE {live} AND closes_on = ?2 AND paid_marked_at IS NULL \
                 AND EXISTS (SELECT 1 FROM card_statement WHERE {twins} AND paid_marked_at IS NOT NULL)"
            ),
            days,
        )?;
    } else {
        tx.execute(
            &format!(
                "UPDATE card_statement SET closes_on = ?2, updated_at = {NOW_SQL} WHERE id = \
                 (SELECT id FROM card_statement WHERE {twins} ORDER BY paid_marked_at IS NULL, closes_on DESC LIMIT 1)"
            ),
            days,
        )?;
    }
    tx.execute(
        &format!(
            "UPDATE card_statement SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} WHERE {twins}"
        ),
        days,
    )?;
    let amount = match saved {
        _ if !asks_rest => amount,
        Some(s) => s.max(amount),
        // First read after a part payment: what is paid already belongs to the bill.
        None => {
            amount
                + tx.query_row(
                    "SELECT coalesce(sum(amount_minor), 0) FROM txn WHERE account_id = ?1 AND booked_on > ?2 AND amount_minor > 0 \
                     AND deleted_at IS NULL AND merged_into IS NULL AND status <> 'void'",
                    params![account_id, closes.to_string()],
                    |x| x.get::<_, i64>(0),
                )?
        }
    };
    let min_due = min_due.or(saved_min);
    let min_due = min_due.filter(|m| (0..=amount).contains(m));
    let n = tx.execute(
        &format!(
            "UPDATE card_statement SET due_on = ?3, amount_minor = ?4, min_due_minor = coalesce(?5, min_due_minor), \
             updated_at = {NOW_SQL} WHERE account_id = ?1 AND closes_on = ?2 AND deleted_at IS NULL"
        ),
        params![account_id, closes.to_string(), due.to_string(), amount, min_due],
    )?;
    if n == 0 {
        statement_set(
            tx,
            &StatementSet {
                account_id: account_id.into(),
                closes_on: closes.to_string(),
                due_on: due.to_string(),
                amount_minor: amount,
                min_due_minor: min_due,
            },
        )?;
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountId {
    pub account_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetDays {
    pub account_id: String,
    pub statement_day: Option<i64>,
    pub due_day: Option<i64>,
}

/// `card.set_days`: the day of the month a bill closes and the day it is due, for a bank
/// whose page does not say them. A fetch that reads them later wins. The limit stays.
pub fn set_days(tx: &Transaction, a: &SetDays) -> R<Value> {
    card(tx, &a.account_id)?;
    if [a.statement_day, a.due_day]
        .iter()
        .flatten()
        .any(|d| !(1..=31).contains(d))
    {
        return Err(rejected("a day of the month is from 1 to 31"));
    }
    if a.due_day.is_some() && a.statement_day.is_none() {
        return Err(rejected("the due day needs the bill day"));
    }
    tx.execute(
        &format!(
            "INSERT INTO card_terms (account_id, statement_day, due_day, created_at, updated_at) \
             VALUES (?1, ?2, ?3, {NOW_SQL}, {NOW_SQL}) \
             ON CONFLICT (account_id) DO UPDATE SET statement_day = excluded.statement_day, \
             due_day = excluded.due_day, updated_at = excluded.updated_at, deleted_at = NULL"
        ),
        params![a.account_id, a.statement_day, a.due_day],
    )?;
    Ok(json!({ "account_id": a.account_id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetLimit {
    pub account_id: String,
    pub limit_minor: Option<i64>,
}

/// `card.set_limit`: the credit limit, for a bank whose page does not print it (SBI). A fetch that
/// reads one later wins. The days stay.
pub fn set_limit(tx: &Transaction, a: &SetLimit) -> R<Value> {
    card(tx, &a.account_id)?;
    if a.limit_minor
        .is_some_and(|l| !(10_000..=10_000_000_000).contains(&l))
    {
        return Err(rejected("a limit is from ₹100 to ₹10,00,00,000"));
    }
    tx.execute(
        &format!(
            "INSERT INTO card_terms (account_id, limit_minor, created_at, updated_at) \
             VALUES (?1, ?2, {NOW_SQL}, {NOW_SQL}) \
             ON CONFLICT (account_id) DO UPDATE SET limit_minor = excluded.limit_minor, \
             statement_day = iif(deleted_at IS NULL, statement_day, NULL), \
             due_day = iif(deleted_at IS NULL, due_day, NULL), \
             updated_at = excluded.updated_at, deleted_at = NULL"
        ),
        params![a.account_id, a.limit_minor],
    )?;
    Ok(json!({ "account_id": a.account_id }))
}

/// `card.accept_bank`: the user looked at the difference and takes the bank's
/// figure. The opening balance moves by it; no payment changes.
pub fn accept_bank(tx: &Transaction, a: &AccountId) -> R<Value> {
    card(tx, &a.account_id)?;
    let page = state(tx, &a.account_id)?;
    let more = match &page {
        Some(s) => difference(tx, &a.account_id, s)?,
        None => None,
    };
    let (Some(mut page), Some(more)) = (page, more) else {
        return Err(rejected("the payments already agree with the bank"));
    };
    let opening: i64 = tx.query_row(
        "SELECT opening_minor FROM account WHERE id = ?1",
        [&a.account_id],
        |r| r.get(0),
    )?;
    shift_opening(tx, &a.account_id, opening - more)?;
    // The user decided. From now on the opening holds what this figure held.
    page.unsure.clear();
    page.gap_since = None;
    page.opened_by = reading_of(tx, &a.account_id, &page.as_of)?;
    page.opened_on = local_day(tx, &page.fetched_at)?;
    save_state(tx, &a.account_id, &page)?;
    Ok(json!({ "account_id": a.account_id }))
}

#[derive(Debug, Serialize)]
pub struct Payment {
    pub txn_id: String,
    pub booked_on: String,
    pub amount_minor: i64,
}

#[derive(Debug, Serialize)]
pub struct StatementView {
    pub id: String,
    pub closes_on: String,
    pub due_on: String,
    pub amount_minor: i64,
    pub min_due_minor: Option<i64>,
    pub paid_marked: bool,
    pub paid_minor: i64,
    pub left_minor: i64,
    /// paid | part_paid | not_paid | overdue | in_credit
    pub state: String,
    /// Days from today to the due day (negative: late).
    pub days_left: i64,
    pub payments: Vec<Payment>,
}

#[derive(Debug, Default, Serialize)]
pub struct CardView {
    pub account_id: String,
    pub name: String,
    pub last4: Option<String>,
    pub limit_minor: Option<i64>,
    pub statement_day: Option<i64>,
    pub due_day: Option<i64>,
    /// The bill to enter next: its bill day and due day from the card terms.
    pub next_closes_on: Option<String>,
    pub next_due_on: Option<String>,
    /// The newest bill first.
    pub statements: Vec<StatementView>,
    /// What the card owes now (negative: it holds money), the last bill's rest
    /// and this cycle so far. One rule: `pennywise_core::card::parts`.
    #[serde(flatten)]
    pub parts: rule::Parts,
    /// Bills paid from another account that no line or figure of the card shows yet: `parts`
    /// has them off already.
    #[serde(skip)]
    pub(crate) not_on_card: i64,
    /// The bill was paid twice, and the bank's page does not show the second payment.
    pub credit_in_doubt: bool,
    /// The day of a payment that the bank's total has or has not: nothing tells. The total is
    /// shown as the bank gave it.
    pub payment_in_doubt: Option<String>,
    /// The last bill as far as it is known.
    pub bill: Option<BillView>,
    /// The cycle that runs now, first and last day.
    pub cycle_from: Option<String>,
    pub cycle_to: Option<String>,
    /// The day the bill of this cycle will be due; only with a known due day.
    pub cycle_due_on: Option<String>,
    /// A bill closed on this day and no fetch has read it yet.
    pub unread_bill_on: Option<String>,
    /// What the bank's page said last (`None` until a fetch reads it).
    pub bank: Option<PageView>,
    /// The bank's figure against the payments, when they differ.
    pub difference: Option<DifferenceView>,
}

#[derive(Debug, Serialize)]
pub struct BillView {
    /// The bill in `statements`, when it is there.
    pub statement_id: Option<String>,
    /// The days it covers.
    pub from: Option<String>,
    pub closes_on: Option<String>,
    pub due_on: Option<String>,
    pub days_left: Option<i64>,
    pub amount_minor: Option<i64>,
    pub min_due_minor: Option<i64>,
    /// Paid (or refunded) into the card since the bill.
    pub paid_minor: i64,
    pub paid_marked: bool,
}

#[derive(Debug, Serialize)]
pub struct PageView {
    pub as_of: String,
    pub fetched_at: String,
    pub unsettled_minor: Option<i64>,
    pub available_minor: Option<i64>,
    /// What the page itself says is owed, of the same moment as `available_minor`.
    pub outstanding_minor: Option<i64>,
    /// The bank's page prints the limit itself.
    pub prints_limit: bool,
    /// What was left of the limit and what was owed, from the last page that said both.
    pub rest: Option<(i64, i64)>,
    pub status: String,
    pub last_payment_minor: Option<i64>,
    pub last_payment_on: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DifferenceView {
    /// How much more the bank says is owed (negative: less).
    pub more_minor: i64,
    /// The fetch that showed it first.
    pub since: String,
    /// The page does not say what is unsettled, so that can be the reason.
    pub can_be_unsettled: bool,
}

/// The last bill day on or before today, and its due day.
fn cycle(today: Date, statement_day: i64, due_day: Option<i64>) -> Option<(Date, Date)> {
    let c = rule::last_close(today, statement_day)?;
    let due = match due_day {
        Some(dd) => {
            let same = on_day(c, dd, 0)?;
            if same > c { same } else { on_day(c, dd, 1)? }
        }
        None => c.add_days(20)?,
    };
    Some((c, due))
}

pub fn cards(conn: &Connection, today: Date) -> crate::Result<Vec<CardView>> {
    let mut st = conn.prepare(
        "SELECT a.id, a.name, a.last4, t.limit_minor, t.statement_day, t.due_day FROM account a \
         LEFT JOIN card_terms t ON t.account_id = a.id AND t.deleted_at IS NULL \
         WHERE a.kind = 'credit_card' AND a.deleted_at IS NULL AND a.archived_at IS NULL ORDER BY a.name",
    )?;
    let mut out: Vec<CardView> = st
        .query_map([], |r| {
            Ok(CardView {
                account_id: r.get(0)?,
                name: r.get(1)?,
                last4: r.get(2)?,
                limit_minor: r.get(3)?,
                statement_day: r.get(4)?,
                due_day: r.get(5)?,
                ..Default::default()
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let went = crate::transfer::went(conn)?;
    for c in &mut out {
        // Bills paid to this card whose card side no fetch has read yet.
        let mine: Vec<String> = unlisted(conn, &c.account_id, &went, None)?
            .into_iter()
            .map(|(id, ..)| id)
            .collect();
        let mine = serde_json::json!(mine).to_string();
        if let Some(sd) = c.statement_day
            && let Some((cl, du)) = cycle(today, sd, c.due_day)
        {
            c.next_closes_on = Some(cl.to_string());
            c.next_due_on = Some(du.to_string());
        }
        let mut st = conn.prepare_cached(
            "SELECT id, closes_on, due_on, amount_minor, min_due_minor, paid_marked_at IS NOT NULL FROM card_statement \
             WHERE account_id = ?1 AND deleted_at IS NULL ORDER BY closes_on DESC LIMIT 12",
        )?;
        let rows: Vec<(String, String, String, i64, Option<i64>, bool)> = st
            .query_map([&c.account_id], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })?
            .collect::<std::result::Result<_, _>>()?;
        let mut later: Option<String> = None;
        for (id, closes, due, amount, min_due, marked) in rows {
            // Payments after the bill day, up to the next bill day (or 45 days).
            let until = later.clone().unwrap_or_else(|| {
                Date::parse(&closes)
                    .and_then(|d| d.add_days(45))
                    .map(|d| d.to_string())
                    .unwrap_or_default()
            });
            let mut ps = conn.prepare_cached(
                "SELECT t.id, t.booked_on, abs(t.amount_minor) FROM txn t \
                 WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' \
                 AND t.booked_on > ?2 AND t.booked_on <= ?3 AND ( \
                   (t.account_id = ?1 AND t.amount_minor > 0) \
                   OR t.id IN (SELECT value FROM json_each(?4))) \
                 ORDER BY t.booked_on",
            )?;
            let payments: Vec<Payment> = ps
                .query_map(params![c.account_id, closes, until, mine], |r| {
                    Ok(Payment {
                        txn_id: r.get(0)?,
                        booked_on: r.get(1)?,
                        amount_minor: r.get(2)?,
                    })
                })?
                .collect::<std::result::Result<_, _>>()?;
            let paid: i64 = payments.iter().map(|p| p.amount_minor).sum();
            let left = (amount - paid).max(0);
            let days_left = Date::parse(&due).map(|d| today.days_until(d)).unwrap_or(0);
            // What is left of a bill goes into the next one: that one is paid, so this one is too.
            let settled = marked
                || c.statements
                    .last()
                    .is_some_and(|n| n.state == "paid" || n.state == "in_credit");
            let state = state_of(amount, if settled { 0 } else { left }, paid, days_left);
            c.statements.push(StatementView {
                id,
                closes_on: closes.clone(),
                due_on: due,
                amount_minor: amount,
                min_due_minor: min_due,
                paid_marked: marked,
                paid_minor: paid,
                left_minor: if settled { 0 } else { left },
                state: state.into(),
                days_left,
                payments,
            });
            later = Some(closes);
        }
        now(conn, c, today)?;
    }
    Ok(out)
}

fn state_of(amount: i64, left: i64, paid: i64, days_left: i64) -> &'static str {
    if amount <= 0 {
        "in_credit"
    } else if left == 0 {
        "paid"
    } else if days_left < 0 {
        "overdue"
    } else if paid > 0 {
        "part_paid"
    } else {
        "not_paid"
    }
}

/// The demo's card page: figures that agree with the demo's own payments.
pub(crate) fn demo_page(
    conn: &Connection,
    account_id: &str,
    today: Date,
    closes: Date,
    due: Date,
) -> crate::Result<()> {
    let all = cards(conn, today)?;
    let Some(c) = all.iter().find(|c| c.account_id == account_id) else {
        return Ok(());
    };
    let Some(bill) = c.statements.first() else {
        return Ok(());
    };
    // The page has not seen a bill payment that only the other bank shows.
    let paid = bill.paid_minor - c.not_on_card;
    let (owed, limit) = (c.parts.owed_minor + c.not_on_card, c.limit_minor);
    let last = bill.payments.first();
    let s = State {
        as_of: today.to_string(),
        fetched_at: format!("{today}T03:30:00Z"),
        read: ReadCard {
            figures: BankFigures {
                outstanding: Some(owed),
                purchases: Some(owed - bill.amount_minor + paid),
                credits: Some(paid),
                statement: Some(bill.amount_minor),
                limit,
                available: limit.map(|l| l - owed.max(0)),
                ..Default::default()
            },
            last_payment: last.map(|p| p.amount_minor),
            last_payment_on: last.map(|p| p.booked_on.clone()),
            statement_day: c.statement_day,
            closes_on: Some(closes.to_string()),
            due_on: Some(due.to_string()),
            min_due: bill.min_due_minor,
            ..Default::default()
        },
        opening_settled: true,
        rest: None,
        gap_since: None,
        had_total: true,
        opened_by: None,
        opened_on: None,
        first_on: None,
        closes_unprinted: false,
        closes_worked_out: false,
        unsure: Vec::new(),
    };
    conn.execute(
        &format!("INSERT INTO setting (key, value, updated_at) VALUES (?1, ?2, {NOW_SQL})"),
        params![state_key(account_id), serde_json::to_string(&s)?],
    )?;
    Ok(())
}

/// The payer's bank can book a payment this many days after the card's total has it (a weekend
/// and a holiday). The days only tell which payments to look at: the figures decide.
const BOOKED_LATE_DAYS: i64 = 7;

/// The last bill, as far as `now` needs it.
struct Same {
    id: String,
    amount: i64,
    paid: i64,
}

/// What `on_total` has to go by.
struct Asked<'a> {
    /// The day the total was read, and the day the bank gives to it.
    on: &'a str,
    day: &'a str,
    figures: BankFigures,
    /// The last payment the page shows.
    last: Option<(i64, Option<Date>)>,
    says_paid: bool,
    /// All that came into the card since the last bill.
    paid: i64,
    /// The amount of that bill.
    bill: Option<i64>,
}

/// Payments from other accounts that the card's own list does not show, against the bank's total.
#[derive(Default)]
struct OnTotal {
    /// Made after it: they still come off.
    not_in: i64,
    /// Off it already: settled, and "not settled yet".
    settled: i64,
    in_process: i64,
    /// Nothing tells, so the total stands: how much that is about, and its newest day.
    doubt: i64,
    in_doubt: Option<String>,
}

/// Which payments from other accounts does the bank's total have? See `rule::taken`.
fn on_total(
    conn: &Connection,
    account_id: &str,
    state: Option<&State>,
    a: &Asked,
) -> crate::Result<OnTotal> {
    let mut out = OnTotal::default();
    let went = crate::transfer::went(conn)?;
    let all = unlisted(conn, account_id, &went, None)?;
    let (before, open): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, d, _)| d.as_str() < a.on);
    let Some(on) = Date::parse(a.on).filter(|_| !open.is_empty()) else {
        return Ok(out);
    };
    // The page names it: its last payment, or its sum of what was paid.
    let mut so_far = a.paid - open.iter().map(|(.., m)| m).sum::<i64>();
    let listed = so_far - before.iter().map(|(.., m)| m).sum::<i64>();
    let covered = so_far;
    let mut named = 0;
    let mut paid: Vec<(String, rule::Paid)> = Vec::new();
    for (_, day, amount) in open {
        so_far += amount;
        let Some(d) = Date::parse(&day) else { continue };
        let same_day = d == on;
        let is_last = a.last.is_some_and(|(l, l_on)| {
            // The same amount a month ago is another payment.
            (0..100).contains(&(amount - l)) && l_on.is_none_or(|l| l.days_until(d).abs() <= 4)
        });
        let counted = a.figures.credits.is_some_and(|k| k >= so_far - 99);
        if on.days_until(d) > BOOKED_LATE_DAYS {
            out.not_in += amount;
        } else if same_day && (is_last || counted) {
            named += amount;
        } else {
            paid.push((day, rule::Paid { amount, same_day }));
        }
    }
    out.settled = named;
    // Each payment doubles the ways to look at. The oldest are in the total before the others.
    for (_, p) in paid.drain(..paid.len().saturating_sub(rule::MOST_PAID)) {
        named += p.amount;
        out.settled += p.amount;
    }
    let Some(from) = paid.iter().filter_map(|(d, _)| Date::parse(d)).min() else {
        return Ok(out);
    };
    let payments: Vec<rule::Paid> = paid.iter().map(|(_, p)| *p).collect();
    let less = less_than_the_list(conn, account_id, state, a, from, named, &payments)?;
    // "PAID" is about these payments only when the others do not pay the bill, and these do.
    let all: i64 = payments.iter().map(|p| p.amount).sum();
    let says_paid = a.says_paid
        && a.bill.is_none_or(|b| {
            let rest = b - covered - named;
            rest >= rule::GAP_FROM_MINOR && all > rest - rule::GAP_FROM_MINOR
        });
    let t = rule::taken(&less, &a.figures, listed.max(0), says_paid, &payments);
    let has = t.sum(&payments);
    out.not_in += payments.iter().map(|p| p.amount).sum::<i64>() - has;
    out.settled += has - t.in_process;
    out.in_process = t.in_process;
    if !t.sure && has > 0 {
        out.doubt = has - t.in_process;
        let newest = paid.iter().zip(&t.has).filter(|(_, has)| **has);
        out.in_doubt = newest.map(|((d, _), _)| d.clone()).max();
    }
    Ok(out)
}

/// How much less the bank's settled figure is than the card's own list, by every way there is to
/// compare them; the surest first. Empty: they cannot be compared.
fn less_than_the_list(
    conn: &Connection,
    account_id: &str,
    state: Option<&State>,
    a: &Asked,
    from: Date,
    named: i64,
    payments: &[rule::Paid],
) -> crate::Result<Vec<i64>> {
    // (its day, when it was saved, what is owed, the day it was read), the newest first.
    let readings: Vec<(String, String, i64, String)> = conn
        .prepare_cached(
            "SELECT as_of, created_at, -amount_minor, date(created_at, 'localtime') FROM balance_reading \
             WHERE account_id = ?1 AND deleted_at IS NULL ORDER BY as_of DESC, created_at DESC",
        )?
        .query_map([account_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<std::result::Result<_, _>>()?;
    let Some((day, at, bank, _)) = readings.iter().find(|r| r.0 == a.day) else {
        return Ok(Vec::new());
    };
    let owed_then = |day: &str, at: &str| -> crate::Result<i64> {
        Ok(-crate::opening::balance_when(conn, account_id, day, at)?)
    };
    let settled = bank - a.figures.unsettled.unwrap_or(0);
    let list = owed_then(day, at)?;
    let whole = -crate::lock::balance_at(conn, account_id, day)?;
    // Older payments that the list never showed, unless the starting balance holds them.
    let mine: i64 = payments.iter().map(|p| p.amount).sum::<i64>() + named;
    let known = (paid_elsewhere(conn, account_id, state)? - mine).max(0);
    let mut less = Vec::new();
    for owed in [list, whole] {
        for off in [known + named, known, named, 0] {
            less.push(owed - settled - off);
        }
    }
    // The figure that made the starting balance agrees with the list by itself. A payment that it
    // had already is then in the starting balance.
    let anew = state.and_then(|s| s.opened_by.clone());
    let made_by = match &anew {
        Some(o) => readings.iter().find(|r| (&r.0, &r.1) == (&o.0, &o.1)),
        None => readings.iter().min_by(|x, y| x.1.cmp(&y.1)),
    };
    let near = made_by
        .and_then(|r| Date::parse(&r.3).max(Date::parse(&r.0)))
        .is_some_and(|d| d.days_until(from) <= BOOKED_LATE_DAYS);
    if near {
        let opening: i64 = conn.query_row(
            "SELECT opening_minor FROM account WHERE id = ?1",
            [account_id],
            |r| r.get(0),
        )?;
        if opening.abs() >= rule::GAP_FROM_MINOR {
            // Without it the list is all there is, for a card whose whole life is read.
            for l in &mut less {
                *l += opening;
            }
        }
        return Ok(less);
    }
    // A difference that was there before any of these payments is not about them.
    if a.figures.unsettled.is_none()
        && let Some((d, at, b, on)) = readings.iter().find(|r| {
            Date::parse(&r.3)
                .max(Date::parse(&r.0))
                .is_some_and(|d| d.days_until(from) > BOOKED_LATE_DAYS)
        })
    {
        let went = crate::transfer::went(conn)?;
        let between: i64 = unlisted(conn, account_id, &went, None)?
            .iter()
            .filter(|(_, x, _)| x > on.max(d) && x.as_str() < a.on)
            .map(|(.., m)| m)
            .sum();
        less.push(list - bank - (owed_then(d, at)? - b) - between - named);
    }
    Ok(less)
}

/// A payment that came a few days after a bill closed, and is what was left of the bill before,
/// is for that one. Not when the card's own list has it after that day too: the new bill was made
/// without it, so it holds what was left.
fn pay_the_one_before(conn: &Connection, c: &mut CardView) -> crate::Result<()> {
    let [new, old, ..] = c.statements.as_mut_slice() else {
        return Ok(());
    };
    let near = |a: i64, b: i64| (a - b).abs() < 2 * rule::GAP_FROM_MINOR;
    let open = old.amount_minor - old.paid_minor;
    if old.paid_marked || open < rule::GAP_FROM_MINOR {
        return Ok(());
    }
    let closed = Date::parse(&new.closes_on);
    let Some(i) = new.payments.iter().position(|p| {
        let days = closed
            .zip(Date::parse(&p.booked_on))
            .map(|(c, d)| c.days_until(d));
        near(p.amount_minor, open)
            && !near(p.amount_minor, new.amount_minor)
            && days.is_some_and(|d| d <= BOOKED_LATE_DAYS)
    }) else {
        return Ok(());
    };
    let p = &new.payments[i];
    let listed_after: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM d_txn WHERE account_id = ?1 AND booked_on > ?2 \
             AND abs(amount_minor - ?3) < 100 AND abs(julianday(booked_on) - julianday(?4)) <= ?5)",
        params![
            c.account_id,
            new.closes_on,
            p.amount_minor,
            p.booked_on,
            BOOKED_LATE_DAYS
        ],
        |r| r.get(0),
    )?;
    if listed_after {
        return Ok(());
    }
    let p = new.payments.remove(i);
    (new.paid_minor, old.paid_minor) = (
        new.paid_minor - p.amount_minor,
        old.paid_minor + p.amount_minor,
    );
    old.payments.push(p);
    for b in [new, old] {
        if !b.paid_marked {
            b.left_minor = (b.amount_minor - b.paid_minor).max(0);
            if b.left_minor < rule::GAP_FROM_MINOR && b.paid_minor > 0 {
                b.left_minor = 0;
            }
            b.state = state_of(b.amount_minor, b.left_minor, b.paid_minor, b.days_left).into();
        }
    }
    Ok(())
}

/// What the card owes now, split into the last bill and this cycle, with the
/// days and the bank's page behind it.
fn now(conn: &Connection, c: &mut CardView, today: Date) -> crate::Result<()> {
    let (ledger, gap, reading_on): (i64, Option<i64>, Option<String>) = conn.query_row(
        "SELECT coalesce(b.ledger_minor, a.opening_minor), b.gap_minor, b.reading_on \
             FROM account a LEFT JOIN d_balance b ON b.account_id = a.id WHERE a.id = ?1",
        [&c.account_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let owed = -balance(conn, &c.account_id, ledger, gap)?;
    let state = state(conn, &c.account_id)?;
    let page = state.as_ref().map(|s| &s.read);
    let str_day = |s: &Option<String>| s.as_deref().and_then(Date::parse);

    // The page is about the last bill unless a newer one is typed in.
    let newest = c.statements.first();
    let page_closes = page.and_then(|p| str_day(&p.closes_on));
    let page_is_newest = match (page_closes, newest.and_then(|n| Date::parse(&n.closes_on))) {
        (Some(p), Some(n)) => p >= n,
        // No closing day at all: a later due day tells that the page has a newer bill.
        (None, Some(_)) => {
            let due = page.and_then(|p| str_day(&p.due_on));
            let last = newest.and_then(|n| Date::parse(&n.due_on));
            due.zip(last).is_some_and(|(d, l)| d > l)
        }
        _ => page.is_some(),
    };
    let same = newest
        .filter(|n| !page_is_newest || page_closes.is_some_and(|p| p.to_string() == n.closes_on));
    let same: Option<Same> = same.map(|b| Same {
        id: b.id.clone(),
        amount: b.amount_minor,
        paid: b.paid_minor,
    });
    let page = page.filter(|_| page_is_newest);

    let credits_after: i64 = match &reading_on {
        Some(on) if page.is_some() => conn.query_row(
            "SELECT coalesce(sum(amount_minor), 0) FROM d_txn WHERE account_id = ?1 AND booked_on > ?2 AND amount_minor > 0",
            params![c.account_id, on],
            |r| r.get(0),
        )?,
        _ => 0,
    };
    // Paid from another account after the page, and the card has no line of it yet.
    let opened: String = conn.query_row(
        "SELECT opening_date FROM account WHERE id = ?1",
        [&c.account_id],
        |r| r.get(0),
    )?;
    let late = lists_late(conn, &c.account_id)?;
    // SBI's total is of the hour it was read, and its own day only the one of the newest row.
    let read_on: Option<String> = match state.as_ref().filter(|_| late && reading_on.is_some()) {
        Some(s) => conn.query_row("SELECT date(?1, 'localtime')", [&s.fetched_at], |r| {
            r.get(0)
        })?,
        None => None,
    };
    // The day of the bank's total. With none, the starting balance knows what came before it.
    let on = reading_on.as_ref().max(read_on.as_ref()).unwrap_or(&opened);
    let says_paid = page.is_some_and(|p| rule::says_paid(&p.status));
    // A total that is worked out is not shown (`balance`): the list has none of the payments.
    let guessed = state.as_ref().is_some_and(|s| s.read.estimated);
    let on_total = match &reading_on {
        Some(day) if !guessed => {
            let asked = Asked {
                on,
                day,
                figures: page.map(|p| p.figures).unwrap_or_default(),
                last: page
                    .and_then(|p| p.last_payment)
                    .map(|l| (l.abs(), page.and_then(|p| str_day(&p.last_payment_on)))),
                says_paid,
                paid: same.as_ref().map_or(0, |b| b.paid),
                bill: same.as_ref().map(|b| b.amount),
            };
            on_total(conn, &c.account_id, state.as_ref(), &asked)?
        }
        _ => {
            let mut own = conn.prepare_cached("SELECT account_id = ?2 FROM txn WHERE id = ?1")?;
            let mut not_in = 0;
            for p in newest.iter().flat_map(|b| &b.payments) {
                if p.booked_on > *on
                    && !own.query_row(params![p.txn_id, c.account_id], |r| r.get::<_, bool>(0))?
                {
                    not_in += p.amount_minor;
                }
            }
            OnTotal {
                not_in,
                ..Default::default()
            }
        }
    };
    let not_on_card = on_total.not_in;
    // The card owes that much less: else a paid bill comes back as the "next" one. A bill
    // rounded up to the rupee leaves some paise: that is not money that the card holds.
    let owed = match owed - not_on_card {
        o if not_on_card > 0 && owed > 0 && o < 0 && o > -rule::GAP_FROM_MINOR => 0,
        o => o,
    };
    // SBI's total and its list of payments do not change on the same day: the larger one counts.
    let owed = if gap.is_some() && late {
        owed.max(-ledger - paid_elsewhere(conn, &c.account_id, state.as_ref())?)
    } else {
        owed
    };
    c.not_on_card = not_on_card;
    c.payment_in_doubt = on_total.in_doubt.clone();
    // Two payments of one amount, and the second is more than the bill.
    let twice = |b: &StatementView| {
        let more = b.paid_minor - b.amount_minor + rule::GAP_FROM_MINOR;
        let mut each = b.payments.iter().enumerate();
        b.amount_minor > 0
            && each.any(|(i, p)| {
                let same = |q: &Payment| (q.amount_minor - p.amount_minor).abs() < 100;
                more >= p.amount_minor && b.payments.iter().skip(i + 1).any(same)
            })
    };
    c.credit_in_doubt = not_on_card > 0 && newest.is_some_and(twice);
    // The payer's bank can book the payment of the bill before after the next bill closed: this one
    // is still open. A payment that the bank's total does not have yet came after this bill, so the
    // bill holds the old one, and the payment is a part of it.
    let of_before = not_on_card == 0
        && same.as_ref().is_some_and(|b| {
            let bank = page.and_then(|p| p.figures.outstanding);
            bank.is_some_and(|t| t >= b.amount - rule::GAP_FROM_MINOR)
        });
    if of_before {
        pay_the_one_before(conn, c)?;
    }
    let same = same.map(|b| Same {
        paid: c.statements.first().map_or(b.paid, |n| n.paid_minor),
        ..b
    });
    c.parts = rule::parts(
        owed,
        same.as_ref().map(|b| rule::Bill {
            amount: b.amount,
            // The bank's total stands: so does what it asks for.
            paid: b.paid - on_total.doubt,
        }),
        page.map(|p| p.figures.without_process(on_total.in_process))
            .as_ref(),
        says_paid,
        credits_after + not_on_card,
    );

    // The bank knows best what is left of its newest bill. Every place that asks for
    // it (Bills, the calendar feed) must say the same.
    let (left, same_id) = (c.parts.left_minor, same.map(|b| b.id));
    let asks =
        says_paid || on_total.doubt > 0 || page.is_some_and(|p| p.figures.statement.is_some());
    if asks
        && let Some(b) = c
            .statements
            .iter_mut()
            .find(|b| Some(&b.id) == same_id.as_ref())
        && b.amount_minor > 0
        && !b.paid_marked
    {
        b.left_minor = left;
        b.state = state_of(b.amount_minor, left, b.amount_minor - left, b.days_left).into();
    }
    let same = c
        .statements
        .iter()
        .find(|b| Some(&b.id) == same_id.as_ref());

    if same.is_some() || page.is_some_and(|p| p.figures.statement.is_some()) {
        let closes = page_closes
            .filter(|_| page.is_some())
            .or_else(|| same.and_then(|b| Date::parse(&b.closes_on)));
        let due = page
            .and_then(|p| str_day(&p.due_on))
            .or_else(|| same.and_then(|b| Date::parse(&b.due_on)));
        let found = same.map_or(0, |b| b.paid_minor);
        c.bill = Some(BillView {
            statement_id: same.map(|b| b.id.clone()),
            from: closes
                .zip(c.statement_day)
                .and_then(|(d, day)| rule::cycle_of(d, day))
                .map(|(from, _)| from.to_string()),
            closes_on: closes.map(|d| d.to_string()),
            due_on: due.map(|d| d.to_string()),
            days_left: due.map(|d| today.days_until(d)),
            amount_minor: page
                .and_then(|p| p.figures.statement)
                .filter(|_| same.is_none() || !state.as_ref().is_some_and(|s| s.closes_unprinted))
                .or_else(|| same.map(|b| b.amount_minor)),
            min_due_minor: page
                .and_then(|p| p.min_due)
                .or_else(|| same.and_then(|b| b.min_due_minor)),
            paid_minor: page.and_then(|p| p.figures.credits).map_or(found, |k| {
                // The page counts a payment some days after its total has it.
                k.max(on_total.settled) + on_total.in_process + credits_after + not_on_card
            }),
            paid_marked: same.is_some_and(|b| b.paid_marked),
        });
    }
    if let Some((from, to)) = c.statement_day.and_then(|d| rule::cycle_now(today, d)) {
        c.cycle_from = Some(from.to_string());
        c.cycle_to = Some(to.to_string());
        c.cycle_due_on = c
            .due_day
            .and_then(|_| cycle(to, c.statement_day?, c.due_day))
            .map(|(_, due)| due.to_string());
    }
    let Some(s) = state else { return Ok(()) };
    // Fetched before or on the last bill day: that bill is not in it. The figure's own
    // day does not say this: some banks date it by the last payment.
    let fetched_on: Option<String> =
        conn.query_row("SELECT date(?1, 'localtime')", [&s.fetched_at], |r| {
            r.get(0)
        })?;
    if let Some(last) = c.statement_day.and_then(|d| rule::last_close(today, d))
        && last < today
        && fetched_on.unwrap_or_else(|| s.as_of.clone()) <= last.to_string()
        && c.bill
            .as_ref()
            .and_then(|b| b.closes_on.as_ref())
            .is_none_or(|x| *x < last.to_string())
    {
        c.unread_bill_on = Some(last.to_string());
    }
    c.difference = difference(conn, &c.account_id, &s)?.map(|more| DifferenceView {
        more_minor: more,
        since: s.gap_since.clone().unwrap_or_else(|| s.as_of.clone()),
        can_be_unsettled: s.read.figures.unsettled.is_none(),
    });
    c.bank = Some(PageView {
        as_of: s.as_of,
        fetched_at: s.fetched_at,
        unsettled_minor: s.read.figures.unsettled,
        available_minor: s.read.figures.available,
        outstanding_minor: s.read.figures.outstanding,
        prints_limit: s.read.figures.limit.is_some_and(|l| l > 0),
        rest: s.rest,
        status: s.read.status,
        last_payment_minor: s.read.last_payment,
        last_payment_on: s.read.last_payment_on,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_days() {
        let d = |s: &str| Date::parse(s).unwrap();
        assert_eq!(
            cycle(d("2026-12-11"), 5, Some(25)),
            Some((d("2026-12-05"), d("2026-12-25")))
        );
        assert_eq!(
            cycle(d("2026-12-03"), 5, Some(2)),
            Some((d("2026-11-05"), d("2026-12-02")))
        );
        assert_eq!(
            cycle(d("2026-03-01"), 31, Some(20)),
            Some((d("2026-02-28"), d("2026-03-20")))
        );
    }
}
