//! The AI category guess (build step 16). The local model (pwread, `t: guess`)
//! suggests a category, and says why, for payments with none and for payments
//! with a note. A payment with none uses the guess at once, marked as the
//! model's; any other keeps its category. Both wait here until the user says
//! yes (`guess.accept`) or no. Every answer is checked again here against the vault's real categories and the sign of
//! the payment, so a name the model made up never reaches the ledger.

use pennywise_core::display;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};

/// The flows a guess may never touch: the money is not spending or income.
const NOT_GUESSED: &str = "('transfer', 'lent', 'repaid', 'refund', 'reimbursement', 'loan_disbursal', 'adjustment', 'borrowed')";

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";

/// Payments with a note are looked at on their own for this many days back;
/// older ones only when the user asks or changes the note.
const NOTED_DAYS: i64 = 90;

/// Where a payment's category comes from, as `category_guess.over` keeps it.
const OVER: &str = "CASE WHEN d.category_id IS NOT NULL AND d.cat_source <> 'guess' \
     THEN d.category_id || ':' || d.cat_source END";

/// The name in `category_guess.model` of a category taken from the user's own
/// earlier picks, not from a model.
const PAST: &str = "past";

/// A UPI id that this many payees share belongs to a payment company.
const GATEWAY: usize = 3;

/// The payments to ask about on our own, newest first, never a transfer, a
/// split or a voided one:
/// - no category yet, and never asked before;
/// - no category, asked with no answer, and there are new facts since: a note,
///   a bill, another pick of the user for this payee (`facts`). What was asked
///   before facts were kept is asked once more when it is not old;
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
        (Some(_), _) if a.unanswered && a.over.is_none() && a.facts_seen.is_some() => {
            a.facts_seen.as_deref() != Some(a.facts.as_str())
        }
        (Some(_), _) if a.unanswered && a.over.is_none() && a.recent && !a.rejected => true,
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

/// The user asks again about these payments on purpose: their earlier "No"s go, so the
/// model's answer shows again even when it is the one said no to before.
pub fn forget_no(conn: &Connection, ids: &[String]) -> crate::Result<()> {
    let ids = serde_json::to_string(ids)?;
    let tx = crate::db::write_tx(conn)?;
    tx.execute(
        "UPDATE category_guess SET rejected = '[]', \
         reason = CASE WHEN category_id IS NULL THEN '' ELSE reason END \
         WHERE txn_id IN (SELECT value FROM json_each(?1))",
        [&ids],
    )?;
    tx.commit()?;
    Ok(())
}

/// What decides whether a payment is asked about.
struct Ask {
    over: Option<String>,
    note: String,
    /// None: never asked. Some(None): asked before notes were kept.
    asked: Option<Option<String>>,
    /// A guess in use that never said why.
    no_reason: bool,
    /// Asked, and no answer is in use.
    unanswered: bool,
    /// The user said no to an answer.
    rejected: bool,
    recent: bool,
    /// What there is to know now, and what there was when it was asked.
    facts: String,
    facts_seen: Option<String>,
}

/// Every payment of the vault, to find those with the same payee or the same UPI id.
struct Ledger {
    all: Vec<Pay>,
    by_id: HashMap<String, usize>,
    by_payee: HashMap<String, Vec<usize>>,
    by_upi: HashMap<String, Vec<usize>>,
}

struct Pay {
    id: String,
    on: String,
    amount: i64,
    payee: Option<String>,
    upi: Option<String>,
    /// Its category, its name, and whether the user picked it for this payment.
    category: Option<(String, String)>,
    picked: bool,
    note: String,
}

/// Who a payment is with: the payee it has, else the name in the bank's text.
fn payee_of(known: Option<String>, text: &str) -> Option<String> {
    known.or_else(|| pennywise_core::payee::parse(text).map(|p| format!("key:{}", p.key)))
}

impl Ledger {
    fn load(conn: &Connection) -> crate::Result<Ledger> {
        let mut st = conn.prepare(
            "SELECT d.txn_id, d.booked_on, d.amount_minor, d.payee_id, t.text, \
              CASE WHEN d.cat_source <> 'guess' THEN d.category_id END, \
              (SELECT coalesce(cp.name || ' / ', '') || c.name FROM category c LEFT JOIN category cp ON cp.id = c.parent_id \
               WHERE c.id = d.category_id), \
              d.cat_source = 'txn', trim(coalesce(u.note, '')), coalesce(a.institution, a.name) \
             FROM d_txn d JOIN txn t ON t.id = d.txn_id JOIN account a ON a.id = t.account_id \
             LEFT JOIN txn_user u ON u.txn_id = d.txn_id AND u.deleted_at IS NULL \
             WHERE d.line_no = 0 AND d.amount_minor <> 0 ORDER BY d.booked_on DESC, d.txn_id DESC",
        )?;
        let all = st
            .query_map([], |r| {
                let text: String = r.get(4)?;
                let cat: Option<String> = r.get(5)?;
                let note: String = r.get(8)?;
                let bank: String = r.get(9)?;
                Ok(Pay {
                    id: r.get(0)?,
                    on: r.get(1)?,
                    amount: r.get(2)?,
                    payee: payee_of(r.get(3)?, &text),
                    upi: display::upi_id(&text),
                    category: cat.zip(r.get::<_, Option<String>>(6)?),
                    picked: r.get(7)?,
                    note: if note.is_empty() {
                        display::note(display::bank_code(&bank), &text)
                    } else {
                        note
                    },
                })
            })?
            .collect::<Result<Vec<Pay>, _>>()?;
        let mut by_payee: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_upi: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_id = HashMap::new();
        for (i, p) in all.iter().enumerate() {
            by_id.insert(p.id.clone(), i);
            if let Some(k) = &p.payee {
                by_payee.entry(k.clone()).or_default().push(i);
            }
            if let Some(k) = &p.upi {
                by_upi.entry(k.clone()).or_default().push(i);
            }
        }
        by_upi.retain(|_, v| {
            let who: BTreeSet<_> = v.iter().map(|i| &all[*i].payee).collect();
            who.len() < GATEWAY
        });
        Ok(Ledger {
            all,
            by_id,
            by_payee,
            by_upi,
        })
    }

    fn get(&self, id: &str) -> Option<&Pay> {
        self.by_id.get(id).map(|i| &self.all[*i])
    }

    /// The other payments with the same payee or UPI id and the money in the
    /// same direction, newest first.
    fn others(&self, id: &str) -> Vec<&Pay> {
        let Some(me) = self.get(id) else {
            return Vec::new();
        };
        let of = |m: &HashMap<String, Vec<usize>>, k: &Option<String>| {
            k.as_ref()
                .and_then(|k| m.get(k))
                .cloned()
                .unwrap_or_default()
        };
        let mut at: BTreeSet<usize> = of(&self.by_payee, &me.payee).into_iter().collect();
        at.extend(of(&self.by_upi, &me.upi));
        at.into_iter()
            .map(|i| &self.all[i])
            .filter(|p| p.id != id && (p.amount < 0) == (me.amount < 0))
            .collect()
    }
}

/// The categories the user picked by hand on these payments.
fn picks(others: &[&Pay]) -> BTreeSet<String> {
    others
        .iter()
        .filter(|p| p.picked)
        .filter_map(|p| p.category.as_ref().map(|(id, _)| id.clone()))
        .collect()
}

/// Did this change touch a pick of the user, the payee of a picked payment, or
/// take a payment away? Then every payment that waits for a category is looked at.
pub(crate) fn picks_changed(tx: &rusqlite::Transaction, before: i64) -> crate::Result<bool> {
    Ok(tx
        .prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM history WHERE seq > ?1 AND ( \
              (tbl = 'txn_user' \
               AND (json_extract(old, '$.category_id') IS NOT json_extract(new, '$.category_id') \
                OR (coalesce(json_extract(new, '$.category_id'), json_extract(old, '$.category_id')) IS NOT NULL \
                 AND (json_extract(old, '$.payee_id') IS NOT json_extract(new, '$.payee_id') \
                  OR json_extract(old, '$.deleted_at') IS NOT json_extract(new, '$.deleted_at'))))) \
              OR (tbl = 'txn' AND op <> 'insert') OR tbl IN ('txn_alloc', 'transfer_link')))",
        )?
        .query_row([before], |r| r.get(0))?)
}

/// The clue of a row for the model: the payee's other payments.
const HISTORY: usize = 8;

/// UPI payments with no category, no note and no bill take the category the
/// user picked for the same payee or UPI id, when those picks agree. It waits
/// for a yes like an answer of the AI. One that no longer agrees goes. Returns
/// the payments that changed; their derived rows are up to date. `only`: look at
/// no other payment than these.
pub(crate) fn from_past(
    tx: &rusqlite::Transaction,
    only: Option<&BTreeSet<String>>,
) -> crate::Result<Vec<String>> {
    let on: bool = tx
        .query_row(
            "SELECT value FROM setting WHERE key = 'guess.auto' AND deleted_at IS NULL",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .is_none_or(|v| v.trim() != "false");
    let has_facts: bool = tx.query_row(
        "SELECT count(*) > 0 FROM pragma_table_info('category_guess') WHERE name = 'facts_seen'",
        [],
        |r| r.get(0),
    )?;
    if !on || !has_facts {
        return Ok(Vec::new());
    }
    struct Open {
        id: String,
        text: String,
        rail: String,
        amount: i64,
        payee: Option<String>,
        /// It has a note: that says what it is.
        clue: bool,
        now: Option<String>,
        rejected: String,
        bank: String,
    }
    // One payment by its id is quick; a look at all of them is not.
    let which = if only.is_some() {
        "d.txn_id IN (SELECT value FROM json_each(?1))"
    } else {
        "?1 IS NULL"
    };
    let open: Vec<Open> = tx
        .prepare_cached(&format!(
            "SELECT d.txn_id, t.text, t.rail, d.amount_minor, d.payee_id, trim(coalesce(u.note, '')) <> '', \
              CASE WHEN g.model = 'past' THEN g.category_id END, coalesce(g.rejected, '[]'), \
              (SELECT coalesce(a.institution, a.name) FROM account a WHERE a.id = t.account_id) \
             FROM d_txn d CROSS JOIN txn t ON t.id = d.txn_id \
             LEFT JOIN txn_user u ON u.txn_id = d.txn_id AND u.deleted_at IS NULL \
             LEFT JOIN category_guess g ON g.txn_id = d.txn_id \
             WHERE {which} AND d.line_no = 0 AND d.amount_minor <> 0 AND NOT d.reviewed \
              AND (d.category_id IS NULL OR (d.cat_source = 'guess' AND g.model = 'past')) \
              AND (d.flow IS NULL OR d.cat_source = 'guess' OR d.flow NOT IN {NOT_GUESSED}) \
              AND t.status IN ('settled', 'pending')",
        ))?
        .query_map([only.map(|o| json!(o).to_string())], |r| {
            let text: String = r.get(1)?;
            Ok(Open {
                id: r.get(0)?,
                payee: r.get(4)?,
                text,
                rail: r.get(2)?,
                amount: r.get(3)?,
                clue: r.get(5)?,
                now: r.get(6)?,
                rejected: r.get(7)?,
                bank: r.get(8)?,
            })
        })?
        .filter(|o| o.as_ref().map_or(true, |o| display::is_upi(&o.rail, &o.text)))
        .collect::<Result<_, _>>()?;
    if open.is_empty() {
        return Ok(Vec::new());
    }
    // A split or a transfer is not filed, and a bill says itself what was bought.
    let other = |id: &str| -> rusqlite::Result<bool> {
        tx.prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM bill WHERE txn_id = ?1 AND link_state = 'linked' AND deleted_at IS NULL) \
             OR EXISTS (SELECT 1 FROM split WHERE txn_id = ?1 AND deleted_at IS NULL) \
             OR EXISTS (SELECT 1 FROM transfer_link WHERE (out_txn_id = ?1 OR in_txn_id = ?1) AND deleted_at IS NULL)",
        )?
        .query_row([id], |r| r.get(0))
    };
    // Only the user's picks are read: this runs with every pick.
    struct Pick {
        amount: i64,
        payee: Option<String>,
        upi: Option<String>,
        category: String,
    }
    // For one payment only the picks that can be its own are read out of their text.
    let (one, payee, upi) = match open.as_slice() {
        [o] => (true, o.payee.as_ref(), display::upi_id(&o.text)),
        _ => (false, None, None),
    };
    let picked: Vec<Pick> = tx
        .prepare_cached(
            "SELECT d.amount_minor, d.payee_id, t.text, d.category_id FROM d_txn d JOIN txn t ON t.id = d.txn_id \
             WHERE d.line_no = 0 AND d.cat_source = 'txn' AND d.category_id IS NOT NULL \
              AND (NOT ?3 OR d.payee_id IS ?1 OR (?2 IS NOT NULL AND instr(lower(t.text), ?2) > 0))",
        )?
        .query_map(params![payee, upi, one], |r| {
            let text: String = r.get(2)?;
            Ok(Pick {
                amount: r.get(0)?,
                payee: payee_of(r.get(1)?, &text),
                upi: display::upi_id(&text),
                category: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut changed = Vec::new();
    for mut o in open {
        o.payee = payee_of(o.payee, &o.text);
        let upi = display::upi_id(&o.text);
        let mut shared = None; // is the UPI id a payment company's? Looked up once
        let mut mine = BTreeSet::new();
        let mut n = 0;
        for p in &picked {
            if (p.amount < 0) != (o.amount < 0) {
                continue;
            }
            let same = p.payee.is_some() && p.payee == o.payee
                || match &upi {
                    Some(u) if p.upi.as_ref() == Some(u) => {
                        if shared.is_none() {
                            shared = Some(is_gateway(tx, u)?);
                        }
                        shared == Some(false)
                    }
                    _ => false,
                };
            if same {
                n += 1;
                mine.insert(p.category.clone());
            }
        }
        let live = |c: &String| -> rusqlite::Result<bool> {
            tx.prepare_cached(
                "SELECT count(*) > 0 FROM category WHERE id = ?1 AND deleted_at IS NULL AND archived_at IS NULL",
            )?
            .query_row([c], |r| r.get(0))
        };
        let agreed = match mine.first() {
            Some(c)
                if mine.len() == 1
                    && !o.clue
                    && !o.rejected.contains(c.as_str())
                    && live(c)?
                    && display::typed(display::bank_code(&o.bank), &o.text).is_empty()
                    && !other(&o.id)? =>
            {
                Some(c.clone())
            }
            _ => None,
        };
        if agreed == o.now {
            continue;
        }
        if let Some(c) = &agreed {
            let reason = format!(
                "You chose it for {n} other {} with this payee.",
                if n == 1 { "payment" } else { "payments" }
            );
            tx.execute(
                &format!(
                    "INSERT INTO category_guess (txn_id, category_id, model, created_at, reason, note_seen, facts_seen) \
                     VALUES (?1, ?2, '{PAST}', {NOW}, ?3, '', ?4) \
                     ON CONFLICT (txn_id) DO UPDATE SET category_id = excluded.category_id, model = excluded.model, \
                     created_at = excluded.created_at, reason = excluded.reason, over = NULL, \
                     note_seen = excluded.note_seen, facts_seen = excluded.facts_seen"
                ),
                params![o.id, c, reason, facts("", None, &mine)],
            )?;
        } else {
            // The picks do not agree any more: as if it was never asked.
            tx.execute(
                "DELETE FROM category_guess WHERE txn_id = ?1 AND rejected = '[]'",
                [&o.id],
            )?;
            tx.execute(
                "UPDATE category_guess SET category_id = NULL, reason = NULL, facts_seen = '' WHERE txn_id = ?1",
                [&o.id],
            )?;
        }
        changed.push(o.id);
    }
    if !changed.is_empty() {
        crate::derive::refresh_txns_in(tx, &changed)?;
    }
    Ok(changed)
}

/// Does this UPI id stand in the texts of several payees? Then it is a payment
/// company's, and says nothing about who was paid.
fn is_gateway(conn: &Connection, upi: &str) -> crate::Result<bool> {
    let who: BTreeSet<Option<String>> = conn
        .prepare_cached(
            "SELECT DISTINCT d.payee_id, t.text FROM txn t JOIN d_txn d ON d.txn_id = t.id \
             WHERE instr(lower(t.text), ?1) > 0",
        )?
        .query_map([upi], |r| Ok(payee_of(r.get(0)?, &r.get::<_, String>(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(who.len() >= GATEWAY)
}

/// [`from_past`] on its own, for payments that came before it was there.
pub fn use_past(conn: &Connection) -> crate::Result<usize> {
    let tx = crate::db::write_tx(conn)?;
    let n = from_past(&tx, None)?.len();
    tx.commit()?;
    Ok(n)
}

/// What there is to know about a payment, to see later whether it changed.
/// Only the user's words and picks and the bill: never an answer of the AI, so
/// that asking cannot give a reason to ask again.
fn facts(note: &str, bill: Option<&str>, picks: &BTreeSet<String>) -> String {
    json!([note, bill, picks]).to_string()
}

fn rows_of(conn: &Connection, which: &str, ids: Option<&str>) -> crate::Result<Vec<(Value, Ask)>> {
    let all = Ledger::load(conn)?;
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
           LEFT JOIN category cp ON cp.id = c.parent_id), \
          d.booked_on, \
          (SELECT json_extract(b.details, '$.time') FROM bill b WHERE b.txn_id = d.txn_id AND b.link_state = 'linked' \
           AND b.deleted_at IS NULL AND json_extract(b.details, '$.time') IS NOT NULL ORDER BY b.created_at LIMIT 1), \
          g.txn_id IS NOT NULL AND g.category_id IS NULL, g.facts_seen, \
          d.booked_on >= date('now', '-{NOTED_DAYS} days'), \
          coalesce(g.model = '{PAST}' AND g.category_id IS NOT NULL, 0), \
          (SELECT a.kind FROM account a WHERE a.id = t.account_id) \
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
            let bank = display::bank_code(inst.as_deref().unwrap_or(""));
            let remark = display::note(bank, &text);
            let id: String = r.get(0)?;
            let others = all.others(&id);
            let over: Option<String> = r.get(8)?;
            let note_now = note
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                // Filed by the owner's own choice: nobody typed a remark, so what stands there is
                // the bank's word ("Paid"), and it is no news to ask the model about.
                .unwrap_or(if r.get(19)? { "" } else { remark.trim() })
                .to_string();
            let rejected: String = r.get(13)?;
            let ask = Ask {
                over: over.clone(),
                note: note_now.clone(),
                asked: r
                    .get::<_, bool>(9)?
                    .then_some(r.get::<_, Option<String>>(10)?),
                no_reason: r.get(11)?,
                unanswered: r.get(16)?,
                rejected: rejected != "[]",
                facts: facts(&note_now, bill.as_deref(), &picks(&others)),
                facts_seen: r.get(17)?,
                recent: r.get(18)?,
            };
            let history: Vec<Value> = others
                .iter()
                .take(HISTORY)
                .map(|p| {
                    json!({"on": p.on, "amount_minor": p.amount,
                           "category": p.category.as_ref().map(|(_, name)| name),
                           "note": (!p.note.is_empty()).then_some(&p.note)})
                })
                .collect();
            let v = json!({
                "id": id,
                "amount_minor": r.get::<_, i64>(1)?,
                "on": r.get::<_, String>(14)?,
                "time": r.get::<_, Option<String>>(15)?,
                "history": history,
                "facts": ask.facts,
                "past": r.get::<_, bool>(19)?,
                "upi": display::upi_id(&text),
                // The kind of account (savings, credit_card, wallet...): a card is never paid "into".
                "account": r.get::<_, Option<String>>(20)?,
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
    let tx = crate::db::write_tx(conn)?;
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
        // The same when the user's pick for this payee filed it meanwhile.
        let past: bool = conn.query_row(
            "SELECT count(*) > 0 FROM category_guess WHERE txn_id = ?1 AND model = ?2 AND category_id IS NOT NULL",
            params![id, PAST],
            |r| r.get(0),
        )?;
        if past && row["past"] != json!(true) {
            continue;
        }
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
        let suggest = r["suggest"]
            .is_object()
            .then(|| r["suggest"].to_string())
            .filter(|j| j.len() <= 300);
        // No answer this time keeps an earlier one that is in use.
        conn.execute(
            &format!(
                "INSERT INTO category_guess (txn_id, category_id, model, created_at, reason, over, note_seen, facts_seen, suggest) \
                 VALUES (?1, ?2, ?3, {NOW}, ?4, ?5, ?6, ?7, ?8) \
                 ON CONFLICT (txn_id) DO UPDATE SET \
                 category_id = CASE WHEN excluded.category_id IS NULL AND excluded.suggest IS NOT NULL THEN NULL \
                   ELSE coalesce(excluded.category_id, category_id) END, \
                 reason = CASE WHEN excluded.category_id IS NULL AND excluded.suggest IS NULL AND category_id IS NOT NULL THEN coalesce(reason, '') ELSE excluded.reason END, \
                 created_at = CASE WHEN excluded.category_id IS NULL THEN created_at ELSE excluded.created_at END, \
                 model = CASE WHEN excluded.category_id IS NULL AND model = '{PAST}' THEN model ELSE excluded.model END, \
                 over = excluded.over, note_seen = excluded.note_seen, facts_seen = excluded.facts_seen, \
                 suggest = CASE WHEN excluded.category_id IS NULL AND excluded.suggest IS NULL THEN suggest ELSE excluded.suggest END"
            ),
            params![id, cid, model, reason, over, s(row, "note_now"), row["facts"].as_str(), suggest],
        )?;
        touched.push(id);
    }
    crate::derive::refresh_txns_in(conn, &touched)?;
    Ok(kept)
}

/// The user said no: the guess goes, and the payment is not asked about again
/// on our own while its note stays the same.
pub fn dismiss(conn: &Connection, ids: &[String]) -> crate::Result<()> {
    let tx = crate::db::write_tx(conn)?;
    for id in ids {
        tx.execute(
            "UPDATE category_guess SET rejected = CASE WHEN category_id IS NULL THEN rejected \
               ELSE json_insert(rejected, '$[#]', category_id) END, \
             reason = CASE WHEN category_id IS NULL THEN '' ELSE reason END, category_id = NULL, suggest = NULL \
             WHERE txn_id = ?1 AND (category_id IS NOT NULL OR suggest IS NOT NULL)",
            [id],
        )?;
    }
    crate::derive::refresh_txns_in(&tx, ids)?;
    tx.commit()?;
    Ok(())
}

/// Undo of [`dismiss`]: the guess said no to last comes back.
pub fn restore(conn: &Connection, ids: &[String]) -> crate::Result<()> {
    let tx = crate::db::write_tx(conn)?;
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
        // Only a new name, no listed category: nothing to accept ("Add and use" does it).
        if g.category_id.is_none() {
            continue;
        }
        ledger::txn_categorise(
            tx,
            &ledger::TxnCategorise {
                id: id.clone(),
                category_id: g.category_id,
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
    /// None: no listed category fits; only `suggest` names one.
    pub category_id: Option<String>,
    pub payee_id: Option<String>,
    pub model: String,
    /// Why the model picked it, in its own words ("" when it did not say).
    pub reason: String,
    pub created_at: String,
    /// The payment has another category, which stays until the user agrees.
    pub change: bool,
    /// A better category that is not there yet: `{category, subcategory, parent, icon}`.
    pub suggest: Option<Value>,
}

const COLS: &str = "g.txn_id, d.booked_on, t.text, d.amount_minor, g.category_id, d.payee_id, g.model, \
     coalesce(g.reason, ''), g.created_at, g.over IS NOT NULL, g.suggest";

const LIVE: &str = "FROM category_guess g JOIN d_txn d ON d.txn_id = g.txn_id AND d.line_no = 0 \
     JOIN txn t ON t.id = g.txn_id LEFT JOIN category c ON c.id = g.category_id \
     WHERE ((d.category_id IS NULL OR (d.cat_source = 'guess' AND NOT d.reviewed) \
      OR (g.over = d.category_id || ':' || d.cat_source AND g.category_id <> d.category_id)) \
     AND c.id IS NOT NULL AND c.archived_at IS NULL AND c.deleted_at IS NULL \
      OR g.category_id IS NULL AND g.suggest IS NOT NULL AND d.category_id IS NULL)";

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
        suggest: r
            .get::<_, Option<String>>(10)?
            .and_then(|j| serde_json::from_str(&j).ok()),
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
         WHERE g.reason <> '' AND (g.category_id = d.category_id AND (d.cat_source <> 'guess' OR d.reviewed) \
           OR g.category_id IS NULL AND g.suggest IS NULL AND g.rejected = '[]' AND d.category_id IS NULL) \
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

/// UPI payments that the AI looked at and found no clue for: only the user can
/// say what they are.
pub fn no_clue(conn: &Connection) -> crate::Result<Vec<String>> {
    let mut st = conn.prepare(
        "SELECT g.txn_id, t.rail, t.text FROM category_guess g JOIN d_txn d ON d.txn_id = g.txn_id AND d.line_no = 0 \
         JOIN txn t ON t.id = g.txn_id WHERE g.category_id IS NULL AND g.rejected = '[]' AND d.category_id IS NULL \
         ORDER BY d.booked_on DESC LIMIT 2000",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok((r.get(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?
        .collect::<Result<Vec<(String, String, String)>, _>>()?;
    Ok(rows
        .into_iter()
        .filter(|(_, rail, text)| display::is_upi(rail, text))
        .map(|(id, ..)| id)
        .collect())
}

/// How many payments could still be asked about.
pub fn n_open(conn: &Connection) -> crate::Result<usize> {
    Ok(candidates(conn, 10_000)?.len())
}
