//! The derive engine: keeps the `d_*` tables equal to a recompute from the facts
//! (`docs/DATA-MODEL.md` Part 4). It runs inside every command transaction (see
//! `command::execute`), so a reader never sees facts and totals that disagree.
//!
//! What each flow adds to income or expense comes from `pennywise_core::flow`; SQL
//! here only sums the per-line numbers that Rust computed.

use crate::Result;
use crate::command::CmdError;
use pennywise_core::calendar::Date;
use pennywise_core::flow::Flow;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::collections::{BTreeSet, HashMap};

/// Changes to these tables can alter every line, so they rebuild everything.
const REBUILD_ALL: &[&str] = &[
    "category",
    "payee",
    "payee_key",
    "income_source",
    "setting",
    "custom_rule",
];

struct Cat {
    name: String,
    flow: Option<Flow>,
    nature: Option<String>,
    fixity: Option<String>,
    group: String,
}

struct Ctx {
    cats: HashMap<String, Cat>,
    /// Category id by key, for the categories a transfer gets by default.
    keys: HashMap<String, String>,
    /// Payee key -> (live payee id, the user's category rule for it, its name).
    payees: HashMap<String, (String, Option<String>, String)>,
    fy_start: u8,
    /// Use the local model's guess when nothing else gives a category
    /// (setting `guess.auto`, on unless set to false).
    guess_auto: bool,
    /// The user's custom rules, enabled ones in their order.
    rules: Vec<(String, pennywise_core::rule::Rule)>,
    income_sources: std::collections::HashSet<String>,
    /// False in a vault older than migration 27 (a test makes one).
    has_rules_table: bool,
}

/// The category a linked transfer shows when the user set none.
fn transfer_category(kind: &str) -> &'static str {
    match kind {
        "card_bill" => "transfer.card_bill",
        "upi_lite" => "transfer.wallet",
        _ => "transfer.own",
    }
}

fn load_ctx(conn: &Connection) -> Result<Ctx> {
    let mut st = conn.prepare(
        "SELECT id, name, flow_default, nature, fixity, report_group FROM category \
         WHERE deleted_at IS NULL",
    )?;
    let cats = st
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Cat {
                    name: r.get(1)?,
                    flow: r.get::<_, String>(2)?.parse().ok(),
                    nature: r.get(3)?,
                    fixity: r.get(4)?,
                    group: r.get(5)?,
                },
            ))
        })?
        .collect::<std::result::Result<HashMap<_, _>, _>>()?;
    let mut st =
        conn.prepare("SELECT key, id FROM category WHERE deleted_at IS NULL AND key IS NOT NULL")?;
    let keys = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<std::result::Result<HashMap<_, _>, _>>()?;
    let mut st = conn.prepare(
        "SELECT k.key, coalesce(m.id, p.id), CASE WHEN m.id IS NULL THEN p.category_id ELSE m.category_id END, \
         coalesce(m.name, p.name) \
         FROM payee_key k JOIN payee p ON p.id = k.payee_id \
         LEFT JOIN payee m ON m.id = p.merged_into AND m.deleted_at IS NULL \
         WHERE k.deleted_at IS NULL AND p.deleted_at IS NULL",
    )?;
    let payees = st
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                ),
            ))
        })?
        .collect::<std::result::Result<HashMap<_, _>, _>>()?;
    let has_rules: bool = conn.query_row(
        "SELECT count(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'custom_rule'",
        [],
        |r| r.get(0),
    )?;
    Ok(Ctx {
        cats,
        keys,
        payees,
        fy_start: fy_start_month(conn)?,
        has_rules_table: has_rules,
        rules: if has_rules {
            crate::rule::load(conn)?
        } else {
            Vec::new()
        },
        income_sources: conn
            .prepare("SELECT id FROM income_source WHERE deleted_at IS NULL")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<_, _>>()?,
        guess_auto: conn
            .query_row(
                "SELECT value FROM setting WHERE key = 'guess.auto' AND deleted_at IS NULL",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .is_none_or(|v| v.trim() != "false"),
    })
}

/// The `fy_start_month` setting (1-12), April by default (R4).
pub fn fy_start_month(conn: &Connection) -> Result<u8> {
    let v: Option<String> = conn
        .query_row(
            "SELECT value FROM setting WHERE key = 'fy_start_month' AND deleted_at IS NULL",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(v.and_then(|s| s.parse::<u8>().ok())
        .filter(|m| (1..=12).contains(m))
        .unwrap_or(4))
}

/// Update derived rows for what the current command changed (history after `before`).
pub fn apply(tx: &Transaction, before: i64) -> std::result::Result<(), CmdError> {
    match follow(tx, before)? {
        // A pick, or its undo, also files the payee's payments that have no category.
        Followed::All => {
            crate::guess::from_past(tx, None)?;
        }
        Followed::Txns(ids) => {
            // Without a new pick, only the payments that changed can take one.
            let only = (!crate::guess::picks_changed(tx, before)?).then_some(&ids);
            crate::guess::from_past(tx, only)?;
        }
        Followed::None => {}
    }
    Ok(())
}

/// What was worked out again.
enum Followed {
    None,
    All,
    Txns(BTreeSet<String>),
}

/// Work out again what this change touched.
fn follow(tx: &Transaction, before: i64) -> std::result::Result<Followed, CmdError> {
    let mut st = tx.prepare("SELECT DISTINCT tbl, row_key FROM history WHERE seq > ?1")?;
    let touched = st
        .query_map([before], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    drop(st);
    let ledger: bool = tx.query_row(
        "SELECT count(*) > 0 FROM sqlite_schema WHERE type = 'table' AND name = 'd_txn'",
        [],
        |r| r.get(0),
    )?;
    if touched.is_empty() || !ledger {
        return Ok(Followed::None); // nothing changed, or a vault not yet migrated to the ledger
    }
    // The row copies of a bill's items and a split's picks follow every change (an undo too).
    for (tbl, key) in &touched {
        let first = serde_json::from_str::<serde_json::Value>(key)
            .ok()
            .and_then(|k| k.get(0).and_then(|v| v.as_str()).map(str::to_string));
        match (tbl.as_str(), first) {
            ("bill", Some(id)) => crate::items::project(tx, &id)?,
            ("split", Some(id)) => crate::items::project_split(tx, &id)?,
            _ => {}
        }
    }
    if touched
        .iter()
        .any(|(t, _)| REBUILD_ALL.contains(&t.as_str()))
    {
        rebuild_all(tx)?;
        return Ok(Followed::All);
    }
    let mut txns = BTreeSet::new();
    let mut accounts = BTreeSet::new();
    for (tbl, key) in touched {
        let key: serde_json::Value = serde_json::from_str(&key)?;
        let Some(first) = key.get(0).and_then(|v| v.as_str()).map(str::to_string) else {
            continue;
        };
        match tbl.as_str() {
            "txn" | "txn_user" => {
                // A purchase's category is its linked refunds' category too.
                txns.extend(refunds_of(tx, &first)?);
                txns.insert(first);
            }
            "bill" => {
                // The payment it is linked to now, and those it was linked to
                // before this change: its category is theirs (bill_category).
                let mut st = tx.prepare_cached(
                    "SELECT txn_id FROM bill WHERE id = ?1 AND txn_id IS NOT NULL \
                     UNION SELECT json_extract(old, '$.txn_id') FROM history \
                     WHERE seq > ?2 AND tbl = 'bill' AND json_extract(row_key, '$[0]') = ?1 \
                     AND json_extract(old, '$.txn_id') IS NOT NULL",
                )?;
                let linked = st
                    .query_map(params![first, before], |r| r.get::<_, String>(0))?
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                for t in linked {
                    txns.extend(refunds_of(tx, &t)?);
                    txns.insert(t);
                }
            }
            "refund_link" => {
                let mut st = tx.prepare_cached(
                    "SELECT purchase_txn_id, refund_txn_id FROM refund_link WHERE id = ?1",
                )?;
                let pair: Option<(String, Option<String>)> = st
                    .query_row([&first], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?;
                if let Some((p, r)) = pair {
                    txns.insert(p);
                    txns.extend(r);
                }
            }
            "txn_alloc" => {
                let t: Option<String> = tx
                    .query_row(
                        "SELECT txn_id FROM txn_alloc WHERE id = ?1",
                        [&first],
                        |r| r.get(0),
                    )
                    .optional()?;
                // Money back on it is spread like its purchase.
                if let Some(t) = &t {
                    txns.extend(refunds_of(tx, t)?);
                }
                txns.extend(t);
            }
            "transfer_link" => {
                let mut st = tx.prepare_cached(
                    "SELECT out_txn_id, in_txn_id FROM transfer_link WHERE id = ?1",
                )?;
                let pair: Option<(String, Option<String>)> = st
                    .query_row([&first], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?;
                if let Some((o, i)) = pair {
                    txns.insert(o);
                    txns.extend(i);
                }
            }
            "account" | "card_terms" => {
                accounts.insert(first);
            }
            "balance_reading" => {
                let a: Option<String> = tx
                    .query_row(
                        "SELECT account_id FROM balance_reading WHERE id = ?1",
                        [&first],
                        |r| r.get(0),
                    )
                    .optional()?;
                accounts.extend(a);
            }
            _ => {}
        }
    }
    let ctx = load_ctx(tx)?;
    let mut months = BTreeSet::new();
    for id in &txns {
        rebuild_txn(tx, &ctx, id, &mut months, &mut accounts)?;
    }
    for m in &months {
        refresh_month(tx, m)?;
    }
    for a in &accounts {
        refresh_balance(tx, a)?;
    }
    Ok(if txns.is_empty() {
        Followed::None
    } else {
        Followed::Txns(txns)
    })
}

/// A purchase's linked refunds.
fn refunds_of(tx: &Transaction, purchase: &str) -> Result<Vec<String>> {
    let mut st = tx.prepare_cached(
        "SELECT refund_txn_id FROM refund_link WHERE purchase_txn_id = ?1 \
         AND state = 'linked' AND deleted_at IS NULL",
    )?;
    let rows = st.query_map([purchase], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

/// The category the payment's linked receipt gives: worked out from the
/// receipt each time, never stored, so a link, an unlink, an edit or an undo
/// of any of them always shows at once and nothing can be forgotten.
pub(crate) fn bill_category(tx: &Connection, txn_id: &str) -> Result<Option<String>> {
    let details: Vec<String> = tx
        .prepare_cached(
            "SELECT details FROM bill WHERE txn_id = ?1 AND link_state = 'linked' AND state IN ('read', 'reading') \
             AND deleted_at IS NULL AND details IS NOT NULL ORDER BY created_at, id",
        )?
        .query_map([txn_id], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    for d in details {
        let Ok(d) = serde_json::from_str::<serde_json::Value>(&d) else {
            continue;
        };
        if let Some((id, ..)) = category_named(tx, txn_id, &d)? {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// A bill with items in several categories: how much of the payment each one has,
/// largest first (they add up to `amount`). Charges, taxes and discounts are spread
/// over the items by price, and an item without a category goes with the bill's.
/// Empty: one category for all. A meal is one category, whatever is on the plate.
fn bill_parts(tx: &Connection, txn_id: &str, amount: i64) -> Result<Vec<(String, i64)>> {
    let details: Vec<String> = tx
        .prepare_cached(
            "SELECT details FROM bill WHERE txn_id = ?1 AND link_state = 'linked' AND state IN ('read', 'reading') \
             AND deleted_at IS NULL AND details IS NOT NULL ORDER BY created_at, id",
        )?
        .query_map([txn_id], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    for d in details {
        let Ok(d) = serde_json::from_str::<serde_json::Value>(&d) else {
            continue;
        };
        // The bill that gives the payment its category gives the parts too.
        let Some((main, ..)) = category_named(tx, txn_id, &d)? else {
            continue;
        };
        let s = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").trim().to_string();
        let (whole, sub) = (
            s(&d["category"], "category"),
            s(&d["category"], "subcategory"),
        );
        if whole.eq_ignore_ascii_case("food out")
            && ["breakfast", "brunch", "lunch", "dinner"]
                .contains(&sub.to_ascii_lowercase().as_str())
        {
            return Ok(Vec::new());
        }
        let rest = crate::guess::resolve(tx, txn_id, &whole, &sub)?.unwrap_or(main);
        let mut sums: Vec<(String, i64)> = Vec::new();
        for i in d["items"].as_array().into_iter().flatten() {
            let paise = (i["amount"].as_f64().unwrap_or(0.0) * 100.0).round() as i64;
            if paise <= 0 || pennywise_core::bill::is_summary_line(&s(i, "description")) {
                continue;
            }
            let own = crate::guess::resolve(
                tx,
                txn_id,
                &s(&i["category"], "category"),
                &s(&i["category"], "subcategory"),
            )?;
            let c = own.unwrap_or_else(|| rest.clone());
            match sums.iter_mut().find(|(k, _)| *k == c) {
                Some((_, v)) => *v += paise,
                None => sums.push((c, paise)),
            }
        }
        let parts = spread(sums, amount);
        // One category: the payment's own way to a category says the same.
        return Ok(if parts.len() < 2 { Vec::new() } else { parts });
    }
    Ok(Vec::new())
}

/// `amount` over these categories, each by its size and its sign.
fn spread(mut sums: Vec<(String, i64)>, amount: i64) -> Vec<(String, i64)> {
    let total: i128 = sums.iter().map(|(_, v)| i128::from(*v)).sum();
    if total == 0 {
        return Vec::new();
    }
    for (_, v) in &mut sums {
        *v = (i128::from(amount) * i128::from(*v) / total) as i64;
    }
    sums.sort_by_key(|(_, v)| std::cmp::Reverse(v.abs()));
    sums.retain(|(_, v)| *v != 0);
    if sums.is_empty() {
        return sums;
    }
    // The paise lost in the division go to the largest part.
    sums[0].1 += amount - sums.iter().map(|(_, v)| v).sum::<i64>();
    sums
}

/// `amount` over the categories that the user split this payment into. Empty when a part is no
/// plain spending (a friend's share). A part with no category takes `main`, the payment's own.
fn hand_parts(
    tx: &Connection,
    txn_id: &str,
    amount: i64,
    main: Option<&str>,
) -> Result<Vec<(String, i64)>> {
    let lines: Vec<(Option<String>, bool, i64)> = tx
        .prepare_cached(
            "SELECT category_id, coalesce(flow, 'expense') <> 'expense', amount_minor FROM txn_alloc \
             WHERE txn_id = ?1 AND deleted_at IS NULL ORDER BY line_no",
        )?
        .query_map([txn_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let mut sums: Vec<(String, i64)> = Vec::new();
    for (category, flow, part) in lines {
        let Some(c) = category
            .or_else(|| main.map(String::from))
            .filter(|_| !flow)
        else {
            return Ok(Vec::new());
        };
        match sums.iter_mut().find(|(k, _)| *k == c) {
            Some((_, v)) => *v += part,
            None => sums.push((c, part)),
        }
    }
    Ok(spread(sums, amount))
}

/// The category these bill details give a payment: (id, name, subcategory name).
pub(crate) fn category_named(
    tx: &Connection,
    txn_id: &str,
    d: &serde_json::Value,
) -> Result<Option<(String, String, String)>> {
    let s = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let items: Vec<pennywise_core::bill::ItemCategory> = d["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| pennywise_core::bill::ItemCategory {
            description: s(i, "description"),
            amount: i["amount"].as_f64().unwrap_or(0.0),
            category: s(&i["category"], "category"),
            subcategory: s(&i["category"], "subcategory"),
        })
        .collect();
    let (mut cat, sub) = (
        s(&d["category"], "category"),
        s(&d["category"], "subcategory"),
    );
    // A salary slip says what the money is, though it names no category: it beats a rule on the payee.
    if cat.is_empty() && d["kind"].as_str() == Some("salary") {
        cat = "Salary".into();
    }
    for (c, s) in pennywise_core::bill::category_order(&items, Some((&cat, &sub))) {
        // A name this vault does not have: the next one may be known.
        if let Some(id) = crate::guess::resolve(tx, txn_id, &c, &s)? {
            return Ok(Some((id, c, s)));
        }
    }
    Ok(None)
}

/// Recompute the derived rows of these payments (for changes made outside a
/// command, such as the local model's guesses).
pub fn refresh_txns(conn: &Connection, ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let tx = crate::db::write_tx(conn)?;
    refresh_txns_in(&tx, ids)?;
    tx.commit()?;
    Ok(())
}

/// `refresh_txns` inside a transaction that is already open.
pub(crate) fn refresh_txns_in(tx: &Transaction, ids: &[String]) -> Result<()> {
    let ctx = load_ctx(tx)?;
    let mut months = BTreeSet::new();
    let mut accounts = BTreeSet::new();
    for id in ids {
        rebuild_txn(tx, &ctx, id, &mut months, &mut accounts)?;
    }
    for m in &months {
        refresh_month(tx, m)?;
    }
    for a in &accounts {
        refresh_balance(tx, a)?;
    }
    Ok(())
}

/// Delete and recompute every derived row.
pub fn rebuild_all(tx: &Transaction) -> Result<()> {
    tx.execute_batch(
        "DELETE FROM d_txn; DELETE FROM d_month; DELETE FROM d_month_category; DELETE FROM d_balance;",
    )?;
    let ctx = load_ctx(tx)?;
    if ctx.has_rules_table {
        tx.execute_batch("DELETE FROM d_rule_hit")?;
    }
    let ids: Vec<String> = {
        let mut st = tx.prepare("SELECT id FROM txn ORDER BY id")?;
        st.query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?
    };
    let mut months = BTreeSet::new();
    let mut accounts = BTreeSet::new();
    for id in &ids {
        rebuild_txn(tx, &ctx, id, &mut months, &mut accounts)?;
    }
    let all: Vec<String> = {
        let mut st = tx.prepare("SELECT id FROM account")?;
        st.query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?
    };
    accounts.extend(all);
    for m in &months {
        refresh_month(tx, m)?;
    }
    for a in &accounts {
        refresh_balance(tx, a)?;
    }
    Ok(())
}

struct Line {
    line_no: i64,
    amount: i64,
    category: Option<String>,
    flow: Option<Flow>,
    income_source: Option<String>,
    note: Option<String>,
}

/// The bank's facts of a payment that a rule looks at.
struct Bank<'a> {
    account: &'a str,
    amount: i64,
    text: &'a str,
    rail: &'a str,
    booked: &'a str,
    note: &'a str,
    /// The payee the user picked for this payment.
    payee: Option<&'a str>,
}

/// What the user's rules do to this payment, and the rule that decides.
fn rule_for(
    tx: &Transaction,
    ctx: &Ctx,
    id: &str,
    b: &Bank,
) -> Result<Option<(String, pennywise_core::rule::Act)>> {
    if ctx.rules.is_empty() {
        return Ok(None);
    }
    let on_name = |(_, r): &(String, pennywise_core::rule::Rule)| !r.cond.payee_contains.is_empty();
    let by_name = ctx.rules.iter().any(on_name);
    let bank: String = if by_name || ctx.rules.iter().any(|(_, r)| r.cond.no_note) {
        tx.prepare_cached("SELECT coalesce(institution, name) FROM account WHERE id = ?1")?
            .query_row([b.account], |r| r.get(0))?
    } else {
        String::new()
    };
    let names = if by_name {
        let named = pennywise_core::payee::parse(b.text)
            .and_then(|p| ctx.payees.get(&p.key))
            .map(|(_, _, name)| name.as_str());
        let picked: Option<String> = match b.payee {
            Some(p) => tx
                .prepare_cached("SELECT name FROM payee WHERE id = ?1")?
                .query_row([p], |r| r.get(0))
                .optional()?,
            None => None,
        };
        crate::rule::names(&bank, b.text, &[picked.as_deref(), named])
    } else {
        String::new()
    };
    // When the payment was first saved, read only when a rule cares ("from now on").
    let added_at: String = if ctx.rules.iter().any(|(_, r)| r.cond.added_after.is_some()) {
        tx.query_row("SELECT created_at FROM txn WHERE id = ?1", [id], |r| {
            r.get(0)
        })?
    } else {
        String::new()
    };
    let facts = pennywise_core::rule::Facts {
        account_id: b.account,
        bank: pennywise_core::display::bank_code(&bank),
        amount_minor: b.amount,
        text: b.text,
        payee: &names,
        rail: b.rail,
        date: b.booked,
        added_at: &added_at,
        note: b.note,
    };
    Ok(
        pennywise_core::rule::decide(ctx.rules.iter().map(|(_, r)| r), &facts)
            .map(|(i, act)| (ctx.rules[i].0.clone(), act)),
    )
}

/// The category that the user's own rule gives to a purchase, for the money back on it.
fn purchase_rule(tx: &Transaction, ctx: &Ctx, id: &str) -> Result<Option<String>> {
    type Row = (
        String,
        i64,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
    );
    let row: Option<Row> = tx
        .prepare_cached(
            "SELECT t.account_id, t.amount_minor, t.text, t.rail, t.booked_on, u.note, u.payee_id \
             FROM txn t LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL WHERE t.id = ?1",
        )?
        .query_row([id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
        })
        .optional()?;
    let Some((account, amount, text, rail, booked, note, payee)) = row else {
        return Ok(None);
    };
    let b = Bank {
        account: &account,
        amount,
        text: &text,
        rail: &rail,
        booked: &booked,
        note: note.as_deref().unwrap_or(""),
        payee: payee.as_deref(),
    };
    Ok(rule_for(tx, ctx, id, &b)?.and_then(|(_, a)| a.category_id))
}

/// Recompute `d_txn` for one txn. Months and accounts it touched (before and
/// after) are added to the sets.
fn rebuild_txn(
    tx: &Transaction,
    ctx: &Ctx,
    id: &str,
    months: &mut BTreeSet<String>,
    accounts: &mut BTreeSet<String>,
) -> Result<()> {
    {
        let mut st =
            tx.prepare_cached("SELECT DISTINCT month, account_id FROM d_txn WHERE txn_id = ?1")?;
        let old = st
            .query_map([id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for (m, a) in old {
            months.insert(m);
            accounts.insert(a);
        }
    }
    tx.execute("DELETE FROM d_txn WHERE txn_id = ?1", [id])?;
    if ctx.has_rules_table {
        tx.execute("DELETE FROM d_rule_hit WHERE txn_id = ?1", [id])?;
    }

    type Facts = (
        String,
        String,
        i64,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        bool,
    );
    let row: Option<Facts> = tx
        .prepare_cached(
            "SELECT t.account_id, t.booked_on, t.amount_minor, t.rail, t.text, t.origin, \
             u.category_id, u.flow, u.payee_id, u.income_source_id, u.note, \
             u.reviewed_at IS NOT NULL \
             FROM txn t LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
             WHERE t.id = ?1 AND t.deleted_at IS NULL AND t.merged_into IS NULL \
             AND t.status IN ('settled', 'pending')",
        )?
        .query_row([id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
                r.get(10)?,
                r.get::<_, Option<bool>>(11)?.unwrap_or(false),
            ))
        })
        .optional()?;
    let Some((
        account,
        booked,
        amount,
        rail,
        text,
        origin,
        ucat,
        uflow,
        payee,
        usource,
        note,
        reviewed,
    )) = row
    else {
        return Ok(()); // not counted (removed, merged, void, ...)
    };
    let Some(date) = Date::parse(&booked) else {
        return Ok(());
    };
    let month = date.month_of().to_string();

    let mut lines: Vec<Line> = tx
        .prepare_cached(
            "SELECT line_no, amount_minor, category_id, flow, income_source_id, note FROM txn_alloc \
             WHERE txn_id = ?1 AND deleted_at IS NULL ORDER BY line_no",
        )?
        .query_map([id], |r| {
            Ok(Line {
                line_no: r.get(0)?,
                amount: r.get(1)?,
                category: r.get(2)?,
                flow: r.get::<_, Option<String>>(3)?.and_then(|s| s.parse().ok()),
                income_source: r.get(4)?,
                note: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let split = !lines.is_empty();
    // The lines come from a bill: "bill", or "refund" for money back on such a purchase.
    let mut parts_from: Option<&str> = None;
    if !split {
        lines.push(Line {
            line_no: 0,
            amount,
            category: ucat.clone(),
            flow: uflow.as_deref().and_then(|s| s.parse().ok()),
            income_source: usource.clone(),
            note: None,
        });
    }

    // A linked transfer: every line only moves money. On the money out of a
    // transfer with a fee, the fee is the one part that is spending.
    let link: Option<(String, Option<i64>, bool)> = tx
        .prepare_cached(
            "SELECT kind, fee_minor, out_txn_id = ?1 FROM transfer_link \
             WHERE deleted_at IS NULL AND state = 'linked' AND (out_txn_id = ?1 OR in_txn_id = ?1)",
        )?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?;

    // A linked refund counts against its purchase's category (the user's
    // category on the purchase: facts only, so a full rebuild gives the same).
    let mut refunded_bill: Option<String> = None;
    let mut refunded: Option<String> = None;
    let refund_of: Option<Option<String>> = if link.is_some() {
        None
    } else {
        type Row = (Option<String>, String, i64, String, bool);
        let row: Option<Row> = tx
            .prepare_cached(
                "SELECT u.category_id, p.text, p.amount_minor, p.id, u.flow IS NOT NULL FROM refund_link f \
                 JOIN txn p ON p.id = f.purchase_txn_id \
                 LEFT JOIN txn_user u ON u.txn_id = f.purchase_txn_id AND u.deleted_at IS NULL \
                 WHERE f.refund_txn_id = ?1 AND f.state = 'linked' AND f.deleted_at IS NULL",
            )?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .optional()?;
        refunded = row.as_ref().map(|r| r.3.clone());
        // The purchase's category as derive gives it: the user's, its receipt, its payee
        // rule, or Pennywise's list.
        let bill = match &row {
            Some((None, _, _, purchase, whole)) => {
                // A purchase with a flow of the user counts whole, in one category.
                refunded_bill = (!whole).then(|| purchase.clone());
                bill_category(tx, purchase)?.filter(|c| ctx.cats.contains_key(c))
            }
            _ => None,
        };
        // The user's own rule on the purchase, as the purchase itself takes it.
        let rule = match &row {
            Some((None, _, _, purchase, _)) if bill.is_none() => {
                purchase_rule(tx, ctx, purchase)?.filter(|c| ctx.cats.contains_key(c))
            }
            _ => None,
        };
        row.map(|(user, ptext, pamount, ..)| {
            user.or(bill)
                .or(rule)
                .or_else(|| {
                    pennywise_core::payee::parse(&ptext)
                        .and_then(|p| ctx.payees.get(&p.key))
                        .and_then(|(_, c, _)| c.clone())
                })
                .or_else(|| {
                    pennywise_core::payee::builtin(&ptext, pamount)
                        .and_then(|k| ctx.keys.get(k).cloned())
                })
        })
    };

    // A purchase whose bill has items in several categories counts in each of them. Only
    // where the bill gives the category: a pick of the user on the payment is for all of it.
    if !split
        && amount < 0
        && ucat.is_none()
        && uflow.is_none()
        && link.is_none()
        && refund_of.is_none()
    {
        let parts = bill_parts(tx, id, amount)?;
        if parts.iter().all(|(c, _)| ctx.cats.contains_key(c)) && !parts.is_empty() {
            parts_from = Some("bill");
            lines = parts
                .into_iter()
                .enumerate()
                .map(|(n, (c, amount))| Line {
                    line_no: n as i64,
                    amount,
                    category: Some(c),
                    flow: None,
                    income_source: usource.clone(),
                    note: None,
                })
                .collect();
        }
    }

    // Money back on such a purchase comes off each of its categories, not off the main one alone.
    if let Some(purchase) = refunded.filter(|_| !split && ucat.is_none() && uflow.is_none()) {
        let shared: i64 = tx
            .prepare_cached(
                "SELECT count(*) FROM txn_alloc WHERE txn_id = ?1 AND deleted_at IS NULL",
            )?
            .query_row([&purchase], |r| r.get(0))?;
        let parts = if shared > 0 {
            let main = refund_of.as_ref().and_then(|c| c.as_deref());
            hand_parts(tx, &purchase, amount, main)?
        } else if refunded_bill.is_some() {
            bill_parts(tx, &purchase, amount)?
        } else {
            Vec::new()
        };
        if parts.iter().all(|(c, _)| ctx.cats.contains_key(c)) && !parts.is_empty() {
            parts_from = Some("refund");
            lines = parts
                .into_iter()
                .enumerate()
                .map(|(n, (c, amount))| Line {
                    line_no: n as i64,
                    amount,
                    category: Some(c),
                    flow: None,
                    income_source: usource.clone(),
                    note: None,
                })
                .collect();
        }
    }

    // The payee: the user's pick, else the one the narration names.
    let named = pennywise_core::payee::parse(&text).and_then(|p| ctx.payees.get(&p.key));
    let payee = payee.or_else(|| named.map(|(id, _, _)| id.clone()));
    let payee_name = named.map(|(_, _, n)| n.as_str());
    let payee_rule = named.and_then(|(_, c, _)| c.clone());

    // The user's own rules: the first that fits decides (never over a pick on this payment).
    let rule_hit = rule_for(
        tx,
        ctx,
        id,
        &Bank {
            account: &account,
            amount,
            text: &text,
            rail: &rail,
            booked: &booked,
            note: note.as_deref().unwrap_or(""),
            payee: payee.as_deref(),
        },
    )?;
    let rule_cat = rule_hit
        .as_ref()
        .and_then(|(_, a)| a.category_id.clone())
        .filter(|c| ctx.cats.contains_key(c));
    if let Some((rid, act)) = &rule_hit
        && link.is_none()
        && act.trip_id.is_some()
    {
        tx.execute(
            "INSERT INTO d_rule_hit (txn_id, rule_id, trip_id) VALUES (?1, ?2, ?3)",
            params![id, rid, act.trip_id],
        )?;
    } else if let Some((rid, _)) = &rule_hit {
        tx.execute(
            "INSERT INTO d_rule_hit (txn_id, rule_id, trip_id) VALUES (?1, ?2, NULL)",
            params![id, rid],
        )?;
    }

    let basis = if origin == "import" {
        "verified"
    } else {
        "user"
    };
    let mut ins = tx.prepare_cached(
        "INSERT INTO d_txn (txn_id, line_no, account_id, booked_on, month, fy, weekday, amount_minor, \
         flow, category_id, cat_source, payee_id, income_source_id, rail, nature, fixity, report_group, \
         income_minor, expense_minor, moved_minor, basis, reviewed, search) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, \
         ?20, ?21, ?22, ?23)",
    )?;
    let (rule_flow, rule_source, rule_reviewed) = match (&rule_hit, split) {
        (Some((_, a)), false) => (
            a.flow.as_deref().and_then(|f| f.parse::<Flow>().ok()),
            a.income_source_id
                .clone()
                .filter(|s| ctx.income_sources.contains(s)),
            a.reviewed,
        ),
        (Some((_, a)), true) => (None, None, a.reviewed),
        _ => (None, None, false),
    };
    for l in &lines {
        let lflow = l.flow.or(rule_flow);
        let lsource = l.income_source.clone().or_else(|| rule_source.clone());
        // A split's own part with no category of its own takes the payment's pick.
        let mut cat_id = l.category.clone().or_else(|| {
            if split && l.flow != Some(Flow::Lent) {
                ucat.clone()
            } else {
                None
            }
        });
        let mut source = if let Some(from) = parts_from {
            from
        } else if split && (l.category.is_some() || cat_id.is_none()) {
            "alloc"
        } else if cat_id.is_some() || l.flow.is_some() {
            "txn"
        } else {
            "none"
        };
        if let Some((kind, _, _)) = &link
            && cat_id.is_none()
        {
            cat_id = ctx.keys.get(transfer_category(kind)).cloned();
            source = "transfer";
        }
        if let Some(Some(pc)) = &refund_of
            && cat_id.is_none()
        {
            cat_id = Some(pc.clone());
            source = "refund";
        }
        // Then the bill, then the user's rule for the payee, then Pennywise's own list.
        // A split's own lines (my parts) fall back too; only the lent lines (other people's
        // parts, not my spending) never get a category from a rule, a bill or a guess.
        if cat_id.is_none() && link.is_none() && refund_of.is_some() {
            // Money back on a purchase with no category yet: the user's own rule still counts,
            // else a pick of "all from this payee" falls off the row again.
            if let Some(c) = &rule_cat {
                cat_id = Some(c.clone());
                source = "custom";
            } else if let Some(c) = &payee_rule {
                cat_id = Some(c.clone());
                source = "payee";
            }
        }
        if cat_id.is_none()
            && (!split || l.flow != Some(Flow::Lent))
            && link.is_none()
            && refund_of.is_none()
        {
            // The receipt comes first: what the bill says was bought beats a rule on the payee.
            if let Some(c) = bill_category(tx, id)?.filter(|c| ctx.cats.contains_key(c)) {
                cat_id = Some(c);
                source = "bill";
            } else if let Some(c) = &rule_cat {
                cat_id = Some(c.clone());
                source = "custom";
            } else if let Some(c) = &payee_rule {
                cat_id = Some(c.clone());
                source = "payee";
            } else if let Some(c) =
                pennywise_core::payee::builtin(&text, l.amount).and_then(|k| ctx.keys.get(k))
            {
                cat_id = Some(c.clone());
                source = "rule";
            } else if ctx.guess_auto {
                // Last: the local model's guess (category_guess is its cache).
                let g: Option<String> = tx
                    .prepare_cached(
                        "SELECT category_id FROM category_guess WHERE txn_id = ?1 AND category_id IS NOT NULL",
                    )?
                    .query_row([id], |r| r.get(0))
                    .optional()?;
                if let Some(c) = g.filter(|c| ctx.cats.contains_key(c)) {
                    cat_id = Some(c);
                    source = "guess";
                }
            }
        }
        let cat = cat_id.as_ref().and_then(|c| ctx.cats.get(c));
        let category = cat.and(cat_id.clone());
        let flow = match (&link, &refund_of) {
            (Some(_), _) => Some(Flow::Transfer),
            (None, Some(_)) => Some(Flow::Refund),
            (None, None) => Flow::resolve(lflow, cat.and_then(|c| c.flow), l.amount),
        };
        let mut totals = flow.map(|f| f.totals(l.amount)).unwrap_or_default();
        if let Some((_, Some(fee), true)) = &link
            && !split
        {
            totals.moved = l.amount + fee;
            totals.expense = *fee;
        }
        let mut search = text.clone();
        for extra in [
            cat.map(|c| c.name.as_str()),
            payee_name,
            note.as_deref(),
            l.note.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            search.push(' ');
            search.push_str(extra);
        }
        search.push(' ');
        search.push_str(&pennywise_core::money::format_plain(l.amount.abs()));
        ins.execute(params![
            id,
            l.line_no,
            account,
            booked,
            month,
            date.fy(ctx.fy_start),
            date.weekday(),
            l.amount,
            flow.map(|f| f.as_str()),
            category,
            source,
            payee,
            lsource,
            rail,
            cat.and_then(|c| c.nature.clone()),
            cat.and_then(|c| c.fixity.clone()),
            cat.map(|c| c.group.clone()),
            totals.income,
            totals.expense,
            totals.moved,
            basis,
            reviewed || rule_reviewed,
            search.to_lowercase(),
        ])?;
    }
    months.insert(month);
    accounts.insert(account);
    Ok(())
}

fn refresh_month(tx: &Transaction, month: &str) -> Result<()> {
    tx.execute("DELETE FROM d_month WHERE month = ?1", [month])?;
    tx.execute("DELETE FROM d_month_category WHERE month = ?1", [month])?;
    tx.execute(
        "INSERT INTO d_month SELECT month, \
           sum(income_minor), sum(expense_minor), \
           sum(CASE WHEN flow IN ('refund', 'reimbursement') THEN -expense_minor ELSE 0 END), \
           sum(CASE WHEN nature = 'essential' THEN expense_minor ELSE 0 END), \
           sum(CASE WHEN nature = 'discretionary' THEN expense_minor ELSE 0 END), \
           sum(CASE WHEN fixity = 'fixed' THEN expense_minor ELSE 0 END), \
           sum(CASE WHEN fixity = 'variable' THEN expense_minor ELSE 0 END), \
           sum(moved_minor), \
           sum(CASE WHEN flow IS NULL THEN amount_minor ELSE 0 END), \
           count(DISTINCT txn_id), \
           sum(CASE WHEN flow = 'expense' AND category_id IS NULL THEN 1 ELSE 0 END), \
           sum(CASE WHEN flow IS NULL THEN 1 ELSE 0 END), \
           count(DISTINCT CASE WHEN category_id IS NULL AND reviewed = 0 \
             AND coalesce(flow, '') <> 'lent' THEN txn_id END) \
         FROM d_txn WHERE month = ?1 GROUP BY month",
        [month],
    )?;
    tx.execute(
        "INSERT INTO d_month_category SELECT month, coalesce(category_id, ''), \
           sum(income_minor), sum(expense_minor), sum(moved_minor), count(*) \
         FROM d_txn WHERE month = ?1 AND flow IS NOT NULL GROUP BY month, coalesce(category_id, '')",
        [month],
    )?;
    Ok(())
}

/// Work out every account's balance again (after its rule changed).
pub fn refresh_balances(tx: &Transaction) -> Result<()> {
    let ids: Vec<String> = tx
        .prepare("SELECT id FROM account WHERE deleted_at IS NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    ids.iter().try_for_each(|id| refresh_balance(tx, id))
}

fn refresh_balance(tx: &Transaction, account: &str) -> Result<()> {
    tx.execute("DELETE FROM d_balance WHERE account_id = ?1", [account])?;
    let acc: Option<(i64, String)> = tx
        .query_row(
            "SELECT opening_minor, opening_date FROM account WHERE id = ?1 AND deleted_at IS NULL",
            [account],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((opening, opening_date)) = acc else {
        return Ok(());
    };
    // The opening balance is true at the end of opening_date: only later payments add.
    let (moved, last): (i64, Option<String>) = tx.query_row(
        "SELECT coalesce(sum(CASE WHEN booked_on > ?2 THEN amount_minor ELSE 0 END), 0), max(booked_on) \
         FROM d_txn WHERE account_id = ?1",
        params![account, opening_date],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let reading: Option<(i64, String, String)> = tx
        .query_row(
            "SELECT amount_minor, as_of, created_at FROM balance_reading \
             WHERE account_id = ?1 AND deleted_at IS NULL ORDER BY as_of DESC, created_at DESC LIMIT 1",
            [account],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let gap = match &reading {
        Some((value, on, at)) if on.as_str() >= opening_date.as_str() => {
            // One rule for what the bank's figure can hold (`opening::balance_when`),
            // so this gap and a card's difference always agree.
            let page = crate::card::state(tx, account)?.filter(|s| s.as_of == *on);
            let ours = match page {
                Some(s) => crate::card::balance_then(tx, account, on, &s.read.figures)?,
                None => crate::opening::balance_for(tx, account, on, at, |b| b == *value)?,
            };
            Some(ours - value)
        }
        _ => None,
    };
    tx.execute(
        "INSERT INTO d_balance (account_id, ledger_minor, last_txn_on, reading_minor, reading_on, gap_minor) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            account,
            opening + moved,
            last,
            reading.as_ref().map(|r| r.0),
            reading.as_ref().map(|r| r.1.clone()),
            gap
        ],
    )?;
    Ok(())
}
