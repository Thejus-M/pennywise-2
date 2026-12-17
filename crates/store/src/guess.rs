//! The AI category guess (build step 16). The local model (pwread, `t: guess`)
//! suggests a category for payments that rules and payees left without one;
//! the suggestion waits here until the user takes it or says no. Every answer
//! is checked again here against the vault's real categories and the sign of
//! the payment, so a name the model made up never reaches the ledger.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};

/// The flows a guess may never touch: the money is not spending or income.
const NOT_GUESSED: &str = "('transfer', 'lent', 'repaid', 'refund', 'reimbursement', 'loan_disbursal', 'adjustment', 'borrowed')";

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";

/// The payments to ask about: no category yet, not a transfer or a split, not
/// voided, never asked before; newest first.
pub fn candidates(conn: &Connection, limit: usize) -> crate::Result<Vec<Value>> {
    let mut st = conn.prepare(&format!(
        "SELECT d.txn_id, d.amount_minor, t.text, t.rail, u.note, p.name, \
          (SELECT json_object('merchant', b.merchant, 'time', json_extract(b.details, '$.time'), \
            'items', (SELECT json_group_array(json_extract(i.value, '$.description')) \
                      FROM json_each(coalesce(json_extract(b.details, '$.items'), '[]')) i)) \
           FROM bill b WHERE b.txn_id = d.txn_id AND b.link_state = 'linked' AND b.deleted_at IS NULL LIMIT 1), \
          (SELECT coalesce(a.institution, a.name) FROM account a WHERE a.id = t.account_id) \
         FROM d_txn d JOIN txn t ON t.id = d.txn_id \
         LEFT JOIN txn_user u ON u.txn_id = d.txn_id \
         LEFT JOIN payee p ON p.id = d.payee_id \
         WHERE d.line_no = 0 AND d.category_id IS NULL AND d.amount_minor <> 0 \
          AND (d.flow IS NULL OR d.flow NOT IN {NOT_GUESSED}) \
          AND t.status IN ('settled', 'pending') \
          AND NOT EXISTS (SELECT 1 FROM split s WHERE s.txn_id = d.txn_id AND s.deleted_at IS NULL) \
          AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE (l.out_txn_id = d.txn_id OR l.in_txn_id = d.txn_id) AND l.deleted_at IS NULL) \
          AND NOT EXISTS (SELECT 1 FROM category_guess g WHERE g.txn_id = d.txn_id) \
         ORDER BY d.booked_on DESC LIMIT ?1"
    ))?;
    let rows = st
        .query_map([limit as i64], |r| {
            let bill: Option<String> = r.get(6)?;
            let text: String = r.get(2)?;
            let inst: Option<String> = r.get(7)?;
            // The payer's own UPI remark, read from the narration the way a row shows it.
            let bank = pennywise_core::display::bank_code(inst.as_deref().unwrap_or(""));
            let remark = pennywise_core::display::shown(bank, &text).remark;
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "amount_minor": r.get::<_, i64>(1)?,
                "text": text,
                "remark": (!remark.is_empty()).then_some(remark),
                "rail": r.get::<_, String>(3)?,
                "note": r.get::<_, Option<String>>(4)?,
                "payee": r.get::<_, Option<String>>(5)?,
                "bill": bill.and_then(|b| serde_json::from_str::<Value>(&b).ok()),
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Top-level categories for money out ("expense") and money in ("income"), with
/// their subcategories.
pub fn categories(conn: &Connection) -> crate::Result<Value> {
    let mut st = conn.prepare(
        "SELECT p.name, p.flow_default, (SELECT json_group_array(c.name) FROM category c WHERE c.parent_id = p.id \
         AND c.archived_at IS NULL AND c.deleted_at IS NULL) FROM category p \
         WHERE p.parent_id IS NULL AND p.archived_at IS NULL AND p.deleted_at IS NULL \
         AND p.flow_default IN ('expense', 'income') ORDER BY p.flow_default, p.sort, p.name",
    )?;
    let rows = st
        .query_map([], |r| {
            let subs: String = r.get(2)?;
            Ok(json!({
                "name": r.get::<_, String>(0)?,
                "type": r.get::<_, String>(1)?,
                "subcategories": serde_json::from_str::<Value>(&subs).unwrap_or(json!([])),
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Array(rows))
}

/// The owner's own recent choices, as examples for the model.
pub fn taught(conn: &Connection) -> crate::Result<Value> {
    let mut st = conn.prepare(
        "SELECT t.text, coalesce(p.name, c.name), CASE WHEN p.id IS NULL THEN NULL ELSE c.name END \
         FROM d_txn d JOIN txn t ON t.id = d.txn_id JOIN category c ON c.id = d.category_id \
         LEFT JOIN category p ON p.id = c.parent_id \
         WHERE d.line_no = 0 AND d.cat_source IN ('txn', 'payee') ORDER BY d.booked_on DESC LIMIT 40",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok(
                json!({"text": r.get::<_, String>(0)?, "category": r.get::<_, String>(1)?,
                      "subcategory": r.get::<_, Option<String>>(2)?}),
            )
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::Array(rows))
}

/// The category id a model answer means, or None: the name must be a live
/// top-level category of the payment's side; a subcategory only under it.
pub(crate) fn resolve(
    conn: &Connection,
    txn_id: &str,
    cat: &str,
    sub: &str,
) -> crate::Result<Option<String>> {
    if cat.is_empty() {
        return Ok(None);
    }
    let amount: Option<i64> = conn
        .query_row(
            "SELECT amount_minor FROM txn WHERE id = ?1",
            [txn_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(amount) = amount else {
        return Ok(None);
    };
    let side = if amount < 0 { "expense" } else { "income" };
    let parent: Option<String> = conn
        .query_row(
            "SELECT id FROM category WHERE parent_id IS NULL AND archived_at IS NULL AND deleted_at IS NULL \
             AND flow_default = ?2 AND lower(name) = lower(?1) LIMIT 1",
            params![cat, side],
            |r| r.get(0),
        )
        .optional()?;
    let Some(parent) = parent else {
        // The model's main name may differ from the user's ("Eating out" vs
        // "Food Out"): a subcategory with the same name, on the same side, will do.
        if sub.is_empty() {
            return Ok(None);
        }
        // Exact name first; else a subcategory whose whole name ends the
        // model's ("Food delivery" -> "Delivery"), only when just one does.
        for q in [
            "lower(c.name) = lower(?1)",
            "length(c.name) >= 4 AND (lower(?1) = lower(c.name) OR lower(?1) LIKE '% ' || lower(c.name))",
        ] {
            let ids: Vec<String> = conn
                .prepare(&format!(
                    "SELECT c.id FROM category c JOIN category p ON p.id = c.parent_id \
                     WHERE c.archived_at IS NULL AND c.deleted_at IS NULL AND p.archived_at IS NULL \
                     AND p.deleted_at IS NULL AND p.flow_default = ?2 AND {q}"
                ))?
                .query_map(params![sub, side], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if ids.len() == 1 {
                return Ok(ids.into_iter().next());
            }
        }
        return Ok(None);
    };
    if sub.is_empty() {
        return Ok(Some(parent));
    }
    let child: Option<String> = conn
        .query_row(
            "SELECT id FROM category WHERE parent_id = ?1 AND archived_at IS NULL AND deleted_at IS NULL \
             AND lower(name) = lower(?2) LIMIT 1",
            params![parent, sub],
            |r| r.get(0),
        )
        .optional()?;
    Ok(Some(child.unwrap_or(parent)))
}

/// Keep one batch of answers (`[{id, category, subcategory}]`). Returns how many
/// usable guesses were kept.
pub fn save(conn: &Connection, model: &str, results: &[Value]) -> crate::Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let n = save_in(&tx, model, results)?;
    tx.commit()?;
    Ok(n)
}

/// `save` inside a transaction that is already open.
fn save_in(conn: &rusqlite::Transaction, model: &str, results: &[Value]) -> crate::Result<usize> {
    let model: String = model.chars().take(64).collect();
    let model = if model.is_empty() {
        "local".to_string()
    } else {
        model
    };
    let mut kept = 0;
    let mut touched = Vec::new();
    for r in results {
        let Some(id) = r.get("id").and_then(Value::as_str) else {
            continue;
        };
        let cat = r
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let sub = r
            .get("subcategory")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let exists: bool = conn.query_row(
            "SELECT count(*) > 0 FROM d_txn WHERE txn_id = ?1 AND line_no = 0 AND category_id IS NULL",
            [id],
            |r| r.get(0),
        )?;
        if !exists {
            continue;
        }
        let cid = resolve(conn, id, cat, sub)?;
        kept += usize::from(cid.is_some());
        conn.execute(
            &format!(
                "INSERT INTO category_guess (txn_id, category_id, model, created_at) VALUES (?1, ?2, ?3, {NOW}) \
                 ON CONFLICT (txn_id) DO UPDATE SET category_id = excluded.category_id, model = excluded.model, \
                 created_at = excluded.created_at"
            ),
            params![id, cid, model],
        )?;
        touched.push(id.to_string());
    }
    crate::derive::refresh_txns_in(conn, &touched)?;
    Ok(kept)
}

/// The user said no: the guess goes, and the payment is not asked about again.
pub fn dismiss(conn: &Connection, txn_id: &str) -> crate::Result<()> {
    conn.execute(
        "UPDATE category_guess SET category_id = NULL WHERE txn_id = ?1",
        [txn_id],
    )?;
    crate::derive::refresh_txns(conn, &[txn_id.to_string()])?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Guess {
    pub txn_id: String,
    pub booked_on: String,
    pub text: String,
    pub amount_minor: i64,
    pub category_id: String,
    pub payee_id: Option<String>,
    pub model: String,
}

const LIVE: &str = "FROM category_guess g JOIN d_txn d ON d.txn_id = g.txn_id AND d.line_no = 0 \
     JOIN txn t ON t.id = g.txn_id JOIN category c ON c.id = g.category_id \
     WHERE (d.category_id IS NULL OR (d.cat_source = 'guess' AND NOT d.reviewed)) AND c.archived_at IS NULL AND c.deleted_at IS NULL";

/// Guesses still waiting: the payment has no category yet and the category is live.
pub fn list(conn: &Connection) -> crate::Result<Vec<Guess>> {
    let mut st = conn.prepare(&format!(
        "SELECT g.txn_id, d.booked_on, t.text, d.amount_minor, g.category_id, d.payee_id, g.model {LIVE} \
         ORDER BY d.booked_on DESC LIMIT 500"
    ))?;
    let rows = st
        .query_map([], |r| {
            Ok(Guess {
                txn_id: r.get(0)?,
                booked_on: r.get(1)?,
                text: r.get(2)?,
                amount_minor: r.get(3)?,
                category_id: r.get(4)?,
                payee_id: r.get(5)?,
                model: r.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The waiting guess for one payment.
pub fn of_txn(conn: &Connection, txn_id: &str) -> crate::Result<Option<Guess>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT g.txn_id, d.booked_on, t.text, d.amount_minor, g.category_id, d.payee_id, g.model {LIVE} \
                 AND g.txn_id = ?1"
            ),
            [txn_id],
            |r| {
                Ok(Guess {
                    txn_id: r.get(0)?,
                    booked_on: r.get(1)?,
                    text: r.get(2)?,
                    amount_minor: r.get(3)?,
                    category_id: r.get(4)?,
                    payee_id: r.get(5)?,
                    model: r.get(6)?,
                })
            },
        )
        .optional()?)
}

/// How many payments could still be asked about.
pub fn n_open(conn: &Connection) -> crate::Result<usize> {
    Ok(candidates(conn, 10_000)?.len())
}
