//! The AI category guess (build step 16). The local model (pwread, `t: guess`)
//! suggests a category, and says why, for payments with none and for payments
//! with a note. A payment with none uses the guess at once, marked as the
//! model's; any other keeps its category. Both wait here until the user says
//! yes (`guess.accept`) or no. Every answer is checked again here against the vault's real categories and the sign of
//! the payment, so a name the model made up never reaches the ledger.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};

/// The flows a guess may never touch: the money is not spending or income.
const NOT_GUESSED: &str = "('transfer', 'lent', 'repaid', 'refund', 'reimbursement', 'loan_disbursal', 'adjustment', 'borrowed')";

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";

/// Payments with a note are looked at on their own for this many days back;
/// older ones only when the user asks or changes the note.
const NOTED_DAYS: i64 = 90;

/// Where a payment's category comes from, as `category_guess.over` keeps it.
const OVER: &str = "CASE WHEN d.category_id IS NOT NULL AND d.cat_source <> 'guess' \
     THEN d.category_id || ':' || d.cat_source END";

/// The payments to ask about on our own, newest first, never a transfer, a
/// split or a voided one:
/// - no category yet, and never asked before;
/// - a note (the user's own, else the payer's UPI remark) the model has not
///   read, also when a rule, a receipt or the user gave a category;
/// - an old guess that never said why.
///
/// `over` and `note_now` in a row are for [`save`]; the model gets them too.
pub fn candidates(conn: &Connection, limit: usize) -> crate::Result<Vec<Value>> {
    let mut rows = rows_of(
        conn,
        &format!(
            "(d.category_id IS NULL OR g.txn_id IS NOT NULL OR d.booked_on >= date('now', '-{NOTED_DAYS} days'))"
        ),
        None,
    )?;
    rows.retain(|(_, a)| match (&a.asked, a.note.is_empty()) {
        (None, no_note) => a.over.is_none() || !no_note,
        // Asked before this column existed: only a guess with no reason.
        (Some(None), _) => a.no_reason,
        (Some(Some(seen)), no_note) => !no_note && *seen != a.note,
    });
    rows.truncate(limit);
    Ok(rows.into_iter().map(|(v, _)| v).collect())
}

/// The payments the user asked about by hand, whatever category they have.
pub fn asked(conn: &Connection, ids: &[String]) -> crate::Result<Vec<Value>> {
    let ids = serde_json::to_string(ids)?;
    let rows = rows_of(
        conn,
        "d.txn_id IN (SELECT value FROM json_each(?1))",
        Some(&ids),
    )?;
    Ok(rows.into_iter().map(|(v, _)| v).collect())
}

/// What decides whether a payment is asked about.
struct Ask {
    over: Option<String>,
    note: String,
    /// None: never asked. Some(None): asked before notes were kept.
    asked: Option<Option<String>>,
    /// A guess in use that never said why.
    no_reason: bool,
}

fn rows_of(conn: &Connection, which: &str, ids: Option<&str>) -> crate::Result<Vec<(Value, Ask)>> {
    let mut st = conn.prepare(&format!(
        "SELECT d.txn_id, d.amount_minor, t.text, t.rail, u.note, p.name, \
          (SELECT json_object('merchant', b.merchant, 'time', json_extract(b.details, '$.time'), \
            'items', (SELECT json_group_array(json_extract(i.value, '$.description')) \
                      FROM json_each(coalesce(json_extract(b.details, '$.items'), '[]')) i)) \
           FROM bill b WHERE b.txn_id = d.txn_id AND b.link_state = 'linked' AND b.deleted_at IS NULL \
            AND coalesce(json_extract(b.details, '$.kind'), 'bill') NOT IN ('petrol', 'salary') \
            ORDER BY coalesce(json_extract(b.details, '$.kind'), 'bill') = 'upi', b.created_at LIMIT 1), \
          (SELECT coalesce(a.institution, a.name) FROM account a WHERE a.id = t.account_id), \
          {OVER}, g.txn_id IS NOT NULL, g.note_seen, \
          g.reason IS NULL AND g.category_id IS NOT NULL AND d.cat_source = 'guess' AND NOT d.reviewed, \
          CASE WHEN d.cat_source <> 'guess' THEN \
           (SELECT coalesce(cp.name || ' / ', '') || c.name FROM category c LEFT JOIN category cp ON cp.id = c.parent_id \
            WHERE c.id = d.category_id) END, \
          (SELECT json_group_array(coalesce(cp.name || ' / ', '') || c.name) \
           FROM json_each(coalesce(g.rejected, '[]')) j JOIN category c ON c.id = j.value \
           LEFT JOIN category cp ON cp.id = c.parent_id) \
         FROM d_txn d JOIN txn t ON t.id = d.txn_id \
         LEFT JOIN txn_user u ON u.txn_id = d.txn_id \
         LEFT JOIN payee p ON p.id = d.payee_id \
         LEFT JOIN category_guess g ON g.txn_id = d.txn_id \
         WHERE d.line_no = 0 AND d.amount_minor <> 0 AND {which} AND (?1 IS NULL OR ?1 <> '') \
          AND (d.flow IS NULL OR d.flow NOT IN {NOT_GUESSED}) \
          AND t.status IN ('settled', 'pending') \
          AND NOT EXISTS (SELECT 1 FROM split s WHERE s.txn_id = d.txn_id AND s.deleted_at IS NULL) \
          AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE (l.out_txn_id = d.txn_id OR l.in_txn_id = d.txn_id) AND l.deleted_at IS NULL) \
         ORDER BY d.booked_on DESC, d.txn_id DESC"
    ))?;
    let rows = st
        .query_map([ids], |r| {
            let bill: Option<String> = r.get(6)?;
            let text: String = r.get(2)?;
            let inst: Option<String> = r.get(7)?;
            let note: Option<String> = r.get(4)?;
            // The payer's own UPI remark, read from the narration the way a row shows it.
            let bank = pennywise_core::display::bank_code(inst.as_deref().unwrap_or(""));
            let remark = pennywise_core::display::shown(bank, &text).remark;
            let over: Option<String> = r.get(8)?;
            let note_now = note
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or(remark.trim())
                .to_string();
            let rejected: String = r.get(13)?;
            let ask = Ask {
                over: over.clone(),
                note: note_now.clone(),
                asked: r
                    .get::<_, bool>(9)?
                    .then_some(r.get::<_, Option<String>>(10)?),
                no_reason: r.get(11)?,
            };
            let v = json!({
                "id": r.get::<_, String>(0)?,
                "amount_minor": r.get::<_, i64>(1)?,
                "text": text,
                "remark": (!remark.is_empty()).then_some(remark),
                "rail": r.get::<_, String>(3)?,
                "note": note,
                "payee": r.get::<_, Option<String>>(5)?,
                "bill": bill.and_then(|b| serde_json::from_str::<Value>(&b).ok()),
                "now": r.get::<_, Option<String>>(12)?,
                "not": serde_json::from_str::<Value>(&rejected).unwrap_or(json!([])),
                "over": over,
                "note_now": note_now,
            });
            Ok((v, ask))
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

/// Keep one batch of answers (`[{id, category, subcategory, reason}]`) to
/// `rows` (from [`candidates`] or [`asked`]). Returns how many now wait for the
/// user: an answer that only repeats the category a payment has does not.
pub fn save(
    conn: &Connection,
    model: &str,
    rows: &[Value],
    results: &[Value],
) -> crate::Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let n = save_in(&tx, model, rows, results)?;
    tx.commit()?;
    Ok(n)
}

/// `save` inside a transaction that is already open.
fn save_in(
    conn: &rusqlite::Transaction,
    model: &str,
    rows: &[Value],
    results: &[Value],
) -> crate::Result<usize> {
    let model: String = model.chars().take(64).collect();
    let model = if model.is_empty() {
        "local".to_string()
    } else {
        model
    };
    let mut kept = 0;
    let mut touched = Vec::new();
    for r in results {
        let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").trim().to_string();
        let id = s(r, "id");
        let Some(row) = rows.iter().find(|x| x["id"] == id.as_str()) else {
            continue;
        };
        // The user may have picked a category while the model was thinking:
        // the answer was about the payment as it was, so it is dropped.
        let over: Option<Option<String>> = conn
            .query_row(
                &format!("SELECT {OVER} FROM d_txn d WHERE d.txn_id = ?1 AND d.line_no = 0"),
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        if over.as_ref().map(Option::as_deref) != Some(row["over"].as_str()) {
            continue;
        }
        let over = over.flatten();
        let rejected: Vec<String> = conn
            .query_row(
                "SELECT rejected FROM category_guess WHERE txn_id = ?1",
                [&id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        let cid = resolve(conn, &id, &s(r, "category"), &s(r, "subcategory"))?
            .filter(|c| !rejected.contains(c));
        let mut cid = cid;
        let mut same = false;
        if let (Some(c), Some(now)) = (&cid, over.as_deref().and_then(|o| o.split(':').next())) {
            // Only "Food Out" for a payment under "Food Out / Lunch" agrees with it.
            same = c == now
                || conn.query_row(
                    "SELECT count(*) > 0 FROM category WHERE id = ?1 AND parent_id = ?2",
                    [now, c.as_str()],
                    |r| r.get(0),
                )?;
            if same {
                cid = Some(now.to_string());
            }
        }
        kept += usize::from(cid.is_some() && !same);
        let reason: String = s(r, "reason").chars().take(200).collect();
        // No answer this time keeps an earlier one that is in use.
        conn.execute(
            &format!(
                "INSERT INTO category_guess (txn_id, category_id, model, created_at, reason, over, note_seen) \
                 VALUES (?1, ?2, ?3, {NOW}, ?4, ?5, ?6) \
                 ON CONFLICT (txn_id) DO UPDATE SET \
                 category_id = coalesce(excluded.category_id, category_id), \
                 reason = CASE WHEN excluded.category_id IS NULL THEN coalesce(reason, '') ELSE excluded.reason END, \
                 created_at = CASE WHEN excluded.category_id IS NULL THEN created_at ELSE excluded.created_at END, \
                 model = excluded.model, over = excluded.over, note_seen = excluded.note_seen"
            ),
            params![id, cid, model, reason, over, s(row, "note_now")],
        )?;
        touched.push(id);
    }
    crate::derive::refresh_txns_in(conn, &touched)?;
    Ok(kept)
}

/// The user said no: the guess goes, and the payment is not asked about again
/// on our own while its note stays the same.
pub fn dismiss(conn: &Connection, ids: &[String]) -> crate::Result<()> {
    let tx = conn.unchecked_transaction()?;
    for id in ids {
        tx.execute(
            "UPDATE category_guess SET rejected = json_insert(rejected, '$[#]', category_id), category_id = NULL \
             WHERE txn_id = ?1 AND category_id IS NOT NULL",
            [id],
        )?;
    }
    crate::derive::refresh_txns_in(&tx, ids)?;
    tx.commit()?;
    Ok(())
}

/// Undo of [`dismiss`]: the guess said no to last comes back.
pub fn restore(conn: &Connection, ids: &[String]) -> crate::Result<()> {
    let tx = conn.unchecked_transaction()?;
    for id in ids {
        tx.execute(
            "UPDATE category_guess SET category_id = json_extract(rejected, '$[#-1]'), \
             rejected = json_remove(rejected, '$[#-1]') \
             WHERE txn_id = ?1 AND category_id IS NULL AND json_array_length(rejected) > 0 \
             AND EXISTS (SELECT 1 FROM category c WHERE c.id = json_extract(rejected, '$[#-1]'))",
            [id],
        )?;
    }
    crate::derive::refresh_txns_in(&tx, ids)?;
    tx.commit()?;
    Ok(())
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accept {
    pub ids: Vec<String>,
}

/// `guess.accept`: the user agrees. The guess becomes the user's own pick for
/// each payment, and the payment is reviewed. One command, so one undo.
pub fn accept(tx: &rusqlite::Transaction, a: &Accept) -> Result<Value, crate::command::CmdError> {
    use crate::{command::CmdError, ledger};
    if a.ids.is_empty() || a.ids.len() > 500 {
        return Err(CmdError::Rejected("pick 1 to 500 payments".into()));
    }
    let mut n = 0;
    for id in &a.ids {
        let Some(g) = of_txn(tx, id)? else { continue };
        ledger::txn_categorise(
            tx,
            &ledger::TxnCategorise {
                id: id.clone(),
                category_id: Some(g.category_id),
                flow: None,
            },
        )?;
        ledger::txn_review(
            tx,
            &ledger::TxnReview {
                id: id.clone(),
                reviewed: true,
            },
        )?;
        n += 1;
    }
    if n == 0 {
        return Err(CmdError::Rejected(
            "the AI has no answer waiting for this payment".into(),
        ));
    }
    Ok(json!({ "n": n }))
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
    /// Why the model picked it, in its own words ("" when it did not say).
    pub reason: String,
    pub created_at: String,
    /// The payment has another category, which stays until the user agrees.
    pub change: bool,
}

const COLS: &str = "g.txn_id, d.booked_on, t.text, d.amount_minor, g.category_id, d.payee_id, g.model, \
     coalesce(g.reason, ''), g.created_at, g.over IS NOT NULL";

const LIVE: &str = "FROM category_guess g JOIN d_txn d ON d.txn_id = g.txn_id AND d.line_no = 0 \
     JOIN txn t ON t.id = g.txn_id JOIN category c ON c.id = g.category_id \
     WHERE (d.category_id IS NULL OR (d.cat_source = 'guess' AND NOT d.reviewed) \
      OR (g.over = d.category_id || ':' || d.cat_source AND g.category_id <> d.category_id)) \
     AND c.archived_at IS NULL AND c.deleted_at IS NULL";

fn guess_of(r: &rusqlite::Row) -> rusqlite::Result<Guess> {
    Ok(Guess {
        txn_id: r.get(0)?,
        booked_on: r.get(1)?,
        text: r.get(2)?,
        amount_minor: r.get(3)?,
        category_id: r.get(4)?,
        payee_id: r.get(5)?,
        model: r.get(6)?,
        reason: r.get(7)?,
        created_at: r.get(8)?,
        change: r.get(9)?,
    })
}

/// Guesses still waiting for a yes or a no.
pub fn list(conn: &Connection) -> crate::Result<Vec<Guess>> {
    let mut st = conn.prepare(&format!(
        "SELECT {COLS} {LIVE} ORDER BY d.booked_on DESC LIMIT 500"
    ))?;
    let rows = st.query_map([], guess_of)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The waiting guess for one payment.
pub fn of_txn(conn: &Connection, txn_id: &str) -> crate::Result<Option<Guess>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLS} {LIVE} AND g.txn_id = ?1"),
            [txn_id],
            guess_of,
        )
        .optional()?)
}

/// Why the model picked the category a payment has now, for payments whose
/// guess the user took or the model agreed with. `{txn_id: reason}`.
pub fn reasons(conn: &Connection) -> crate::Result<Value> {
    let mut st = conn.prepare(
        "SELECT g.txn_id, g.reason FROM category_guess g JOIN d_txn d ON d.txn_id = g.txn_id AND d.line_no = 0 \
         WHERE g.category_id = d.category_id AND g.reason <> '' AND (d.cat_source <> 'guess' OR d.reviewed) \
         ORDER BY d.booked_on DESC LIMIT 2000",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok((r.get::<_, String>(0)?, Value::String(r.get(1)?)))
        })?
        .collect::<Result<serde_json::Map<_, _>, _>>()?;
    Ok(Value::Object(rows))
}

/// What came of asking about a payment: "waiting" (an answer to say yes or no
/// to), "same" (the model agrees with the category it has) or "none".
pub fn answer(conn: &Connection, txn_id: &str) -> crate::Result<&'static str> {
    if of_txn(conn, txn_id)?.is_some() {
        return Ok("waiting");
    }
    let same: bool = conn.query_row(
        "SELECT count(*) > 0 FROM category_guess g JOIN d_txn d ON d.txn_id = g.txn_id AND d.line_no = 0 \
         WHERE g.txn_id = ?1 AND g.category_id = d.category_id",
        [txn_id],
        |r| r.get(0),
    )?;
    Ok(if same { "same" } else { "none" })
}

/// How many payments could still be asked about.
pub fn n_open(conn: &Connection) -> crate::Result<usize> {
    Ok(candidates(conn, 10_000)?.len())
}
