//! Ledger commands: accounts, payments, categories seed and allocation lines
//! (`docs/DATA-MODEL.md` R1-R3). Each `pub fn` here is one command handler body;
//! `cmd.rs` runs it through the command bus, so every change has history and undo.

use crate::command::{self, CmdError, CmdMeta};
use crate::db::Db;
use crate::{NOW_SQL, new_id};
use pennywise_core::account::{Kind, Purpose};
use pennywise_core::calendar::Date;
use pennywise_core::flow::Flow;
use pennywise_core::money::{self, MAX_ABS_MINOR};
use pennywise_core::rail::Rail;
use rusqlite::{OptionalExtension, Transaction, params};
use serde::Deserialize;
use serde_json::{Value, json};

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

/// An amount from a client: `{"minor": 25000}` or typed text such as `"250"`,
/// `"2.5k"` or `"1,23,456.78"` (parsed by `pennywise_core::money`).
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Amount {
    Minor { minor: i64 },
    Text(String),
}

impl Amount {
    pub fn minor(&self) -> R<i64> {
        let v = match self {
            Amount::Minor { minor } => *minor,
            Amount::Text(s) => {
                money::parse_typed(s).map_err(|e| rejected(format!("amount: {e}")))?
            }
        };
        if v.unsigned_abs() > MAX_ABS_MINOR as u64 {
            return Err(rejected("amount is too large"));
        }
        Ok(v)
    }

    /// `None` for empty text (clears an optional amount).
    fn optional(&self) -> R<Option<i64>> {
        match self {
            Amount::Text(s) if s.trim().is_empty() => Ok(None),
            a => a.minor().map(Some),
        }
    }
}

fn date(s: &str, what: &str) -> R<Date> {
    Date::parse(s).ok_or_else(|| rejected(format!("{what}: use a date like 2026-04-01")))
}

fn text(s: &str, what: &str, max: usize) -> R<String> {
    let t = s.trim();
    if t.chars().count() > max {
        return Err(rejected(format!("{what}: at most {max} characters")));
    }
    if t.chars().any(|c| c.is_control()) {
        return Err(rejected(format!("{what}: no control characters")));
    }
    Ok(t.to_string())
}

fn name(s: &str, what: &str, max: usize) -> R<String> {
    let t = text(s, what, max)?;
    if t.is_empty() {
        return Err(rejected(format!("{what} is empty")));
    }
    Ok(t)
}

fn opt_text(s: &Option<String>, what: &str, max: usize) -> R<Option<String>> {
    Ok(match s {
        Some(v) => Some(text(v, what, max)?).filter(|t| !t.is_empty()),
        None => None,
    })
}

fn last4(s: &Option<String>) -> R<Option<String>> {
    let v = opt_text(s, "last 4 digits", 4)?;
    if let Some(d) = &v
        && (d.len() != 4 || !d.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(rejected("last 4 digits: 4 digits"));
    }
    Ok(v)
}

fn day(d: Option<u8>, what: &str) -> R<Option<i64>> {
    match d {
        Some(n) if !(1..=31).contains(&n) => Err(rejected(format!("{what}: 1 to 31"))),
        other => Ok(other.map(i64::from)),
    }
}

/// The account must exist (not undone). `writable` also refuses an archived one.
fn account(tx: &Transaction, id: &str, writable: bool) -> R<Kind> {
    let row: Option<(String, Option<String>)> = tx
        .query_row(
            "SELECT kind, archived_at FROM account WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (kind, archived) = row.ok_or_else(|| rejected("no such account"))?;
    if writable && archived.is_some() {
        return Err(rejected("that account is archived; restore it first"));
    }
    kind.parse().map_err(|_| rejected("account kind"))
}

fn category(tx: &Transaction, id: &str) -> R<()> {
    let archived: Option<Option<String>> = tx
        .query_row(
            // The hidden transfer kinds stay out of the lists, but "It is a transfer" files under them.
            "SELECT CASE WHEN key LIKE 'transfer.%' THEN NULL ELSE archived_at END \
             FROM category WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    match archived {
        None => Err(rejected("no such category")),
        Some(Some(_)) => Err(rejected("that category is archived")),
        Some(None) => Ok(()),
    }
}

/// A txn's facts, for checks.
struct TxnFacts {
    origin: String,
    amount: i64,
    status: String,
    updated_at: String,
}

fn txn(tx: &Transaction, id: &str) -> R<TxnFacts> {
    tx.query_row(
        "SELECT origin, amount_minor, status, updated_at FROM txn \
         WHERE id = ?1 AND deleted_at IS NULL AND merged_into IS NULL",
        [id],
        |r| {
            Ok(TxnFacts {
                origin: r.get(0)?,
                amount: r.get(1)?,
                status: r.get(2)?,
                updated_at: r.get(3)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| rejected("no such payment"))
    .and_then(|f| crate::lock::check(tx, id).map(|_| f))
}

/// The whole row as JSON (for a conflict answer).
fn row_json(tx: &Transaction, table: &str, id: &str) -> R<Value> {
    let cols = crate::history::columns(tx, table)?;
    let s: String = tx.query_row(
        &format!(
            "SELECT {} FROM {} WHERE id = ?1",
            crate::history::row_json_expr(&cols, ""),
            crate::history::ident(table)
        ),
        [id],
        |r| r.get(0),
    )?;
    Ok(serde_json::from_str(&s)?)
}

fn check_version(
    tx: &Transaction,
    table: &str,
    id: &str,
    current: &str,
    want: &Option<String>,
) -> R<()> {
    match want {
        Some(w) if w != current => Err(CmdError::Conflict(json!({
            "table": table,
            "current": row_json(tx, table, id)?,
        }))),
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------- seed

/// Add the built-in categories once per seed version. A category whose key the
/// vault already has keeps the user's edits: it takes a new built-in name only
/// while it still has the old one, and a built-in no longer offered is archived.
pub fn seed(db: &mut Db) -> R<()> {
    let seed = pennywise_core::category::seed_in();
    let cmd_id = format!("seed.categories.IN.v{}", seed.version);
    let args = json!({ "version": seed.version });
    let meta = CmdMeta {
        cmd_id: &cmd_id,
        name: "seed.categories",
        args: &args,
        client: "system",
    };
    command::execute(db, &meta, |tx| {
        let mut added = 0;
        let mut ids = std::collections::HashMap::new();
        for c in &seed.categories {
            let have: Option<String> = tx
                .query_row(
                    "SELECT id FROM category WHERE key = ?1 AND deleted_at IS NULL",
                    [&c.key],
                    |r| r.get(0),
                )
                .optional()?;
            // The user deleted this built-in (or its parent): a new seed does not bring it back.
            let parent_gone = c.parent.as_ref().is_some_and(|p| !ids.contains_key(p));
            if have.is_none() {
                let deleted: bool = tx.query_row(
                    "SELECT count(*) > 0 FROM category WHERE key = ?1 AND deleted_at IS NOT NULL",
                    [&c.key],
                    |r| r.get(0),
                )?;
                if deleted || parent_gone {
                    continue;
                }
            }
            let id = match have {
                Some(id) => {
                    // A later version: its new name (if the user kept the old one),
                    // its place in the list, and archived if no longer offered.
                    if let Some(was) = &c.was {
                        tx.execute(
                            &format!("UPDATE category SET name = ?2, updated_at = {NOW_SQL} WHERE id = ?1 AND name = ?3"),
                            params![id, c.name, was],
                        )?;
                    }
                    tx.execute("UPDATE category SET sort = ?2 WHERE id = ?1", params![id, c.sort])?;
                    if c.hidden {
                        tx.execute(
                            &format!(
                                "UPDATE category SET archived_at = {NOW_SQL}, updated_at = {NOW_SQL} \
                                 WHERE id = ?1 AND archived_at IS NULL"
                            ),
                            [&id],
                        )?;
                    }
                    id
                }
                None => {
                    let id = new_id();
                    let parent = c.parent.as_ref().and_then(|p| ids.get(p)).cloned();
                    tx.execute(
                        &format!(
                            "INSERT INTO category (id, key, parent_id, name, flow_default, nature, fixity, \
                             report_group, color, sort, archived_at, created_at, updated_at) \
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, CASE WHEN ?11 THEN {NOW_SQL} END, \
                             {NOW_SQL}, {NOW_SQL})"
                        ),
                        params![
                            id,
                            c.key,
                            parent,
                            c.name,
                            c.flow.as_str(),
                            c.nature.map(|n| n.as_str()),
                            c.fixity.map(|f| f.as_str()),
                            c.group,
                            c.color,
                            c.sort,
                            c.hidden
                        ],
                    )?;
                    added += 1;
                    id
                }
            };
            ids.insert(c.key.clone(), id);
        }
        Ok(json!({ "added": added }))
    })
    .map(|_| ())
}

// ---------------------------------------------------------------- accounts

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardTerms {
    pub limit: Option<Amount>,
    pub statement_day: Option<u8>,
    pub due_day: Option<u8>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewAccount {
    pub name: String,
    pub kind: Kind,
    pub purpose: Option<Purpose>,
    pub institution: Option<String>,
    pub last4: Option<String>,
    /// Signed, from the account's view: an amount owed on a card or loan is negative.
    pub opening: Option<Amount>,
    /// The day the opening balance is true at the end of.
    pub opening_date: String,
    pub min_balance: Option<Amount>,
    pub card: Option<CardTerms>,
}

fn write_card(tx: &Transaction, id: &str, c: &CardTerms) -> R<()> {
    let limit = match &c.limit {
        Some(a) => a.optional()?,
        None => None,
    };
    if limit.is_some_and(|l| l < 0) {
        return Err(rejected("card limit is negative"));
    }
    tx.execute(
        &format!(
            "INSERT INTO card_terms (account_id, limit_minor, statement_day, due_day, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, {NOW_SQL}, {NOW_SQL}) \
             ON CONFLICT (account_id) DO UPDATE SET limit_minor = excluded.limit_minor, \
             statement_day = excluded.statement_day, due_day = excluded.due_day, \
             updated_at = excluded.updated_at, deleted_at = NULL"
        ),
        params![
            id,
            limit,
            day(c.statement_day, "statement day")?,
            day(c.due_day, "due day")?
        ],
    )?;
    Ok(())
}

pub fn account_create(tx: &Transaction, a: &NewAccount) -> R<Value> {
    let name = name(&a.name, "account name", 60)?;
    let opening = match &a.opening {
        Some(x) => x.minor()?,
        None => 0,
    };
    let opening_date = date(&a.opening_date, "opening date")?;
    let min_balance = match &a.min_balance {
        Some(x) => x.optional()?,
        None => None,
    };
    let id = new_id();
    let sort: i64 = tx.query_row("SELECT coalesce(max(sort), 0) + 10 FROM account", [], |r| {
        r.get(0)
    })?;
    tx.execute(
        &format!(
            "INSERT INTO account (id, name, kind, class, tracking, liquidity, purpose, institution, last4, \
             opening_minor, opening_date, min_balance_minor, sort, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, {NOW_SQL}, {NOW_SQL})"
        ),
        params![
            id,
            name,
            a.kind.as_str(),
            a.kind.class().as_str(),
            a.kind.default_tracking().as_str(),
            a.kind.default_liquidity().as_str(),
            a.purpose.unwrap_or(a.kind.default_purpose()).as_str(),
            opt_text(&a.institution, "bank", 60)?,
            last4(&a.last4)?,
            opening,
            opening_date.to_string(),
            min_balance,
            sort
        ],
    )?;
    if let Some(c) = &a.card {
        if a.kind != Kind::CreditCard {
            return Err(rejected("card terms are for credit cards only"));
        }
        write_card(tx, &id, c)?;
    }
    Ok(json!({ "id": id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountUpdate {
    pub id: String,
    pub if_updated_at: Option<String>,
    pub name: Option<String>,
    pub purpose: Option<Purpose>,
    pub institution: Option<String>,
    pub last4: Option<String>,
    pub opening: Option<Amount>,
    pub opening_date: Option<String>,
    pub min_balance: Option<Amount>,
    pub card: Option<CardTerms>,
    /// The card network ("visa", "rupay", ...); "" clears it.
    #[serde(default)]
    pub network: Option<String>,
}

/// The card networks the app has a mark for.
pub const NETWORKS: [&str; 5] = ["visa", "mastercard", "rupay", "amex", "diners"];

pub fn account_update(tx: &Transaction, a: &AccountUpdate) -> R<Value> {
    let kind = account(tx, &a.id, false)?;
    let current: String = tx.query_row(
        "SELECT updated_at FROM account WHERE id = ?1",
        [&a.id],
        |r| r.get(0),
    )?;
    check_version(tx, "account", &a.id, &current, &a.if_updated_at)?;
    let mut sets: Vec<(&str, rusqlite::types::Value)> = Vec::new();
    use rusqlite::types::Value as V;
    let opt = |v: Option<String>| v.map(V::Text).unwrap_or(V::Null);
    if let Some(n) = &a.name {
        sets.push(("name", V::Text(name(n, "account name", 60)?)));
    }
    if let Some(p) = a.purpose {
        sets.push(("purpose", V::Text(p.as_str().into())));
    }
    if a.institution.is_some() {
        sets.push(("institution", opt(opt_text(&a.institution, "bank", 60)?)));
    }
    if a.last4.is_some() {
        sets.push(("last4", opt(last4(&a.last4)?)));
    }
    if let Some(n) = &a.network {
        let n = n.trim().to_lowercase();
        if !n.is_empty() && !NETWORKS.contains(&n.as_str()) {
            return Err(rejected("network: visa, mastercard, rupay, amex or diners"));
        }
        sets.push(("network", if n.is_empty() { V::Null } else { V::Text(n) }));
    }
    if let Some(o) = &a.opening {
        sets.push(("opening_minor", V::Integer(o.minor()?)));
    }
    if let Some(d) = &a.opening_date {
        sets.push((
            "opening_date",
            V::Text(date(d, "opening date")?.to_string()),
        ));
    }
    if let Some(m) = &a.min_balance {
        sets.push((
            "min_balance_minor",
            m.optional()?.map(V::Integer).unwrap_or(V::Null),
        ));
    }
    if !sets.is_empty() {
        let assigns: Vec<String> = sets
            .iter()
            .enumerate()
            .map(|(i, (c, _))| format!("{c} = ?{}", i + 2))
            .collect();
        let mut values: Vec<V> = vec![V::Text(a.id.clone())];
        values.extend(sets.into_iter().map(|(_, v)| v));
        tx.execute(
            &format!(
                "UPDATE account SET {}, updated_at = {NOW_SQL} WHERE id = ?1",
                assigns.join(", ")
            ),
            rusqlite::params_from_iter(values),
        )?;
    }
    if let Some(c) = &a.card {
        if kind != Kind::CreditCard {
            return Err(rejected("card terms are for credit cards only"));
        }
        write_card(tx, &a.id, c)?;
    }
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountArchive {
    pub id: String,
    pub archived: bool,
}

pub fn account_archive(tx: &Transaction, a: &AccountArchive) -> R<Value> {
    account(tx, &a.id, false)?;
    let n = tx.execute(
        &format!(
            "UPDATE account SET archived_at = CASE WHEN ?2 THEN coalesce(archived_at, {NOW_SQL}) END, \
             updated_at = {NOW_SQL} WHERE id = ?1 AND (archived_at IS NULL) = ?2"
        ),
        params![a.id, a.archived],
    )?;
    Ok(json!({ "id": a.id, "changed": n > 0 }))
}

// ---------------------------------------------------------------- payments

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// Money leaves the account (spent, paid, withdrawn).
    Out,
    /// Money enters the account (received, refunded).
    In,
}

fn signed(direction: Direction, amount: &Amount) -> R<i64> {
    let v = amount.minor()?;
    if v <= 0 {
        return Err(rejected("enter an amount above zero"));
    }
    Ok(match direction {
        Direction::Out => -v,
        Direction::In => v,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewTxn {
    pub account_id: String,
    pub booked_on: String,
    pub direction: Direction,
    pub amount: Amount,
    pub text: String,
    pub category_id: Option<String>,
    pub flow: Option<Flow>,
    pub note: Option<String>,
    pub rail: Option<Rail>,
}

/// Make sure a live `txn_user` row exists. A row that undo removed comes back
/// empty, so an old category never reappears by accident.
pub(crate) fn ensure_user(tx: &Transaction, txn_id: &str) -> R<()> {
    let deleted: Option<Option<String>> = tx
        .query_row(
            "SELECT deleted_at FROM txn_user WHERE txn_id = ?1",
            [txn_id],
            |r| r.get(0),
        )
        .optional()?;
    match deleted {
        Some(None) => {}
        Some(Some(_)) => {
            tx.execute(
                &format!(
                    "UPDATE txn_user SET category_id = NULL, payee_id = NULL, flow = NULL, \
                     income_source_id = NULL, note = NULL, reviewed_at = NULL, dup_ok = 0, \
                     deleted_at = NULL, updated_at = {NOW_SQL} WHERE txn_id = ?1"
                ),
                [txn_id],
            )?;
        }
        None => {
            tx.execute(
                &format!(
                    "INSERT INTO txn_user (txn_id, created_at, updated_at) VALUES (?1, {NOW_SQL}, {NOW_SQL})"
                ),
                [txn_id],
            )?;
        }
    }
    Ok(())
}

fn set_category(
    tx: &Transaction,
    txn_id: &str,
    category_id: &Option<String>,
    flow: Option<Flow>,
) -> R<()> {
    if let Some(c) = category_id {
        category(tx, c)?;
    }
    ensure_user(tx, txn_id)?;
    tx.execute(
        &format!(
            "UPDATE txn_user SET category_id = ?2, flow = ?3, updated_at = {NOW_SQL} WHERE txn_id = ?1"
        ),
        params![txn_id, category_id, flow.map(|f| f.as_str())],
    )?;
    Ok(())
}

pub fn txn_create(tx: &Transaction, a: &NewTxn) -> R<Value> {
    account(tx, &a.account_id, true)?;
    let booked = date(&a.booked_on, "date")?;
    let amount = signed(a.direction, &a.amount)?;
    let text = name(&a.text, "description", 500)?;
    let note = opt_text(&a.note, "note", 1000)?;
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO txn (id, account_id, booked_on, amount_minor, rail, status, text, origin, \
             created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, 'settled', ?6, 'manual', {NOW_SQL}, {NOW_SQL})"
        ),
        params![
            id,
            a.account_id,
            booked.to_string(),
            amount,
            a.rail.unwrap_or(Rail::Unknown).as_str(),
            text
        ],
    )?;
    if a.category_id.is_some() || a.flow.is_some() {
        set_category(tx, &id, &a.category_id, a.flow)?;
    }
    if note.is_some() {
        ensure_user(tx, &id)?;
        tx.execute(
            "UPDATE txn_user SET note = ?2 WHERE txn_id = ?1",
            params![id, note],
        )?;
    }
    Ok(json!({ "id": id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TxnUpdate {
    pub id: String,
    pub if_updated_at: Option<String>,
    pub account_id: Option<String>,
    pub booked_on: Option<String>,
    pub direction: Option<Direction>,
    pub amount: Option<Amount>,
    pub text: Option<String>,
    pub rail: Option<Rail>,
}

pub fn txn_update(tx: &Transaction, a: &TxnUpdate) -> R<Value> {
    let t = txn(tx, &a.id)?;
    check_version(tx, "txn", &a.id, &t.updated_at, &a.if_updated_at)?;
    if t.origin != "manual" {
        return Err(rejected(
            "a bank line cannot be edited; change its category or add a note",
        ));
    }
    let amount = match (&a.amount, a.direction) {
        (Some(x), Some(d)) => signed(d, x)?,
        (Some(x), None) => signed(
            if t.amount < 0 {
                Direction::Out
            } else {
                Direction::In
            },
            x,
        )?,
        (None, Some(d)) => match d {
            Direction::Out => -t.amount.abs(),
            Direction::In => t.amount.abs(),
        },
        (None, None) => t.amount,
    };
    if amount != t.amount {
        let lines: i64 = tx.query_row(
            "SELECT count(*) FROM txn_alloc WHERE txn_id = ?1 AND deleted_at IS NULL",
            [&a.id],
            |r| r.get(0),
        )?;
        if lines > 0 {
            return Err(rejected("this payment is split; remove the split first"));
        }
    }
    if let Some(acc) = &a.account_id {
        account(tx, acc, true)?;
    }
    let booked = match &a.booked_on {
        Some(d) => Some(date(d, "date")?.to_string()),
        None => None,
    };
    let text = match &a.text {
        Some(s) => Some(name(s, "description", 500)?),
        None => None,
    };
    tx.execute(
        &format!(
            "UPDATE txn SET account_id = coalesce(?2, account_id), booked_on = coalesce(?3, booked_on), \
             amount_minor = ?4, text = coalesce(?5, text), rail = coalesce(?6, rail), \
             updated_at = {NOW_SQL} WHERE id = ?1"
        ),
        params![
            a.id,
            a.account_id,
            booked,
            amount,
            text,
            a.rail.map(|r| r.as_str())
        ],
    )?;
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TxnCategorise {
    pub id: String,
    pub category_id: Option<String>,
    pub flow: Option<Flow>,
}

pub fn txn_categorise(tx: &Transaction, a: &TxnCategorise) -> R<Value> {
    txn(tx, &a.id)?;
    set_category(tx, &a.id, &a.category_id, a.flow)?;
    // A split payment keeps a category on each of its parts, so the pick goes to my
    // part too. Other people's parts have no category and stay as they are.
    tx.execute(
        &format!(
            "UPDATE txn_alloc SET category_id = ?2, updated_at = {NOW_SQL} \
             WHERE txn_id = ?1 AND deleted_at IS NULL AND flow IS NULL AND note = 'My part' \
             AND category_id IS NOT ?2"
        ),
        params![a.id, a.category_id],
    )?;
    follow_pick(tx, &a.id, a.flow, &a.category_id)?;
    // "Between my accounts" or a card bill: the payment is a transfer at once, with its
    // other side when that is here, else alone until it comes.
    let marked: bool = match &a.category_id {
        Some(c) => tx
            .query_row(
                "SELECT key IN ('transfer.own', 'transfer.card_bill') FROM category WHERE id = ?1",
                [c],
                |r| r.get::<_, Option<bool>>(0),
            )
            .optional()?
            .flatten()
            .unwrap_or(false),
        None => false,
    };
    if marked {
        crate::transfer::scan(tx)?;
    }
    Ok(json!({ "id": a.id }))
}

/// What a pick does to the payment's transfer or refund link, also when the pick itself is
/// a rule for the payee.
pub fn follow_pick(
    tx: &Transaction,
    txn_id: &str,
    flow: Option<Flow>,
    category_id: &Option<String>,
) -> R<()> {
    // The flow this choice gives: the user's, else the category's.
    let flow: Option<String> = match (flow, category_id) {
        (Some(f), _) => Some(f.as_str().to_string()),
        (None, Some(c)) => tx
            .query_row(
                "SELECT flow_default FROM category WHERE id = ?1",
                [c],
                |r| r.get(0),
            )
            .optional()?,
        (None, None) => None,
    };
    crate::transfer::follow_category(tx, txn_id, flow.as_deref())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TxnNote {
    pub id: String,
    pub note: String,
}

pub fn txn_note(tx: &Transaction, a: &TxnNote) -> R<Value> {
    txn(tx, &a.id)?;
    let note = opt_text(&Some(a.note.clone()), "note", 1000)?;
    ensure_user(tx, &a.id)?;
    let before: Option<String> = tx.query_row(
        "SELECT note FROM txn_user WHERE txn_id = ?1",
        [&a.id],
        |r| r.get(0),
    )?;
    tx.execute(
        &format!("UPDATE txn_user SET note = ?2, updated_at = {NOW_SQL} WHERE txn_id = ?1"),
        params![a.id, note],
    )?;
    // "HDFC card bill": the note can say what the payment is, or say it no longer.
    if [&before, &note]
        .into_iter()
        .flatten()
        .any(|n| pennywise_core::transfer::note_names_a_card(n))
    {
        crate::transfer::scan(tx)?;
    }
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TxnReview {
    pub id: String,
    pub reviewed: bool,
}

/// Many payments at once (selection mode, build step 10): one command, so one
/// undo puts every one back.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TxnMany {
    pub ids: Vec<String>,
    /// For `txn.categorise_many`.
    #[serde(default)]
    pub category_id: Option<String>,
    /// For `txn.review_many`.
    #[serde(default)]
    pub reviewed: Option<bool>,
}

fn many_ids(a: &TxnMany) -> R<()> {
    if a.ids.is_empty() || a.ids.len() > 5_000 {
        return Err(CmdError::Rejected("pick 1 to 5,000 payments".into()));
    }
    Ok(())
}

pub fn txn_categorise_many(tx: &Transaction, a: &TxnMany) -> R<Value> {
    many_ids(a)?;
    for id in &a.ids {
        txn_categorise(
            tx,
            &TxnCategorise {
                id: id.clone(),
                category_id: a.category_id.clone(),
                flow: None,
            },
        )?;
    }
    Ok(json!({ "n": a.ids.len() }))
}

pub fn txn_review_many(tx: &Transaction, a: &TxnMany) -> R<Value> {
    many_ids(a)?;
    for id in &a.ids {
        txn_review(
            tx,
            &TxnReview {
                id: id.clone(),
                reviewed: a.reviewed.unwrap_or(true),
            },
        )?;
    }
    Ok(json!({ "n": a.ids.len() }))
}

pub fn txn_review(tx: &Transaction, a: &TxnReview) -> R<Value> {
    txn(tx, &a.id)?;
    ensure_user(tx, &a.id)?;
    tx.execute(
        &format!(
            "UPDATE txn_user SET reviewed_at = CASE WHEN ?2 THEN coalesce(reviewed_at, {NOW_SQL}) END, \
             updated_at = {NOW_SQL} WHERE txn_id = ?1"
        ),
        params![a.id, a.reviewed],
    )?;
    Ok(json!({ "id": a.id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TxnId {
    pub id: String,
}

/// Remove a payment from every total. It stays (and stays linked to its bank
/// lines), so a re-import cannot bring it back; `txn.restore` or undo reverses it.
pub fn txn_void(tx: &Transaction, a: &TxnId, void: bool) -> R<Value> {
    let t = txn(tx, &a.id)?;
    let (from, to) = if void {
        ("settled", "void")
    } else {
        ("void", "settled")
    };
    if t.status != from && !(void && t.status == "pending") {
        return Err(rejected(if void {
            "this payment is not active"
        } else {
            "this payment is not deleted"
        }));
    }
    tx.execute(
        &format!("UPDATE txn SET status = ?2, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![a.id, to],
    )?;
    // The bill or the other side that it had is free for another payment, or taken again.
    crate::transfer::scan(tx)?;
    Ok(json!({ "id": a.id }))
}

// ---------------------------------------------------------------- allocation

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllocLine {
    /// Signed like the txn amount.
    pub amount: Amount,
    pub category_id: Option<String>,
    pub flow: Option<Flow>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllocSet {
    pub txn_id: String,
    /// Empty removes the split.
    pub lines: Vec<AllocLine>,
}

pub fn alloc_set(tx: &Transaction, a: &AllocSet) -> R<Value> {
    let t = txn(tx, &a.txn_id)?;
    if a.lines.len() == 1 || a.lines.len() > 50 {
        return Err(rejected("a split has 2 to 50 lines"));
    }
    let mut amounts = Vec::with_capacity(a.lines.len());
    for l in &a.lines {
        let v = l.amount.minor()?;
        if v == 0 {
            return Err(rejected("a split line cannot be zero"));
        }
        if let Some(c) = &l.category_id {
            category(tx, c)?;
        }
        amounts.push(v);
    }
    if !a.lines.is_empty() && amounts.iter().sum::<i64>() != t.amount {
        return Err(rejected(format!(
            "the lines must add up to {}",
            money::format_inr(t.amount)
        )));
    }
    tx.execute(
        &format!(
            "UPDATE txn_alloc SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
             WHERE txn_id = ?1 AND deleted_at IS NULL"
        ),
        [&a.txn_id],
    )?;
    for (i, (l, v)) in a.lines.iter().zip(amounts).enumerate() {
        tx.execute(
            &format!(
                "INSERT INTO txn_alloc (id, txn_id, line_no, amount_minor, category_id, flow, note, \
                 created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, {NOW_SQL}, {NOW_SQL})"
            ),
            params![
                new_id(),
                a.txn_id,
                i as i64 + 1,
                v,
                l.category_id,
                l.flow.map(|f| f.as_str()),
                opt_text(&l.note, "line note", 200)?
            ],
        )?;
    }
    Ok(json!({ "txn_id": a.txn_id, "lines": a.lines.len() }))
}
