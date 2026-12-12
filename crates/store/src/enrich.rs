//! Enrich lookups: the payments an old app's row may be (read only).

use crate::Result;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

/// Payments of one account (bank, kind, last4) with this signed amount and a
/// date within `days` of `date`, nearest first, with what they hold now.
pub fn find(
    conn: &Connection,
    bank: &str,
    kind: &str,
    last4: Option<&str>,
    date: &str,
    amount_minor: i64,
    days: i64,
) -> Result<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT t.id, t.booked_on, t.text, d.category_id, d.cat_source, d.payee_id, u.note, \
                 (SELECT count(*) FROM bill b WHERE b.txn_id = t.id AND b.deleted_at IS NULL), \
                 (SELECT count(*) FROM split s WHERE s.txn_id = t.id AND s.deleted_at IS NULL), \
                 abs(julianday(t.booked_on) - julianday(?4)) AS gap \
                 FROM txn t JOIN account a ON a.id = t.account_id \
                 LEFT JOIN d_txn d ON d.txn_id = t.id \
                 AND d.line_no = (SELECT min(x.line_no) FROM d_txn x WHERE x.txn_id = t.id) \
                 LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
                 WHERE t.deleted_at IS NULL AND t.status <> 'void' \
                 AND lower(coalesce(a.institution, '') || ' ' || a.name) LIKE '%' || ?1 || '%' \
                 AND a.kind = ?2 AND (?3 IS NULL OR a.last4 = ?3) \
                 AND t.amount_minor = ?5 AND gap <= ?6 \
                 ORDER BY gap, t.booked_on LIMIT 10",
    )?;
    let rows = st.query_map(
        params![bank.to_lowercase(), kind, last4, date, amount_minor, days],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "date": r.get::<_, String>(1)?,
                "text": r.get::<_, String>(2)?,
                "category_id": r.get::<_, Option<String>>(3)?,
                "cat_source": r.get::<_, Option<String>>(4)?,
                "payee_id": r.get::<_, Option<String>>(5)?,
                "note": r.get::<_, Option<String>>(6)?,
                "bills": r.get::<_, i64>(7)?,
                "split": r.get::<_, i64>(8)? > 0,
            }))
        },
    )?;
    let mut rows = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    // Each bill on it: its import key (set by an import) and whether it holds content.
    let mut bills = conn.prepare(
        "SELECT id, json_extract(details, '$.import_key'), details IS NOT NULL OR merchant IS NOT NULL \
         FROM bill WHERE txn_id = ?1 AND deleted_at IS NULL ORDER BY created_at",
    )?;
    // Each person's share: its id (for split.settle), name and paid-back state.
    let mut shares = conn.prepare(
        "SELECT sh.id, p.name, sh.settled_at IS NOT NULL FROM split s \
         JOIN split_share sh ON sh.split_id = s.id AND sh.deleted_at IS NULL \
         JOIN person p ON p.id = sh.person_id \
         WHERE s.txn_id = ?1 AND s.deleted_at IS NULL",
    )?;
    for r in &mut rows {
        let id = r["id"].as_str().unwrap_or_default().to_string();
        let sl = shares
            .query_map([&id], |b| {
                Ok(json!({
                    "id": b.get::<_, String>(0)?,
                    "name": b.get::<_, String>(1)?,
                    "settled": b.get::<_, bool>(2)?,
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        r["shares"] = json!(sl);
        let list = bills
            .query_map([&id], |b| {
                Ok(json!({
                    "id": b.get::<_, String>(0)?,
                    "import_key": b.get::<_, Option<String>>(1)?,
                    "read": b.get::<_, bool>(2)?,
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        r["bill_list"] = json!(list);
    }
    Ok(rows)
}
