//! The activity log: every saved change to payments, in words.
//!
//! Nothing new is stored. `command_log` (what was asked) and `history` (every row
//! change, old and new) are written for each command and never deleted; this reads
//! them. An undo is a new entry, and the entry it undid is marked.

use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

type Hist = (String, String, Option<String>, Option<String>, String);

/// Tables whose changes are about payments.
const TABLES: &[&str] = &[
    "txn",
    "txn_user",
    "txn_alloc",
    "split",
    "split_share",
    "bill",
    "transfer_link",
    "refund_link",
];

#[derive(Debug, Serialize)]
pub struct Entry {
    pub cmd_id: String,
    pub seq: i64,
    pub at: String,
    pub client: String,
    pub name: String,
    /// What changed, one line each.
    pub lines: Vec<String>,
    /// The payment it is about, when one.
    pub txn_id: Option<String>,
    /// A later undo took this back.
    pub undone: bool,
    /// This entry is an undo.
    pub is_undo: bool,
    /// Made by the person (web app or CLI), not by a fetch, an import or a scan.
    pub manual: bool,
}

fn obj(s: Option<String>) -> serde_json::Map<String, Value> {
    s.and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn short(s: &str) -> String {
    let t: String = s.chars().take(60).collect();
    if s.chars().count() > 60 {
        format!("{t}…")
    } else {
        t
    }
}

struct Names<'a> {
    conn: &'a Connection,
    cats: HashMap<String, String>,
    payees: HashMap<String, String>,
}

impl Names<'_> {
    fn cat(&mut self, id: &Value) -> String {
        let Some(id) = id.as_str() else {
            return "none".into();
        };
        if let Some(n) = self.cats.get(id) {
            return n.clone();
        }
        let n: String = self
            .conn
            .query_row(
                "SELECT CASE WHEN p.name IS NULL THEN c.name ELSE p.name || ' › ' || c.name END \
                 FROM category c LEFT JOIN category p ON p.id = c.parent_id WHERE c.id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| "a category".into());
        self.cats.insert(id.into(), n.clone());
        n
    }
    fn payee(&mut self, id: &Value) -> String {
        let Some(id) = id.as_str() else {
            return "none".into();
        };
        if let Some(n) = self.payees.get(id) {
            return n.clone();
        }
        let n: String = self
            .conn
            .query_row("SELECT name FROM payee WHERE id = ?1", [id], |r| r.get(0))
            .unwrap_or_else(|_| "a name".into());
        self.payees.insert(id.into(), n.clone());
        n
    }
}

/// The words for one history row. `None` when it says nothing a person cares about.
fn describe(
    n: &mut Names,
    tbl: &str,
    old: &serde_json::Map<String, Value>,
    new: &serde_json::Map<String, Value>,
) -> Vec<String> {
    let mut out = Vec::new();
    let changed = |k: &str| old.get(k) != new.get(k);
    let gone = new.get("deleted_at").is_some_and(|v| !v.is_null())
        && old.get("deleted_at").is_none_or(Value::is_null);
    match tbl {
        "txn_user" => {
            if changed("category_id") {
                let (a, b) = (
                    n.cat(old.get("category_id").unwrap_or(&Value::Null)),
                    n.cat(new.get("category_id").unwrap_or(&Value::Null)),
                );
                out.push(format!("Category: {a} → {b}"));
            }
            if changed("payee_id") {
                let b = n.payee(new.get("payee_id").unwrap_or(&Value::Null));
                out.push(format!("Name: {b}"));
            }
            if changed("note") {
                match new
                    .get("note")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    Some(t) => out.push(format!("Note: {}", short(t))),
                    None => out.push("Note removed".into()),
                }
            }
            if changed("flow") {
                out.push(format!(
                    "Kind: {}",
                    new.get("flow")
                        .and_then(Value::as_str)
                        .unwrap_or("automatic")
                ));
            }
            if changed("reviewed_at") && new.get("reviewed_at").is_some_and(|v| !v.is_null()) {
                out.push("Marked as reviewed".into());
            }
            if gone {
                out.push("Your edits removed".into());
            }
        }
        "txn_alloc" => out.push("Split into lines changed".into()),
        "split" => out.push(if gone {
            "Split removed".into()
        } else {
            "Split with people changed".into()
        }),
        "split_share" => {
            if changed("settled_at") && new.get("settled_at").is_some_and(|v| !v.is_null()) {
                out.push("A share was marked paid back".into());
            } else {
                out.push("A person's share changed".into());
            }
        }
        "bill" => {
            if changed("link_state") {
                let s = new.get("link_state").and_then(Value::as_str).unwrap_or("");
                out.push(match s {
                    "linked" => "Bill linked".into(),
                    "suggested" => "Bill suggested".into(),
                    "rejected" => "Bill unlinked".into(),
                    _ => "Bill link cleared".into(),
                });
            } else if gone {
                out.push("Bill removed".into());
            }
        }
        "transfer_link" => out.push(format!(
            "Transfer link: {}",
            new.get("state")
                .and_then(Value::as_str)
                .unwrap_or("changed")
        )),
        "refund_link" => out.push(format!(
            "Refund link: {}",
            new.get("state")
                .and_then(Value::as_str)
                .unwrap_or("changed")
        )),
        _ => {}
    }
    out
}

/// Newest first. `before`: only entries older than this sequence number.
/// `txn`: only entries about this payment.
pub fn list(
    conn: &Connection,
    before: Option<i64>,
    limit: usize,
    txn: Option<&str>,
    kind: &str,
) -> crate::Result<Vec<Entry>> {
    let limit = limit.clamp(1, 200);
    let undone: BTreeSet<String> = conn
        .prepare("SELECT json_extract(args, '$.target') FROM command_log WHERE name = 'undo' AND outcome = 'ok'")?
        .query_map([], |r| r.get::<_, Option<String>>(0))?
        .filter_map(|r| r.ok().flatten())
        .collect();
    let mut names = Names {
        conn,
        cats: HashMap::new(),
        payees: HashMap::new(),
    };
    let mut out: Vec<Entry> = Vec::new();
    let mut cursor = before.unwrap_or(i64::MAX);
    let mut cmds = conn.prepare_cached(
        "SELECT cmd_id, name, client, at, seq_from, seq_to FROM command_log \
         WHERE outcome = 'ok' AND seq_from IS NOT NULL AND seq_to < ?1 ORDER BY seq_to DESC LIMIT 200",
    )?;
    let mut rows = conn.prepare_cached(
        "SELECT tbl, op, old, new, row_key FROM history WHERE seq BETWEEN ?1 AND ?2 ORDER BY seq",
    )?;
    loop {
        let batch: Vec<(String, String, String, String, i64, i64)> = cmds
            .query_map([cursor], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })?
            .collect::<Result<_, _>>()?;
        if batch.is_empty() {
            break;
        }
        for (cmd_id, name, client, at, from, to) in &batch {
            cursor = *to;
            let hist: Vec<Hist> = rows
                .query_map(params![from, to], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })?
                .collect::<Result<_, _>>()?;
            let mut lines: Vec<String> = Vec::new();
            let mut txns: BTreeSet<String> = BTreeSet::new();
            let mut inserted = 0;
            for (tbl, op, old, new, key) in hist {
                if !TABLES.contains(&tbl.as_str()) {
                    continue;
                }
                let (o, nw) = (obj(old), obj(new));
                if tbl == "txn" {
                    if op == "insert" {
                        inserted += 1;
                    }
                    if let Some(k) = serde_json::from_str::<Value>(&key)
                        .ok()
                        .and_then(|k| k.get(0).and_then(Value::as_str).map(str::to_string))
                    {
                        txns.insert(k);
                    }
                    continue;
                }
                let t = nw
                    .get("txn_id")
                    .or_else(|| o.get("txn_id"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| {
                        (tbl == "split_share")
                            .then(|| {
                                nw.get("split_id")
                                    .or_else(|| o.get("split_id"))
                                    .and_then(Value::as_str)
                                    .map(str::to_string)
                            })
                            .flatten()
                            .and_then(|sid| {
                                conn.query_row(
                                    "SELECT txn_id FROM split WHERE id = ?1",
                                    [sid],
                                    |r| r.get::<_, String>(0),
                                )
                                .ok()
                            })
                    });
                if let Some(t) = t {
                    txns.insert(t);
                }
                for l in describe(&mut names, &tbl, &o, &nw) {
                    if !lines.contains(&l) {
                        lines.push(l);
                    }
                }
            }
            if inserted > 0 {
                lines.insert(
                    0,
                    format!(
                        "{inserted} payment{} added by a fetch",
                        if inserted == 1 { "" } else { "s" }
                    ),
                );
            }
            if lines.is_empty() {
                continue;
            }
            let manual = matches!(client.as_str(), "web" | "cli");
            if (kind == "manual" && !manual) || (kind == "auto" && manual) {
                continue;
            }
            if let Some(t) = txn
                && !txns.contains(t)
            {
                continue;
            }
            out.push(Entry {
                cmd_id: cmd_id.clone(),
                seq: *to,
                at: at.clone(),
                client: client.clone(),
                name: name.clone(),
                lines,
                txn_id: (txns.len() == 1)
                    .then(|| txns.iter().next().cloned())
                    .flatten(),
                undone: undone.contains(cmd_id),
                is_undo: name == "undo",
                manual,
            });
            if out.len() >= limit {
                return Ok(out);
            }
        }
    }
    Ok(out)
}
