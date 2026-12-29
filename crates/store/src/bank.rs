//! Banks the server fetches from (docs/PROTOCOL.md), and the import of what a
//! fetch read.
//!
//! A fetch never edits a payment. It adds the lines the ledger does not have
//! yet (`pennywise_core::matcher`), links the ones it has, and holds the ones
//! it cannot place. One fetch is one command, `import.commit`, so it has
//! history and undo like every other change.

use crate::command::{self, CmdError, CmdMeta, Outcome};
use crate::db::Db;
use crate::opening;
use crate::{NOW_SQL, new_id};
use pennywise_core::account::Kind;
use pennywise_core::calendar::Date;
use pennywise_core::matcher::{self, Decision, Existing, Line};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

type R<T> = Result<T, CmdError>;

fn rejected(msg: impl Into<String>) -> CmdError {
    CmdError::Rejected(msg.into())
}

/// The banks Pennywise can fetch from, as stored in `connector.bank`.
pub const BANKS: &[&str] = &["sbi", "hdfc", "icici", "axis", "indmoney"];

/// Banks the user logs in to by scanning a QR code with the bank's app. They
/// keep no stored user id or password.
pub const QR_BANKS: &[&str] = &["hdfc", "icici"];

/// QR banks that can also keep a user id and password. With a saved login the
/// fetch types it (HDFC then asks for the SMS OTP; ICICI falls back to the QR
/// code when it asks for an OTP or a CAPTCHA); without one it shows the QR code.
pub const OPTIONAL_LOGIN: &[&str] = &["hdfc", "icici"];

/// True when `bank` accepts a saved login (required or optional).
pub fn takes_login(bank: &str) -> bool {
    needs_login(bank) || OPTIONAL_LOGIN.contains(&bank)
}

/// True when a fetch needs a saved user id and password for `bank`.
pub fn needs_login(bank: &str) -> bool {
    !QR_BANKS.contains(&bank) && bank != "indmoney"
}

/// The bank's name as people write it.
pub fn bank_name(bank: &str) -> &'static str {
    match bank {
        "sbi" => "SBI",
        "hdfc" => "HDFC",
        "icici" => "ICICI",
        "axis" => "Axis",
        "indmoney" => "INDmoney",
        _ => "Bank",
    }
}

// ------------------------------------------------------------------ connectors

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewConnector {
    pub bank: String,
    pub label: Option<String>,
}

/// `bank.add`: the connector row. The login goes to `set_secret` (blobs.db).
pub fn connector_create(tx: &Transaction, a: &NewConnector) -> R<Value> {
    if !BANKS.contains(&a.bank.as_str()) {
        return Err(rejected("bank: one of SBI, HDFC, ICICI, Axis or INDmoney"));
    }
    let label = a
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(bank_name(&a.bank));
    if label.chars().count() > 60 {
        return Err(rejected("name: at most 60 characters"));
    }
    let id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO connector (id, bank, label, created_at, updated_at) \
             VALUES (?1, ?2, ?3, {NOW_SQL}, {NOW_SQL})"
        ),
        params![id, a.bank, label],
    )?;
    Ok(json!({ "id": id }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectorId {
    pub id: String,
}

/// `bank.remove`: the connector goes; its accounts and payments stay.
pub fn connector_remove(tx: &Transaction, a: &ConnectorId) -> R<Value> {
    tx.execute(
        &format!(
            "UPDATE connector_account SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
             WHERE connector_id = ?1 AND deleted_at IS NULL"
        ),
        [&a.id],
    )?;
    let n = tx.execute(
        &format!(
            "UPDATE connector SET deleted_at = {NOW_SQL}, updated_at = {NOW_SQL} \
             WHERE id = ?1 AND deleted_at IS NULL"
        ),
        [&a.id],
    )?;
    if n == 0 {
        return Err(rejected("no such bank"));
    }
    Ok(json!({ "id": a.id }))
}

/// The bank of a live connector.
pub fn connector_bank(conn: &Connection, id: &str) -> crate::Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT bank FROM connector WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |r| r.get(0),
        )
        .optional()?)
}

/// The key in a bank's saved login for "take the OTP from this PC's
/// clipboard" (true when it is not there).
pub const OTP_CLIPBOARD: &str = "otp_clipboard";

/// Save a bank login (a JSON object) in `blobs.db`, replacing the old one.
pub fn set_secret(blobs: &Connection, connector_id: &str, secret: &Value) -> crate::Result<()> {
    blobs.execute(
        &format!(
            "INSERT INTO bank_secret (connector_id, secret, saved_at) VALUES (?1, ?2, {NOW_SQL}) \
             ON CONFLICT (connector_id) DO UPDATE SET secret = excluded.secret, saved_at = excluded.saved_at"
        ),
        params![connector_id, secret.to_string()],
    )?;
    Ok(())
}

/// Forget a bank login (blobs.db refuses deletes, so the value is blanked).
pub fn clear_secret(blobs: &Connection, connector_id: &str) -> crate::Result<()> {
    blobs.execute(
        &format!(
            "UPDATE bank_secret SET secret = '{{}}', saved_at = {NOW_SQL} WHERE connector_id = ?1"
        ),
        [connector_id],
    )?;
    blobs.execute(
        &format!(
            "UPDATE bank_profile SET data = x'', saved_at = {NOW_SQL} WHERE connector_id = ?1"
        ),
        [connector_id],
    )?;
    Ok(())
}

/// Save the bank's browser profile (tar.gz bytes), replacing the old one.
pub fn set_profile(blobs: &Connection, connector_id: &str, data: &[u8]) -> crate::Result<()> {
    blobs.execute(
        &format!(
            "INSERT INTO bank_profile (connector_id, data, saved_at) VALUES (?1, ?2, {NOW_SQL}) \
             ON CONFLICT (connector_id) DO UPDATE SET data = excluded.data, saved_at = excluded.saved_at"
        ),
        params![connector_id, data],
    )?;
    Ok(())
}

/// The saved browser profile; None when there is none (or it was forgotten).
pub fn profile(blobs: &Connection, connector_id: &str) -> crate::Result<Option<Vec<u8>>> {
    let d: Option<Vec<u8>> = blobs
        .query_row(
            "SELECT data FROM bank_profile WHERE connector_id = ?1",
            [connector_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(d.filter(|d| !d.is_empty()))
}

pub fn secret(blobs: &Connection, connector_id: &str) -> crate::Result<Option<Value>> {
    let s: Option<String> = blobs
        .query_row(
            "SELECT secret FROM bank_secret WHERE connector_id = ?1",
            [connector_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(s.and_then(|s| serde_json::from_str(&s).ok()))
}

/// Where the next read starts: the earliest of the connector's accounts' last
/// saved day. None before the first fetch (read everything the bank shows).
/// Axis cards are left out: the fetch does not read them, so an old card must
/// not make it read the savings account from far back.
pub fn window_from(conn: &Connection, connector_id: &str) -> crate::Result<Option<String>> {
    Ok(conn.query_row(
        "SELECT min(last) FROM (SELECT (SELECT max(t.booked_on) FROM txn t \
           WHERE t.account_id = ca.account_id AND t.origin = 'import' AND t.deleted_at IS NULL) AS last \
         FROM connector_account ca WHERE ca.connector_id = ?1 AND ca.deleted_at IS NULL \
           AND ca.ext_ref NOT LIKE 'axis:card:%')",
        [connector_id],
        |r| r.get(0),
    )?)
}

/// The earliest saved day of each of the connector's accounts, by last 4
/// digits: a fetcher fills older months only before these days.
pub fn history_from(
    conn: &Connection,
    connector_id: &str,
) -> crate::Result<serde_json::Map<String, serde_json::Value>> {
    let mut st = conn.prepare(
        "SELECT a.last4, (SELECT min(t.booked_on) FROM txn t WHERE t.account_id = a.id \
           AND t.origin = 'import' AND t.deleted_at IS NULL) \
         FROM connector_account ca JOIN account a ON a.id = ca.account_id \
         WHERE ca.connector_id = ?1 AND ca.deleted_at IS NULL AND a.last4 IS NOT NULL",
    )?;
    let rows = st.query_map([connector_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
    })?;
    let mut out = serde_json::Map::new();
    for r in rows {
        let (last4, day) = r?;
        if let Some(d) = day {
            out.insert(last4, serde_json::Value::String(d));
        }
    }
    Ok(out)
}

/// The last 4 digits of the connector's credit cards that are in use: a fetcher tells which one of
/// them the bank's page did not show. A card that the user put away is not missed.
pub fn open_cards(conn: &Connection, connector_id: &str) -> crate::Result<Vec<String>> {
    let mut st = conn.prepare(
        "SELECT DISTINCT a.last4 FROM connector_account ca JOIN account a ON a.id = ca.account_id \
         WHERE ca.connector_id = ?1 AND ca.deleted_at IS NULL AND a.deleted_at IS NULL \
           AND a.archived_at IS NULL AND a.kind = 'credit_card' AND a.last4 IS NOT NULL ORDER BY 1",
    )?;
    Ok(st
        .query_map([connector_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?)
}

// ------------------------------------------------------------------ fetch log

/// Fetches kept per bank in the log (a ring: the oldest slot is overwritten).
pub const LOG_KEPT: i64 = 10;

/// One fetch, as kept in the log (blobs.db, encrypted with the vault).
pub struct FetchLog<'a> {
    pub started_at: &'a str,
    pub finished_at: &'a str,
    pub full: bool,
    pub outcome: &'a str,
    pub error: Option<&'a str>,
    /// Timestamped progress lines, for the user's eyes: never a secret.
    pub steps: &'a [String],
    pub warnings: &'a [String],
    pub result: Option<&'a Value>,
}

/// Keep one fetch in the log. blobs.db refuses deletes, so the log is a ring
/// of `LOG_KEPT` slots per bank: the newest fetch overwrites the oldest.
pub fn log_fetch(blobs: &Connection, connector_id: &str, l: &FetchLog) -> crate::Result<i64> {
    let seq: i64 = blobs.query_row(
        "SELECT coalesce(max(seq), 0) + 1 FROM fetch_log WHERE connector_id = ?1",
        [connector_id],
        |r| r.get(0),
    )?;
    blobs.execute(
        "INSERT INTO fetch_log (connector_id, slot, seq, started_at, finished_at, full_read, outcome, error, steps, warnings, result) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) \
         ON CONFLICT (connector_id, slot) DO UPDATE SET seq = excluded.seq, started_at = excluded.started_at, \
           finished_at = excluded.finished_at, full_read = excluded.full_read, outcome = excluded.outcome, \
           error = excluded.error, steps = excluded.steps, warnings = excluded.warnings, result = excluded.result",
        params![
            connector_id,
            seq % LOG_KEPT,
            seq,
            l.started_at,
            l.finished_at,
            l.full,
            l.outcome,
            l.error,
            json!(l.steps).to_string(),
            json!(l.warnings).to_string(),
            l.result.map(Value::to_string),
        ],
    )?;
    empty_photos(blobs, connector_id, Some(seq % LOG_KEPT))?;
    Ok(seq)
}

/// One picture of the bank's page after the login, for the fetch log.
#[derive(Debug, Clone)]
pub struct FetchPhoto {
    pub taken_at: String,
    pub step: String,
    pub jpeg: Vec<u8>,
}

/// Most pictures kept of one fetch, and the largest one.
pub const PHOTOS_KEPT: usize = 60;
pub const MAX_PHOTO: usize = 600 * 1024;

/// Keep some pictures of the fetch `seq`, the first of them at place `from`. `log_fetch` emptied its slot.
pub fn add_photos(
    blobs: &Connection,
    connector_id: &str,
    seq: i64,
    from: usize,
    photos: &[FetchPhoto],
) -> crate::Result<()> {
    let one = blobs.unchecked_transaction()?;
    for (n, p) in photos.iter().enumerate().map(|(n, p)| (from + n, p)) {
        if n >= PHOTOS_KEPT {
            break;
        }
        one.execute(
            "INSERT INTO fetch_photo (connector_id, slot, n, seq, taken_at, step, jpeg) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
             ON CONFLICT (connector_id, slot, n) DO UPDATE SET seq = excluded.seq, \
               taken_at = excluded.taken_at, step = excluded.step, jpeg = excluded.jpeg",
            params![
                connector_id,
                seq % LOG_KEPT,
                n as i64,
                seq,
                p.taken_at,
                p.step,
                p.jpeg
            ],
        )?;
    }
    one.commit()?;
    Ok(())
}

/// Empty the pictures of one slot, or of the whole bank (it was removed).
pub fn empty_photos(
    blobs: &Connection,
    connector_id: &str,
    slot: Option<i64>,
) -> crate::Result<()> {
    blobs.execute(
        "UPDATE fetch_photo SET seq = 0, taken_at = '', step = '', jpeg = zeroblob(0) \
         WHERE connector_id = ?1 AND (?2 IS NULL OR slot = ?2)",
        params![connector_id, slot],
    )?;
    Ok(())
}

/// One picture of one kept fetch.
pub fn fetch_photo(
    blobs: &Connection,
    connector_id: &str,
    seq: i64,
    n: i64,
) -> crate::Result<Option<Vec<u8>>> {
    Ok(blobs
        .query_row(
            "SELECT jpeg FROM fetch_photo WHERE connector_id = ?1 AND seq = ?2 AND n = ?3 AND seq > 0",
            params![connector_id, seq, n],
            |r| r.get(0),
        )
        .optional()?)
}

/// The kept fetches of one bank, newest first.
pub fn fetch_logs(blobs: &Connection, connector_id: &str) -> crate::Result<Vec<Value>> {
    let mut st = blobs.prepare(
        "SELECT seq, started_at, finished_at, full_read, outcome, error, steps, warnings, result \
         FROM fetch_log WHERE connector_id = ?1 ORDER BY seq DESC",
    )?;
    let parse = |s: Option<String>| s.and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let mut ph = blobs.prepare(
        "SELECT seq, n, taken_at, step FROM fetch_photo WHERE connector_id = ?1 AND seq > 0 ORDER BY n",
    )?;
    let mut photos: std::collections::HashMap<i64, Vec<Value>> = Default::default();
    for p in ph.query_map([connector_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            json!({ "n": r.get::<_, i64>(1)?, "at": r.get::<_, String>(2)?, "step": r.get::<_, String>(3)? }),
        ))
    })? {
        let (seq, p) = p?;
        photos.entry(seq).or_default().push(p);
    }
    let rows = st.query_map([connector_id], |r| {
        Ok(json!({
            "photos": photos.remove(&r.get::<_, i64>(0)?).unwrap_or_default(),
            "seq": r.get::<_, i64>(0)?, "started_at": r.get::<_, String>(1)?, "finished_at": r.get::<_, String>(2)?,
            "full": r.get::<_, bool>(3)?, "outcome": r.get::<_, String>(4)?, "error": r.get::<_, Option<String>>(5)?,
            "steps": parse(r.get(6)?), "warnings": parse(r.get(7)?), "result": parse(r.get(8)?),
        }))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Every payment that one kept fetch brought, newest first, and what became of it: `new` (this fetch
/// added it), `saved` (it was here before) or `held` (the user is asked). `hidden`: it is no longer in
/// the list, as the second copy of a payment. None: no such fetch, or it ended before it saved.
pub fn fetch_lines(
    main: &Connection,
    blobs: &Connection,
    connector_id: &str,
    seq: i64,
) -> crate::Result<Option<Vec<Value>>> {
    let run: Option<String> = blobs
        .query_row(
            "SELECT json_extract(result, '$.run_id') FROM fetch_log WHERE connector_id = ?1 AND seq = ?2",
            params![connector_id, seq],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let Some(run) = run else { return Ok(None) };
    let mut st = main.prepare(
        "SELECT a.name, o.posted_on, o.text, o.amount_minor, o.balance_minor, o.txn_id, \
          EXISTS (SELECT 1 FROM observation e WHERE e.txn_id = o.txn_id AND e.run_id <> o.run_id AND e.created_at < o.created_at), \
          coalesce(t.deleted_at IS NOT NULL OR t.merged_into IS NOT NULL OR t.status = 'void', 0) \
         FROM observation o JOIN import_run r ON r.id = o.run_id JOIN account a ON a.id = o.account_id \
         LEFT JOIN txn t ON t.id = o.txn_id \
         WHERE o.run_id = ?1 AND r.connector_id = ?2 ORDER BY a.name, o.posted_on DESC, o.ordinal DESC",
    )?;
    let rows = st.query_map(params![run, connector_id], |r| {
        let txn: Option<String> = r.get(5)?;
        let state = match (&txn, r.get::<_, bool>(6)?) {
            (None, _) => "held",
            (_, true) => "saved",
            _ => "new",
        };
        Ok(json!({
            "account": r.get::<_, String>(0)?, "on": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)?,
            "amount_minor": r.get::<_, i64>(3)?, "balance_minor": r.get::<_, Option<i64>>(4)?,
            "txn_id": txn, "state": state, "hidden": r.get::<_, bool>(7)?,
        }))
    })?;
    Ok(Some(rows.collect::<Result<_, _>>()?))
}

// ------------------------------------------------------------------ a read

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ReadAccount {
    pub ext_ref: String,
    pub kind: String,
    pub last4: Option<String>,
    pub name: String,
    /// The card network the bank's page shows ("visa", "rupay", ...).
    #[serde(default)]
    pub network: Option<String>,
    /// The bank itself said there is no payment in the period read.
    #[serde(default)]
    pub quiet: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ReadLine {
    pub ext_ref: String,
    pub posted_on: String,
    pub text: String,
    pub amount_minor: i64,
    pub balance_minor: Option<i64>,
    pub ordinal: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ReadBalance {
    pub ext_ref: String,
    pub as_of: String,
    pub amount_minor: i64,
}

/// Everything one fetch read, as the server staged it from the protocol lines.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Read {
    pub accounts: Vec<ReadAccount>,
    pub lines: Vec<ReadLine>,
    pub balances: Vec<ReadBalance>,
    /// What each card's page said (figures, last bill).
    #[serde(default)]
    pub cards: Vec<crate::card::ReadCard>,
    /// What could not be read, in words for the user.
    #[serde(default)]
    pub notes: Vec<String>,
}

fn day(s: &str) -> R<Date> {
    Date::parse(s).ok_or_else(|| rejected("the bank sent a date that is not YYYY-MM-DD"))
}

struct Found {
    id: String,
    is_new: bool,
    /// The opening balance was worked out from this very read.
    opening_set: bool,
}

/// The account an ext_ref is tied to, made on first sight. Its opening
/// balance is set so that opening + every line read = the bank's balance (for
/// a card: its settled part).
fn account_for(tx: &Transaction, connector_id: &str, a: &ReadAccount, read: &Read) -> R<Found> {
    let known: Option<String> = tx
        .query_row(
            "SELECT account_id FROM connector_account WHERE connector_id = ?1 AND ext_ref = ?2 AND deleted_at IS NULL",
            params![connector_id, a.ext_ref],
            |r| r.get(0),
        )
        .optional()?;
    // A card the bank only listed so far (no payment yet): its first payments
    // set the opening balance, as they do for a new account.
    let listed_only = match &known {
        Some(id) if is_read_card(&a.ext_ref) => tx.query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM txn WHERE account_id = ?1 AND deleted_at IS NULL)",
            [id],
            |r| r.get::<_, bool>(0),
        )?,
        _ => false,
    };
    if let Some(id) = &known
        && !(listed_only && read.lines.iter().any(|l| l.ext_ref == a.ext_ref))
    {
        return Ok(Found {
            id: id.clone(),
            is_new: false,
            opening_set: false,
        });
    }
    let kind: Kind = a
        .kind
        .parse()
        .map_err(|_| rejected("the bank sent an account kind Pennywise does not know"))?;
    let lines: Vec<&ReadLine> = read
        .lines
        .iter()
        .filter(|l| l.ext_ref == a.ext_ref)
        .collect();
    let balance = read.balances.iter().find(|b| b.ext_ref == a.ext_ref);
    // Spends the bank has not settled are in a card's total, but have no line
    // yet. They stay out of the opening: their lines come later, and a spend in
    // both would count twice.
    let unsettled = read
        .cards
        .iter()
        .find(|c| c.ext_ref == a.ext_ref)
        .and_then(|c| c.figures.unsettled)
        .unwrap_or(0);
    let balance = balance.map(|b| ReadBalance {
        amount_minor: b.amount_minor + unsettled,
        ..b.clone()
    });
    let sum: i64 = lines.iter().map(|l| l.amount_minor).sum();
    let oldest = lines.iter().map(|l| l.posted_on.as_str()).min();
    let (opening, opening_date) = match (oldest, balance) {
        (Some(d), Some(b)) => (
            b.amount_minor - sum,
            day(d)?.add_days(-1).map(|d| d.to_string()),
        ),
        (Some(d), None) => (0, day(d)?.add_days(-1).map(|d| d.to_string())),
        (None, Some(b)) => (b.amount_minor, Some(day(&b.as_of)?.to_string())),
        (None, None) => (0, None),
    };
    let opening_date = match opening_date {
        // A card's spend can settle days after its own day: leave room for it. (An older
        // statement of an Axis card moves the opening back itself, `rewind_opening`.)
        Some(d) if kind == Kind::CreditCard && !is_read_card(&a.ext_ref) => {
            let room = read
                .balances
                .iter()
                .find(|b| b.ext_ref == a.ext_ref)
                .and_then(|b| Date::parse(&b.as_of))
                .and_then(|b| b.add_days(-opening::UNSETTLED_DAYS - 1))
                .map(|b| b.to_string());
            room.filter(|r| *r < d).unwrap_or(d)
        }
        Some(d) => d,
        None => tx.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?,
    };
    if let Some(id) = known {
        tx.execute(
            &format!(
                "UPDATE account SET opening_minor = ?2, opening_date = ?3, updated_at = {NOW_SQL} WHERE id = ?1"
            ),
            params![id, opening, opening_date],
        )?;
        return Ok(Found {
            id,
            is_new: false,
            opening_set: true,
        });
    }
    let last4 = a
        .last4
        .clone()
        .filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()));
    let name: String = a.name.chars().take(60).collect();
    let bank = connector_bank(tx, connector_id)?.unwrap_or_default();
    let made = crate::ledger::account_create(
        tx,
        &crate::ledger::NewAccount {
            name: if name.trim().is_empty() {
                "Bank account".into()
            } else {
                name
            },
            kind,
            purpose: None,
            institution: Some(bank_name(&bank).into()),
            last4,
            opening: Some(crate::ledger::Amount::Minor { minor: opening }),
            opening_date,
            min_balance: None,
            card: None,
        },
    )?;
    let id = made["id"].as_str().unwrap_or_default().to_string();
    tx.execute(
        &format!(
            "INSERT INTO connector_account (id, connector_id, ext_ref, account_id, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, {NOW_SQL}, {NOW_SQL})"
        ),
        params![new_id(), connector_id, a.ext_ref, id],
    )?;
    Ok(Found {
        id,
        is_new: true,
        opening_set: true,
    })
}

/// A card whose payments come from the owner's own read of the card page
/// (`card-lines`), apart from the bank's fetch.
fn is_read_card(ext_ref: &str) -> bool {
    ext_ref.starts_with("axis:card:")
}

/// Payments from before the opening date came in (an older statement): move
/// the opening back before them, so that the balance after it stays the same.
fn rewind_opening(tx: &Transaction, account_id: &str) -> R<()> {
    let (opening, date): (i64, String) = tx.query_row(
        "SELECT opening_minor, opening_date FROM account WHERE id = ?1",
        [account_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let (sum, oldest): (i64, Option<String>) = tx.query_row(
        "SELECT coalesce(sum(amount_minor), 0), min(booked_on) FROM txn \
         WHERE account_id = ?1 AND status <> 'void' AND deleted_at IS NULL AND booked_on <= ?2",
        params![account_id, date],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if let Some(before) = oldest
        .map(|d| day(&d))
        .transpose()?
        .and_then(|d| d.add_days(-1))
    {
        tx.execute(
            &format!(
                "UPDATE account SET opening_minor = ?2, opening_date = ?3, updated_at = {NOW_SQL} WHERE id = ?1"
            ),
            params![account_id, opening - sum, before.to_string()],
        )?;
    }
    Ok(())
}

/// The hidden (void) bank lines from a day on: id, day, amount, text.
fn hidden_lines(
    tx: &Transaction,
    account_id: &str,
    from: Option<Date>,
) -> R<Vec<(String, String, i64, String)>> {
    let Some(from) = from else {
        return Ok(Vec::new());
    };
    let mut st = tx.prepare(
        "SELECT id, booked_on, amount_minor, text FROM txn WHERE account_id = ?1 AND origin = 'import' \
         AND status = 'void' AND deleted_at IS NULL AND booked_on >= ?2 ORDER BY id",
    )?;
    let rows = st.query_map(params![account_id, from.to_string()], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Keep the card network the bank showed, on new and known cards alike. A page
/// without one (or with one we have no mark for) leaves the saved one.
fn keep_network(tx: &Transaction, account_id: &str, a: &ReadAccount) -> R<()> {
    let Some(n) = a.network.as_deref().map(|n| n.trim().to_lowercase()) else {
        return Ok(());
    };
    if a.kind == "credit_card" && crate::ledger::NETWORKS.contains(&n.as_str()) {
        tx.execute(
            &format!(
                "UPDATE account SET network = ?2, updated_at = {NOW_SQL} \
                 WHERE id = ?1 AND network IS NOT ?2"
            ),
            params![account_id, n],
        )?;
    }
    Ok(())
}

/// `import.commit`: one fetch into the ledger.
pub fn import_commit(
    tx: &Transaction,
    connector_id: &str,
    started_at: &str,
    read: &Read,
) -> R<Value> {
    if connector_bank(tx, connector_id)?.is_none() {
        return Err(rejected("no such bank"));
    }
    for l in &read.lines {
        if !read.accounts.iter().any(|a| a.ext_ref == l.ext_ref) {
            return Err(rejected(
                "the bank sent a line for an account it did not name",
            ));
        }
        if l.amount_minor == 0 {
            return Err(rejected("the bank sent a line of zero"));
        }
        if l.text.chars().count() > 500 {
            return Err(rejected("the bank sent a line text that is too long"));
        }
    }

    let run_id = new_id();
    tx.execute(
        &format!(
            "INSERT INTO import_run (id, connector_id, started_at, lines, added, matched, held, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, 0, 0, 0, {NOW_SQL}, {NOW_SQL})"
        ),
        params![run_id, connector_id, started_at, read.lines.len() as i64],
    )?;

    let (mut added, mut matched, mut held) = (0i64, 0i64, 0i64);
    let mut skipped: Vec<String> = Vec::new();
    let mut per_account: BTreeMap<String, i64> = BTreeMap::new();
    // For the fetch log: what happened to each account's lines.
    let mut account_stats: Vec<Value> = Vec::new();
    for a in &read.accounts {
        let Found {
            id: account_id,
            is_new,
            opening_set,
        } = account_for(tx, connector_id, a, read)?;
        keep_network(tx, &account_id, a)?;
        let mut lines: Vec<&ReadLine> = read
            .lines
            .iter()
            .filter(|l| l.ext_ref == a.ext_ref)
            .collect();
        lines.sort_by(|x, y| {
            (x.posted_on.as_str(), x.ordinal).cmp(&(y.posted_on.as_str(), y.ordinal))
        });

        if lines.is_empty() && !is_new && !a.quiet {
            let has: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM txn WHERE account_id = ?1 AND origin = 'import' AND deleted_at IS NULL)",
                [&account_id],
                |r| r.get(0),
            )?;
            if has {
                // A page that came up blank. The other accounts still count.
                if read.lines.is_empty() {
                    return Err(rejected(format!(
                        "{} showed no lines at all, though it has payments; nothing was saved. Fetch again.",
                        a.name
                    )));
                }
                skipped.push(a.name.clone());
                account_stats.push(json!({ "name": a.name, "read": 0, "new": 0, "already_saved": 0, "held": 0, "skipped": true }));
                continue;
            }
        }

        let parsed: Vec<Line> = lines
            .iter()
            .map(|l| {
                Ok(Line {
                    day: day(&l.posted_on)?,
                    amount_minor: l.amount_minor,
                    text: l.text.clone(),
                    balance: l.balance_minor,
                })
            })
            .collect::<R<_>>()?;
        let from = parsed.iter().map(|l| l.day).min();
        let mut existing = Vec::new();
        if let Some(from) = from {
            let mut st = tx.prepare(
                "SELECT id, booked_on, amount_minor, text, \
                 (SELECT group_concat(balance_minor) FROM observation o WHERE o.txn_id = txn.id \
                  AND o.deleted_at IS NULL) FROM txn WHERE account_id = ?1 AND origin = 'import' \
                 AND status <> 'void' AND deleted_at IS NULL AND booked_on >= ?2",
            )?;
            let rows = st.query_map(params![account_id, from.to_string()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })?;
            for row in rows {
                let (id, d, amount_minor, text, balances) = row?;
                existing.push(Existing {
                    id,
                    day: day(&d)?,
                    amount_minor,
                    text,
                    balances: balances
                        .unwrap_or_default()
                        .split(',')
                        .filter_map(|b| b.parse().ok())
                        .collect(),
                });
            }
        }

        let mut fresh: Vec<opening::Moved> = Vec::new();
        let (mut a_new, mut a_linked, mut a_held) = (0i64, 0i64, 0i64);
        let mut hidden = hidden_lines(tx, &account_id, from)?;
        for (l, decision) in lines.iter().zip(matcher::plan(&existing, &parsed)) {
            // A line the user (or the twin pass) hid stays hidden when a read
            // that overlaps brings it again.
            let decision = match decision {
                Decision::New => match hidden.iter().position(|(_, d, amt, t)| {
                    (d.as_str(), *amt, t.as_str())
                        == (l.posted_on.as_str(), l.amount_minor, l.text.as_str())
                }) {
                    Some(i) => Decision::Link(hidden.swap_remove(i).0),
                    None => Decision::New,
                },
                other => other,
            };
            let (txn_id, held_ids) = match decision {
                Decision::Link(id) => {
                    matched += 1;
                    a_linked += 1;
                    (Some(id), None)
                }
                Decision::New => {
                    added += 1;
                    a_new += 1;
                    *per_account.entry(a.name.clone()).or_default() += 1;
                    let id = new_id();
                    tx.execute(
                        &format!(
                            "INSERT INTO txn (id, account_id, booked_on, amount_minor, status, text, origin, created_at, updated_at) \
                             VALUES (?1, ?2, ?3, ?4, 'settled', ?5, 'import', {NOW_SQL}, {NOW_SQL})"
                        ),
                        params![id, account_id, l.posted_on, l.amount_minor, l.text],
                    )?;
                    fresh.push(opening::Moved {
                        txn_id: id.clone(),
                        booked_on: l.posted_on.clone(),
                        amount_minor: l.amount_minor,
                    });
                    (Some(id), None)
                }
                Decision::Hold(ids) => {
                    held += 1;
                    a_held += 1;
                    (None, Some(serde_json::to_string(&ids).unwrap_or_default()))
                }
            };
            tx.execute(
                &format!(
                    "INSERT INTO observation (id, run_id, account_id, posted_on, amount_minor, text, balance_minor, \
                     ordinal, txn_id, held_ids, created_at, updated_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, {NOW_SQL}, {NOW_SQL})"
                ),
                params![
                    new_id(),
                    run_id,
                    account_id,
                    l.posted_on,
                    l.amount_minor,
                    l.text,
                    l.balance_minor,
                    l.ordinal,
                    txn_id,
                    held_ids
                ],
            )?;
        }

        account_stats.push(json!({
            "name": a.name, "read": lines.len(), "new": a_new, "already_saved": a_linked, "held": a_held,
            "from": lines.first().map(|l| l.posted_on.clone()), "to": lines.last().map(|l| l.posted_on.clone()),
        }));
        if is_read_card(&a.ext_ref) && !lines.is_empty() {
            // The payments the rewind takes are in the new opening: no second move.
            let was: String = tx.query_row(
                "SELECT opening_date FROM account WHERE id = ?1",
                [&account_id],
                |r| r.get(0),
            )?;
            rewind_opening(tx, &account_id)?;
            fresh.retain(|m| m.booked_on > was);
        }
        // The opening came from an earlier read, not from this one.
        let mut older_figure = !opening_set && opening::has_figure(tx, &account_id)?;
        if let Some(b) = read.balances.iter().find(|b| b.ext_ref == a.ext_ref) {
            // For the fetch log: the figures themselves, and the balance of the fetch before.
            let was: Option<i64> = tx
                .query_row(
                    "SELECT amount_minor FROM balance_reading WHERE account_id = ?1 AND source = 'import' \
                     AND deleted_at IS NULL ORDER BY created_at DESC LIMIT 1",
                    [&account_id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(s) = account_stats.last_mut() {
                s["balance"] =
                    json!({ "as_of": b.as_of, "amount_minor": b.amount_minor, "was_minor": was });
                s["card"] = json!(read.cards.iter().find(|c| c.ext_ref == a.ext_ref));
            }
            tx.execute(
                &format!(
                    "INSERT INTO balance_reading (id, account_id, as_of, amount_minor, source, created_at, updated_at) \
                     VALUES (?1, ?2, ?3, ?4, 'import', {NOW_SQL}, {NOW_SQL})"
                ),
                params![new_id(), account_id, day(&b.as_of)?.to_string(), b.amount_minor],
            )?;
            if let Some(c) = read.cards.iter().find(|c| c.ext_ref == a.ext_ref) {
                // The opening was just worked out from all payments, these too.
                if crate::card::keep_read(tx, &account_id, is_new, started_at, &b.as_of, c)? {
                    older_figure = false;
                }
            }
        }
        // After the figures of this read: they help to tell which payments the
        // opening already holds.
        if older_figure {
            opening::hold(tx, &account_id, &fresh, true)?;
        }
    }

    tx.execute(
        &format!("UPDATE import_run SET added = ?2, matched = ?3, held = ?4, updated_at = {NOW_SQL} WHERE id = ?1"),
        params![run_id, added, matched, held],
    )?;
    if !read.notes.is_empty() {
        tx.execute(
            "UPDATE import_run SET notes = ?2 WHERE id = ?1",
            params![run_id, json!(read.notes).to_string()],
        )?;
    }
    crate::payee::scan(tx)?;
    // A bank line an older version saved twice: hide the proven copy first, so
    // that it is not left beside its own transfer.
    let copies = crate::refund::merge_proven(tx)?;
    // New payments may be transfers: link the sure ones, suggest the rest.
    let transfers = crate::transfer::scan(tx)?;
    let refunds = crate::refund::scan(tx)?;
    let bills = crate::bill::scan(tx)?;
    Ok(
        json!({ "run_id": run_id, "lines": read.lines.len(), "added": added, "matched": matched, "held": held, "skipped": skipped,
                "accounts": account_stats,
                "copies": copies, "transfers": transfers, "refunds": refunds, "bills": bills }),
    )
}

/// Run `import.commit` through the command bus. `meta.args` should be small
/// (the connector and run ids); the lines themselves are history rows.
pub fn commit(
    db: &mut Db,
    meta: &CmdMeta,
    connector_id: &str,
    started_at: &str,
    read: &Read,
) -> Result<Outcome, CmdError> {
    command::execute(db, meta, |tx| {
        import_commit(tx, connector_id, started_at, read)
    })
}

/// `import.commit` for payments copied from Pennywise 1 (`legacy-lines`). The
/// same matcher runs, so a payment the ledger already has is linked and never
/// added twice. Copied payments can be older than an account's opening date:
/// the opening moves back before them, so the balance after it stays the same.
pub fn legacy_commit(
    db: &mut Db,
    meta: &CmdMeta,
    connector_id: &str,
    started_at: &str,
    read: &Read,
) -> Result<Outcome, CmdError> {
    command::execute(db, meta, |tx| {
        let out = import_commit(tx, connector_id, started_at, read)?;
        for a in &read.accounts {
            if !read.lines.iter().any(|l| l.ext_ref == a.ext_ref) {
                continue;
            }
            let id: Option<String> = tx
                .query_row(
                    "SELECT account_id FROM connector_account WHERE connector_id = ?1 AND ext_ref = ?2 AND deleted_at IS NULL",
                    params![connector_id, a.ext_ref],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(id) = id {
                rewind_opening(tx, &id)?;
            }
        }
        Ok(out)
    })
}

// ------------------------------------------------------------------ views

#[derive(Debug, Serialize)]
pub struct ConnectorView {
    pub id: String,
    pub bank: String,
    pub label: String,
    pub has_login: bool,
    /// A user id and password are saved (for an optional-login bank, has_login is always true).
    pub login_saved: bool,
    pub accounts: Vec<Value>,
    pub last_run: Option<Value>,
    pub held: i64,
}

pub fn connectors(main: &Connection, blobs: &Connection) -> crate::Result<Vec<ConnectorView>> {
    let mut st = main.prepare(
        "SELECT id, bank, label FROM connector WHERE deleted_at IS NULL ORDER BY created_at",
    )?;
    let rows: Vec<(String, String, String)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    for (id, bank, label) in rows {
        let mut st = main.prepare(
            "SELECT ca.ext_ref, a.id, a.name, (SELECT max(t.booked_on) FROM txn t WHERE t.account_id = a.id \
               AND t.origin = 'import' AND t.status <> 'void' AND t.deleted_at IS NULL), \
               (SELECT min(t.booked_on) FROM txn t WHERE t.account_id = a.id \
               AND t.origin = 'import' AND t.status <> 'void' AND t.deleted_at IS NULL), \
               (SELECT o.balance_minor = o.amount_minor FROM observation o JOIN txn t ON t.id = o.txn_id \
                WHERE o.account_id = a.id AND o.deleted_at IS NULL AND o.balance_minor IS NOT NULL \
                AND t.status <> 'void' AND t.deleted_at IS NULL \
                ORDER BY o.posted_on, o.run_id DESC, o.ordinal LIMIT 1) \
             FROM connector_account ca JOIN account a ON a.id = ca.account_id \
             WHERE ca.connector_id = ?1 AND ca.deleted_at IS NULL ORDER BY a.sort",
        )?;
        let accounts = st
            .query_map([&id], |r| {
                Ok(json!({ "ext_ref": r.get::<_, String>(0)?, "account_id": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?,
                    "last_on": r.get::<_, Option<String>>(3)?, "first_on": r.get::<_, Option<String>>(4)?,
                    // The first balance is the first payment: nothing came before it.
                    "from_start": r.get::<_, Option<bool>>(5)?.unwrap_or(false) }))
            })?
            .collect::<Result<_, _>>()?;
        let last_run = main
            .query_row(
                "SELECT started_at, lines, added, matched, held, notes FROM import_run \
                 WHERE connector_id = ?1 AND deleted_at IS NULL ORDER BY started_at DESC LIMIT 1",
                [&id],
                |r| {
                    Ok(json!({ "at": r.get::<_, String>(0)?, "lines": r.get::<_, i64>(1)?,
                        "added": r.get::<_, i64>(2)?, "matched": r.get::<_, i64>(3)?, "held": r.get::<_, i64>(4)?,
                        "notes": r.get::<_, Option<String>>(5)?.and_then(|n| serde_json::from_str::<Value>(&n).ok()) }))
                },
            )
            .optional()?;
        let held: i64 = main.query_row(
            "SELECT count(*) FROM observation o JOIN connector_account ca ON ca.account_id = o.account_id \
             WHERE ca.connector_id = ?1 AND ca.deleted_at IS NULL AND o.txn_id IS NULL AND o.deleted_at IS NULL",
            [&id],
            |r| r.get(0),
        )?;
        // A QR bank (and INDmoney) needs no saved login: it can always fetch.
        let login_saved = secret(blobs, &id)?.is_some_and(|v| v.get("username").is_some());
        let has_login = !needs_login(&bank) || login_saved;
        out.push(ConnectorView {
            id,
            bank,
            label,
            has_login,
            login_saved,
            accounts,
            last_run,
            held,
        });
    }
    Ok(out)
}
