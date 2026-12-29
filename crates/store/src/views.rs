//! Read models for the web app. Plain structs, serialised as JSON by the server.
//! Every figure is a sum from the derived tables; ratios are left to the reader
//! (`docs/DATA-MODEL.md` R5, R7).

use crate::Result;
use pennywise_core::calendar::{Date, Month};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct CardView {
    pub limit_minor: Option<i64>,
    pub statement_day: Option<i64>,
    pub due_day: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct AccountView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub class: String,
    pub tracking: String,
    pub purpose: String,
    pub institution: Option<String>,
    pub last4: Option<String>,
    /// Card network: visa, mastercard, rupay, amex, diners.
    pub network: Option<String>,
    pub opening_minor: i64,
    pub opening_date: String,
    pub min_balance_minor: Option<i64>,
    pub archived: bool,
    /// The figure to show: a card's is the bank's own (`card::balance`).
    pub balance_minor: i64,
    pub last_txn_on: Option<String>,
    /// When a fetch last read this account's bank (UTC).
    pub fetched_at: Option<String>,
    pub reading_minor: Option<i64>,
    pub reading_on: Option<String>,
    pub gap_minor: Option<i64>,
    pub card: Option<CardView>,
    pub updated_at: String,
    /// Checked against the bank and locked up to a day.
    pub lock: Option<crate::lock::LockView>,
}

pub fn accounts(conn: &Connection) -> Result<Vec<AccountView>> {
    let mut st = conn.prepare(
        "SELECT a.id, a.name, a.kind, a.class, a.tracking, a.purpose, a.institution, a.last4, \
         a.opening_minor, a.opening_date, a.min_balance_minor, a.archived_at IS NOT NULL, \
         coalesce(b.ledger_minor, a.opening_minor), b.last_txn_on, b.reading_minor, b.reading_on, \
         b.gap_minor, c.account_id IS NOT NULL, c.limit_minor, c.statement_day, c.due_day, a.updated_at, a.network, \
         (SELECT max(r.started_at) FROM import_run r JOIN connector_account ca ON ca.connector_id = r.connector_id \
           WHERE ca.account_id = a.id AND ca.deleted_at IS NULL AND r.deleted_at IS NULL \
           AND coalesce(r.notes, '') NOT LIKE '%copied from Pennywise 1%') \
         FROM account a LEFT JOIN d_balance b ON b.account_id = a.id \
         LEFT JOIN card_terms c ON c.account_id = a.id AND c.deleted_at IS NULL \
         WHERE a.deleted_at IS NULL ORDER BY a.archived_at IS NOT NULL, a.sort, a.id",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok(AccountView {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                class: r.get(3)?,
                tracking: r.get(4)?,
                purpose: r.get(5)?,
                institution: r.get(6)?,
                last4: r.get(7)?,
                network: r.get(22)?,
                opening_minor: r.get(8)?,
                opening_date: r.get(9)?,
                min_balance_minor: r.get(10)?,
                archived: r.get(11)?,
                balance_minor: r.get(12)?,
                last_txn_on: r.get(13)?,
                fetched_at: r.get(23)?,
                reading_minor: r.get(14)?,
                reading_on: r.get(15)?,
                gap_minor: r.get(16)?,
                card: if r.get::<_, bool>(17)? {
                    Some(CardView {
                        limit_minor: r.get(18)?,
                        statement_day: r.get(19)?,
                        due_day: r.get(20)?,
                    })
                } else {
                    None
                },
                updated_at: r.get(21)?,
                lock: None,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut rows = rows;
    for a in &mut rows {
        a.lock = crate::lock::of_account(conn, &a.id)?;
        a.balance_minor =
            crate::card::balance_of(conn, &a.id, &a.kind, a.balance_minor, a.gap_minor)?;
    }
    Ok(rows)
}

#[derive(Debug, Serialize)]
pub struct CategoryView {
    pub id: String,
    pub key: Option<String>,
    pub parent_id: Option<String>,
    pub name: String,
    pub flow: String,
    pub nature: Option<String>,
    pub fixity: Option<String>,
    pub group: String,
    pub color: Option<String>,
    pub sort: i64,
    pub archived: bool,
    pub icon: Option<String>,
}

/// Every live category, parents before children.
pub fn categories(conn: &Connection) -> Result<Vec<CategoryView>> {
    let mut st = conn.prepare(
        "SELECT c.id, c.key, c.parent_id, c.name, c.flow_default, c.nature, c.fixity, c.report_group, \
         c.color, c.sort, c.archived_at IS NOT NULL, c.icon \
         FROM category c LEFT JOIN category p ON p.id = c.parent_id \
         WHERE c.deleted_at IS NULL \
         ORDER BY coalesce(p.sort, c.sort), coalesce(p.id, c.id), c.parent_id IS NOT NULL, c.sort, c.name",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok(CategoryView {
                id: r.get(0)?,
                key: r.get(1)?,
                parent_id: r.get(2)?,
                name: r.get(3)?,
                flow: r.get(4)?,
                nature: r.get(5)?,
                fixity: r.get(6)?,
                group: r.get(7)?,
                color: r.get(8)?,
                sort: r.get(9)?,
                archived: r.get(10)?,
                icon: r.get(11)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The name and remark a row shows. A payee name the user changed wins over
/// the narration's counterparty.
pub fn shown_name(bank: &str, text: &str, payee: Option<&str>) -> (Option<String>, String) {
    let s = pennywise_core::display::shown(bank, text);
    let auto = pennywise_core::payee::parse(text).map(|p| p.name);
    let renamed = payee.is_some_and(|p| Some(p) != auto.as_deref());
    let name = if renamed {
        payee.map(str::to_string)
    } else {
        s.name
    };
    (name, s.remark)
}

fn with_shown(mut r: TxnRow) -> TxnRow {
    let (name, remark) = shown_name(&r.bank, &r.text, r.payee.as_deref());
    r.name = name;
    r.remark = remark;
    r
}

#[derive(Debug, Default)]
pub struct TxnFilter {
    pub month: Option<Month>,
    pub account_id: Option<String>,
    /// A category or any of its children.
    pub category_id: Option<String>,
    pub q: Option<String>,
    /// Only payments that still need a category.
    pub to_review: bool,
    /// Only payments with a transfer suggestion waiting for the user.
    pub transfer_suggested: bool,
    /// Only open refund work: suggested refunds and purchases waiting for one.
    pub refund_open: bool,
    /// Only likely copies of another payment.
    pub duplicates: bool,
    /// Days from and to (inclusive), `YYYY-MM-DD`.
    pub from: Option<String>,
    pub to: Option<String>,
    /// Smallest and largest size (paise, sign ignored).
    pub min_minor: Option<i64>,
    pub max_minor: Option<i64>,
    /// "in" or "out".
    pub dir: Option<String>,
    /// Keyset cursor: rows strictly older than (booked_on, id).
    pub before: Option<(String, String)>,
    pub limit: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct TxnRow {
    pub id: String,
    pub account_id: String,
    pub booked_on: String,
    pub amount_minor: i64,
    pub text: String,
    pub status: String,
    pub origin: String,
    /// The single line's category; `None` when split or uncategorised.
    pub category_id: Option<String>,
    /// `None`: money in nobody classified yet (not counted).
    pub flow: Option<String>,
    pub cat_source: Option<String>,
    pub split_lines: i64,
    /// My spending by category, largest first, when it is in more than one: (category id, paise).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<(Option<String>, i64)>,
    pub note: Option<String>,
    pub to_review: bool,
    /// The payment's transfer, unless the user said it is not one.
    pub transfer: Option<TransferTag>,
    /// suggested (a refund waits for a yes), linked (a refund), pending (a
    /// purchase waits for its refund), refunded (a purchase with refunds).
    pub refund: Option<String>,
    /// For money that came back: the payment it belongs to (or may belong to).
    pub refund_of: Option<String>,
    /// Likely a copy of another payment.
    pub dup: bool,
    /// That other payment.
    pub dup_of: Option<String>,
    /// The payee's name, when the narration names one.
    pub payee: Option<String>,
    /// What the row shows: a name the user gave the payee, else the
    /// counterparty read from the narration (the widget's rules), else the payee.
    pub name: Option<String>,
    /// The payer's own remark from the narration ("" when it says nothing).
    pub remark: String,
    /// How the money moved (upi, neft, card_pos, ...).
    pub rail: String,
    /// For a payment split with people: my part's category.
    pub my_category_id: Option<String>,
    /// The people it is split with.
    pub people: Vec<String>,
    /// The category of its linked receipt, only when the payment has none of its own
    /// (shown on the row; it never counts as spending).
    pub bill_category_id: Option<String>,
    /// Its payee has a live recurring series.
    pub recurring: bool,
    /// The bank code of its account (SBI, HDFC, AXIS, ICICI or "").
    #[serde(skip)]
    pub bank: String,
    /// Bills linked to it (or suggested for it).
    pub bills: i64,
    /// In a checked and locked period of its account.
    pub locked: bool,
    /// When a fetch added it, for the first half hour: the row says "New" until then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TransferTag {
    pub id: String,
    pub kind: String,
    /// linked or suggested.
    pub state: String,
    pub certainty: i64,
    /// auto or user.
    pub source: String,
    /// The other side's account, when the other side is a payment we hold.
    pub peer_account_id: Option<String>,
    /// A card bill whose card side is not here: the card it went to, as far as the payment tells.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub went: Option<crate::transfer::Went>,
}

fn like(q: &str) -> String {
    let mut s = String::from("%");
    for c in q.trim().to_lowercase().chars() {
        if matches!(c, '%' | '_' | '\\') {
            s.push('\\');
        }
        s.push(c);
    }
    s.push('%');
    s
}

pub fn txns(conn: &Connection, f: &TxnFilter) -> Result<Vec<TxnRow>> {
    let (from, to) = match f.month {
        Some(m) => (Some(m.first().to_string()), Some(m.last().to_string())),
        None => (None, None),
    };
    let q = f.q.as_deref().filter(|q| !q.trim().is_empty()).map(like);
    // A search that is an amount ("3,200", "1.5l", "2k") also finds payments of
    // that size.
    let q_amount =
        f.q.as_deref()
            .filter(|s| s.chars().any(|c| c.is_ascii_digit()))
            .and_then(|s| pennywise_core::money::parse_typed(s).ok())
            .map(i64::abs)
            .filter(|a| *a > 0);
    let dir = match f.dir.as_deref() {
        Some("in") => 1,
        Some("out") => -1,
        _ => 0,
    };
    let (bd, bid) = match &f.before {
        Some((d, i)) => (Some(d.clone()), Some(i.clone())),
        None => (None, None),
    };
    let limit = f.limit.unwrap_or(100).clamp(1, 500);
    let sql = "SELECT t.id, t.account_id, t.booked_on, t.amount_minor, t.text, t.status, t.origin, \
         d0.category_id, d0.flow, d0.cat_source, \
         (SELECT count(*) FROM d_txn d WHERE d.txn_id = t.id AND d.line_no > 0), u.note, \
         EXISTS (SELECT 1 FROM d_txn d WHERE d.txn_id = t.id AND d.category_id IS NULL AND d.reviewed = 0 \
          AND coalesce(d.flow, '') <> 'lent'), \
         l.id, l.kind, l.state, l.certainty, \
         (SELECT o.account_id FROM txn o WHERE o.id = CASE WHEN l.out_txn_id = t.id THEN l.in_txn_id ELSE l.out_txn_id END), \
         (SELECT CASE WHEN f.refund_txn_id = t.id THEN f.state \
                      WHEN f.state = 'pending' THEN 'pending' ELSE 'refunded' END \
          FROM refund_link f WHERE f.deleted_at IS NULL \
          AND ((f.refund_txn_id = t.id AND f.state IN ('linked', 'suggested', 'rejected')) \
               OR (f.purchase_txn_id = t.id AND f.state IN ('linked', 'pending'))) \
          ORDER BY f.state = 'pending' DESC, f.state = 'rejected' LIMIT 1), \
         CASE WHEN coalesce(u.dup_ok, 0) = 0 THEN (DUP LIMIT 1) END AS dup_of, \
         (SELECT p.name FROM payee p WHERE p.id = d0.payee_id), \
         (SELECT count(*) FROM bill b WHERE b.txn_id = t.id AND b.deleted_at IS NULL \
          AND b.link_state IN ('linked', 'suggested')), \
         NOT (LOCKFREE), \
         (SELECT coalesce(a.institution, a.name) FROM account a WHERE a.id = t.account_id), \
         t.rail, \
         (SELECT d.category_id FROM d_txn d WHERE d.txn_id = t.id AND coalesce(d.flow, '') <> 'lent' \
          AND d.category_id IS NOT NULL ORDER BY d.line_no LIMIT 1), \
         (SELECT group_concat(p.name, '\u{1f}') FROM split sp JOIN split_share ss ON ss.split_id = sp.id \
          AND ss.deleted_at IS NULL JOIN person p ON p.id = ss.person_id \
          WHERE sp.txn_id = t.id AND sp.deleted_at IS NULL), \
         EXISTS (SELECT 1 FROM recurring rc WHERE rc.payee_id = d0.payee_id AND rc.deleted_at IS NULL \
          AND rc.ended_on IS NULL), l.source AS link_source, \
         (SELECT f.purchase_txn_id FROM refund_link f WHERE f.refund_txn_id = t.id AND f.deleted_at IS NULL \
          AND f.state IN ('linked', 'suggested') LIMIT 1) AS refund_of, \
         CASE WHEN t.origin = 'import' AND t.created_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-30 minutes') \
          THEN t.created_at END AS added_at \
         FROM txn t \
         LEFT JOIN transfer_link l ON l.deleted_at IS NULL AND l.state <> 'rejected' \
              AND (l.out_txn_id = t.id OR l.in_txn_id = t.id) \
         LEFT JOIN d_txn d0 ON d0.txn_id = t.id AND d0.line_no = (SELECT min(x.line_no) FROM d_txn x WHERE x.txn_id = t.id) \
         LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' \
         AND (?1 IS NULL OR t.booked_on BETWEEN ?1 AND ?2) \
         AND (?3 IS NULL OR t.account_id = ?3) \
         AND (?4 IS NULL OR EXISTS (SELECT 1 FROM d_txn d LEFT JOIN category c ON c.id = d.category_id \
              WHERE d.txn_id = t.id AND (d.category_id = ?4 OR c.parent_id = ?4))) \
         AND (?5 IS NULL OR abs(t.amount_minor) = ?18 \
              OR EXISTS (SELECT 1 FROM d_txn d WHERE d.txn_id = t.id AND d.search LIKE ?5 ESCAPE '\\')) \
         AND (?13 IS NULL OR t.booked_on >= ?13) AND (?14 IS NULL OR t.booked_on <= ?14) \
         AND (?15 IS NULL OR abs(t.amount_minor) >= ?15) AND (?16 IS NULL OR abs(t.amount_minor) <= ?16) \
         AND (?17 = 0 OR (?17 > 0 AND t.amount_minor > 0) OR (?17 < 0 AND t.amount_minor < 0)) \
         AND (?6 = 0 OR EXISTS (SELECT 1 FROM d_txn d WHERE d.txn_id = t.id AND d.category_id IS NULL AND d.reviewed = 0 \
              AND coalesce(d.flow, '') <> 'lent')) \
         AND (?7 IS NULL OR (t.booked_on, t.id) < (?7, ?8)) \
         AND (?10 = 0 OR l.state = 'suggested') \
         AND (?11 = 0 OR EXISTS (SELECT 1 FROM refund_link f WHERE f.deleted_at IS NULL \
              AND ((f.refund_txn_id = t.id AND f.state = 'suggested') \
                   OR (f.purchase_txn_id = t.id AND f.state = 'pending')))) \
         AND (?12 = 0 OR (coalesce(u.dup_ok, 0) = 0 AND t.status <> 'void' AND EXISTS (DUP))) \
         ORDER BY t.booked_on DESC, t.id DESC LIMIT ?9"
        .replace("DUP", &crate::refund::copies_of_t_sql())
        .replace("LOCKFREE", crate::lock::NOT_LOCKED);
    let went = crate::transfer::went(conn)?;
    let mut st = conn.prepare_cached(&sql)?;
    let rows = st
        .query_map(
            params![
                from,
                to,
                f.account_id,
                f.category_id,
                q,
                f.to_review,
                bd,
                bid,
                limit,
                f.transfer_suggested,
                f.refund_open,
                f.duplicates,
                f.from,
                f.to,
                f.min_minor,
                f.max_minor,
                dir,
                q_amount
            ],
            |r| {
                Ok(TxnRow {
                    id: r.get(0)?,
                    account_id: r.get(1)?,
                    booked_on: r.get(2)?,
                    amount_minor: r.get(3)?,
                    text: r.get(4)?,
                    status: r.get(5)?,
                    origin: r.get(6)?,
                    category_id: r.get(7)?,
                    flow: r.get(8)?,
                    cat_source: r.get(9)?,
                    split_lines: r.get(10)?,
                    parts: Vec::new(),
                    note: r.get(11)?,
                    to_review: r.get(12)?,
                    transfer: match r.get::<_, Option<String>>(13)? {
                        Some(id) => Some(TransferTag {
                            went: went.get(&r.get::<_, String>(0)?).cloned(),
                            id,
                            kind: r.get(14)?,
                            state: r.get(15)?,
                            certainty: r.get(16)?,
                            source: r.get("link_source")?,
                            peer_account_id: r.get(17)?,
                        }),
                        None => None,
                    },
                    refund: r.get(18)?,
                    refund_of: r.get("refund_of")?,
                    dup: r.get::<_, Option<String>>(19)?.is_some(),
                    dup_of: r.get(19)?,
                    payee: r.get(20)?,
                    name: None,
                    remark: String::new(),
                    bills: r.get(21)?,
                    locked: r.get(22)?,
                    bank: pennywise_core::display::bank_code(&r.get::<_, String>(23)?).to_string(),
                    rail: r.get(24)?,
                    my_category_id: r.get(25)?,
                    people: r
                        .get::<_, Option<String>>(26)?
                        .map(|s| s.split('\u{1f}').map(str::to_string).collect())
                        .unwrap_or_default(),
                    recurring: r.get(27)?,
                    added_at: r.get("added_at")?,
                    bill_category_id: None,
                })
            },
        )?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut rows: Vec<TxnRow> = rows.into_iter().map(with_shown).collect();
    let mut parts = conn.prepare_cached(
        "SELECT category_id, -sum(amount_minor) FROM d_txn WHERE txn_id = ?1 AND coalesce(flow, '') <> 'lent' \
         GROUP BY category_id ORDER BY 2 DESC, min(line_no)",
    )?;
    for r in rows
        .iter_mut()
        .filter(|r| r.split_lines > 0 && r.amount_minor < 0)
    {
        let by = parts
            .query_map([&r.id], |x| Ok((x.get(0)?, x.get(1)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if by.len() > 1 {
            r.parts = by;
        }
    }
    drop(parts);
    for r in rows.iter_mut().filter(|r| r.bills > 0) {
        let own = if r.split_lines > 0 {
            &r.my_category_id
        } else {
            &r.category_id
        };
        if own.is_none() {
            r.bill_category_id = crate::derive::bill_category(conn, &r.id).ok().flatten();
        }
    }
    Ok(rows)
}

#[derive(Debug, Serialize)]
pub struct LineView {
    pub line_no: i64,
    pub amount_minor: i64,
    pub category_id: Option<String>,
    pub flow: Option<String>,
    pub cat_source: String,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct HistoryEntry {
    pub cmd_id: String,
    pub name: String,
    pub client: String,
    pub at: String,
}

#[derive(Debug, Serialize)]
pub struct TxnDetail {
    pub id: String,
    pub account_id: String,
    pub booked_on: String,
    pub value_on: Option<String>,
    pub amount_minor: i64,
    pub rail: String,
    pub status: String,
    pub text: String,
    pub origin: String,
    pub updated_at: String,
    pub category_id: Option<String>,
    pub flow: Option<String>,
    pub note: Option<String>,
    pub reviewed: bool,
    /// Derived lines (one, or one per split line), as counted.
    pub lines: Vec<LineView>,
    /// The commands that changed this payment, oldest first.
    pub history: Vec<HistoryEntry>,
    /// Its transfer and the other side, unless the user said it is not one.
    pub transfer: Option<crate::transfer::TransferView>,
    /// Its refunds (or the purchase it refunds) and the payments it may copy.
    pub refund: crate::refund::RefundView,
    /// Its payee and the payee's category rule.
    pub payee: Option<PayeeTag>,
    /// What the sheet shows as the title (see [`shown_name`]).
    pub name: Option<String>,
    /// The payer's remark from the narration.
    pub remark: String,
    /// Its bills (linked or suggested).
    pub bills: Vec<crate::bill::BillView>,
    /// Split with people.
    pub split: Option<crate::split::SplitView>,
    /// The local model's category guess, while it waits for the user.
    pub guess: Option<crate::guess::Guess>,
    /// The account balance the bank printed after this payment.
    pub balance_after_minor: Option<i64>,
    /// The recurring payment this belongs to (by its payee), if any.
    pub recurring: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PayeeTag {
    pub id: String,
    pub name: String,
    pub category_id: Option<String>,
}

pub fn txn(conn: &Connection, id: &str) -> Result<Option<TxnDetail>> {
    type Head = (
        String,
        String,
        Option<String>,
        i64,
        String,
        String,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        bool,
        bool,
    );
    let head: Option<Head> = conn
        .query_row(
            "SELECT t.account_id, t.booked_on, t.value_on, t.amount_minor, t.rail, t.status, t.text, \
             t.origin, t.updated_at, u.category_id, u.flow, u.note, u.reviewed_at IS NOT NULL, \
             coalesce(u.dup_ok, 0) = 1 \
             FROM txn t LEFT JOIN txn_user u ON u.txn_id = t.id AND u.deleted_at IS NULL \
             WHERE t.id = ?1 AND t.deleted_at IS NULL",
            [id],
            |r| {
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
                    r.get(11)?,
                    r.get::<_, Option<bool>>(12)?.unwrap_or(false),
                    r.get(13)?,
                ))
            },
        )
        .optional()?;
    let Some((
        account_id,
        booked_on,
        value_on,
        amount,
        rail,
        status,
        text,
        origin,
        updated_at,
        cat,
        flow,
        note,
        reviewed,
        dup_ok,
    )) = head
    else {
        return Ok(None);
    };
    let mut st = conn.prepare(
        "SELECT d.line_no, d.amount_minor, d.category_id, d.flow, d.cat_source, a.note FROM d_txn d \
         LEFT JOIN txn_alloc a ON a.txn_id = d.txn_id AND a.line_no = d.line_no AND a.deleted_at IS NULL \
         WHERE d.txn_id = ?1 ORDER BY d.line_no",
    )?;
    let lines = st
        .query_map([id], |r| {
            Ok(LineView {
                line_no: r.get(0)?,
                amount_minor: r.get(1)?,
                category_id: r.get(2)?,
                flow: r.get(3)?,
                cat_source: r.get(4)?,
                note: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut st = conn.prepare(
        "SELECT h.cmd_id, c.name, c.client, c.at FROM history h \
         JOIN command_log c ON c.cmd_id = h.cmd_id \
         WHERE (h.tbl IN ('txn', 'txn_user') AND h.row_key = json_array(?1)) \
            OR (h.tbl = 'txn_alloc' AND json_extract(coalesce(h.new, h.old), '$.txn_id') = ?1) \
            OR (h.tbl = 'refund_link' AND (c.name LIKE 'refund.%' OR c.name LIKE 'txn.%') \
                AND ?1 IN (json_extract(coalesce(h.new, h.old), '$.purchase_txn_id'), \
                           json_extract(coalesce(h.new, h.old), '$.refund_txn_id'))) \
            OR (h.tbl = 'transfer_link' AND c.name LIKE 'transfer.%' \
                AND ?1 IN (json_extract(coalesce(h.new, h.old), '$.out_txn_id'), \
                           json_extract(coalesce(h.new, h.old), '$.in_txn_id'))) \
         GROUP BY h.cmd_id ORDER BY min(h.seq)",
    )?;
    let history = st
        .query_map([id], |r| {
            Ok(HistoryEntry {
                cmd_id: r.get(0)?,
                name: r.get(1)?,
                client: r.get(2)?,
                at: r.get(3)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let payee_tag: Option<PayeeTag> = conn
        .query_row(
            "SELECT p.id, p.name, p.category_id FROM d_txn d JOIN payee p ON p.id = d.payee_id \
                 WHERE d.txn_id = ?1 ORDER BY d.line_no LIMIT 1",
            [id],
            |r| {
                Ok(PayeeTag {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    category_id: r.get(2)?,
                })
            },
        )
        .optional()?;
    let inst: String = conn.query_row(
        "SELECT coalesce(institution, name) FROM account WHERE id = ?1",
        [&account_id],
        |r| r.get(0),
    )?;
    let (shown, remark) = shown_name(
        pennywise_core::display::bank_code(&inst),
        &text,
        payee_tag.as_ref().map(|p| p.name.as_str()),
    );
    Ok(Some(TxnDetail {
        id: id.to_string(),
        account_id,
        booked_on,
        value_on,
        amount_minor: amount,
        rail,
        status,
        text,
        origin,
        updated_at,
        category_id: cat,
        flow,
        note,
        reviewed,
        lines,
        history,
        transfer: crate::transfer::of_txn(conn, id)?,
        refund: crate::refund::of_txn(conn, id, amount, dup_ok)?,
        bills: crate::bill::of_txn(conn, id)?,
        split: crate::split::of_txn(conn, id, amount)?,
        guess: crate::guess::of_txn(conn, id)?,
        balance_after_minor: conn
            .query_row(
                "SELECT balance_minor FROM observation WHERE txn_id = ?1 AND deleted_at IS NULL \
                 AND balance_minor IS NOT NULL ORDER BY created_at DESC LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .optional()?,
        recurring: match payee_tag.as_ref() {
            Some(p) => conn
                .query_row(
                    "SELECT name FROM recurring WHERE payee_id = ?1 AND deleted_at IS NULL LIMIT 1",
                    [&p.id],
                    |r| r.get(0),
                )
                .optional()?,
            None => None,
        },
        name: shown,
        remark,
        payee: payee_tag,
    }))
}

#[derive(Debug, Serialize)]
pub struct CategoryTotal {
    /// Top-level category; `None` is "no category".
    pub category_id: Option<String>,
    pub name: String,
    pub color: Option<String>,
    pub income_minor: i64,
    pub expense_minor: i64,
    pub moved_minor: i64,
    pub n: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct MonthView {
    pub month: String,
    pub income_minor: i64,
    pub expense_minor: i64,
    pub refund_minor: i64,
    pub essential_minor: i64,
    pub discretionary_minor: i64,
    pub fixed_minor: i64,
    pub variable_minor: i64,
    pub moved_minor: i64,
    pub unclassified_in_minor: i64,
    pub n_txn: i64,
    pub n_uncategorised: i64,
    pub n_unclassified_in: i64,
    pub n_to_review: i64,
    /// R7: sums of user-typed and bank facts.
    pub basis: &'static str,
    pub categories: Vec<CategoryTotal>,
}

pub fn month(conn: &Connection, m: Month) -> Result<MonthView> {
    let key = m.to_string();
    let mut v = conn
        .query_row(
            "SELECT income_minor, expense_minor, refund_minor, essential_minor, discretionary_minor, \
             fixed_minor, variable_minor, moved_minor, unclassified_in_minor, n_txn, n_uncategorised, \
             n_unclassified_in, n_to_review FROM d_month WHERE month = ?1",
            [&key],
            |r| {
                Ok(MonthView {
                    month: key.clone(),
                    income_minor: r.get(0)?,
                    expense_minor: r.get(1)?,
                    refund_minor: r.get(2)?,
                    essential_minor: r.get(3)?,
                    discretionary_minor: r.get(4)?,
                    fixed_minor: r.get(5)?,
                    variable_minor: r.get(6)?,
                    moved_minor: r.get(7)?,
                    unclassified_in_minor: r.get(8)?,
                    n_txn: r.get(9)?,
                    n_uncategorised: r.get(10)?,
                    n_unclassified_in: r.get(11)?,
                    n_to_review: r.get(12)?,
                    basis: "derived",
                    categories: vec![],
                })
            },
        )
        .optional()?
        .unwrap_or(MonthView {
            month: key.clone(),
            basis: "derived",
            ..MonthView::default()
        });
    let mut st = conn.prepare(
        "SELECT x.top, coalesce(t.name, 'No category'), t.color, x.i, x.e, x.m, x.n FROM \
         (SELECT CASE WHEN m.category_id = '' THEN NULL ELSE coalesce(c.parent_id, c.id) END AS top, \
           sum(m.income_minor) i, sum(m.expense_minor) e, sum(m.moved_minor) m, sum(m.n) n \
          FROM d_month_category m LEFT JOIN category c ON c.id = m.category_id \
          WHERE m.month = ?1 GROUP BY top) x \
         LEFT JOIN category t ON t.id = x.top \
         ORDER BY x.e DESC, x.i DESC",
    )?;
    v.categories = st
        .query_map([&key], |r| {
            Ok(CategoryTotal {
                category_id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                income_minor: r.get(3)?,
                expense_minor: r.get(4)?,
                moved_minor: r.get(5)?,
                n: r.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(v)
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub month: MonthView,
    pub accounts: Vec<AccountView>,
    pub recent: Vec<TxnRow>,
    /// Payments in any month that still need a category.
    pub to_review: i64,
    /// Transfer suggestions waiting for the user.
    pub transfers_suggested: i64,
    /// Refund suggestions waiting for the user.
    pub refunds_suggested: i64,
    /// Payments that are likely copies of another.
    pub duplicates: i64,
    pub fy_start_month: u8,
    /// Spending this month on trips (name, amount), counted apart from everyday spending.
    pub trips: Vec<(String, i64)>,
}

/// Everything the Home screen shows, in one read.
pub fn overview(conn: &Connection, m: Month) -> Result<Overview> {
    let to_review: i64 = conn.query_row(
        "SELECT count(DISTINCT txn_id) FROM d_txn WHERE category_id IS NULL AND reviewed = 0 \
         AND coalesce(flow, '') <> 'lent'",
        [],
        |r| r.get(0),
    )?;
    let (refunds_suggested, duplicates) = crate::refund::open_counts(conn)?;
    Ok(Overview {
        transfers_suggested: crate::transfer::suggested_count(conn)?,
        refunds_suggested,
        duplicates,
        month: month(conn, m)?,
        accounts: accounts(conn)?
            .into_iter()
            .filter(|a| !a.archived)
            .collect(),
        recent: txns(
            conn,
            &TxnFilter {
                limit: Some(8),
                ..TxnFilter::default()
            },
        )?,
        to_review,
        fy_start_month: crate::derive::fy_start_month(conn)?,
        trips: crate::trip::month_spent(conn, &m.to_string())?,
    })
}

/// Today's date is the client's to say (R4: local dates); this only checks it.
pub fn parse_month(s: &str) -> Option<Month> {
    Month::parse(s).or_else(|| Date::parse(s).map(|d| d.month_of()))
}

/// Someone the bank payments name: a friend to split with, never a shop.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Contact {
    pub name: String,
    pub payments: i64,
    pub out_minor: i64,
    pub in_minor: i64,
    pub last_on: String,
    /// The person of my splits who has this name.
    pub person_id: Option<String>,
    /// Only paid, and mostly for what shops sell: it can be a shop without a shop's name.
    pub maybe_shop: bool,
}

/// The persons of the UPI and NEFT payments on the bank accounts (not credit
/// cards), most used first, those that can be a shop last. Money moved between my own accounts is left out.
pub fn contacts(conn: &Connection) -> Result<Vec<Contact>> {
    let mut st = conn.prepare(
        "SELECT t.text, coalesce(a.institution, a.name), t.amount_minor, t.booked_on, \
         coalesce((SELECT substr(c.key, 1, instr(c.key, '.') - 1) IN ('food_out','groceries','shopping','transport','health','entertainment','personal','utilities') \
          FROM d_txn d JOIN category c ON c.id = d.category_id WHERE d.txn_id = t.id ORDER BY d.line_no LIMIT 1), 0), \
         (SELECT p.name FROM d_txn d JOIN payee p ON p.id = d.payee_id WHERE d.txn_id = t.id ORDER BY d.line_no LIMIT 1) \
         FROM txn t JOIN account a ON a.id = t.account_id \
         WHERE t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status <> 'void' AND a.kind <> 'credit_card' \
         AND NOT EXISTS (SELECT 1 FROM transfer_link l WHERE (l.out_txn_id = t.id OR l.in_txn_id = t.id) \
          AND l.state = 'linked' AND l.deleted_at IS NULL) ORDER BY t.booked_on",
    )?;
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, bool>(4)?,
            r.get::<_, Option<String>>(5)?,
        ))
    })?;
    let mut by: std::collections::HashMap<String, (Contact, i64)> = Default::default();
    for row in rows {
        let (text, inst, amount, on, sold, payee) = row?;
        let bank = pennywise_core::display::bank_code(&inst);
        // The name the row shows, also after the user changed it.
        let Some(name) = shown_name(bank, &text, payee.as_deref())
            .0
            .filter(|n| pennywise_core::display::is_person(&text, n))
        else {
            continue;
        };
        let (c, shop) = by.entry(name.to_lowercase()).or_insert_with(|| {
            let c = Contact {
                name,
                payments: 0,
                out_minor: 0,
                in_minor: 0,
                last_on: String::new(),
                person_id: None,
                maybe_shop: false,
            };
            (c, 0)
        });
        *shop += i64::from(sold);
        c.payments += 1;
        if amount < 0 {
            c.out_minor -= amount;
        } else {
            c.in_minor += amount;
        }
        c.last_on = on;
    }
    let known: std::collections::HashMap<String, String> = conn
        .prepare(
            "SELECT name, person_id FROM person_alias WHERE deleted_at IS NULL \
             UNION ALL SELECT name, id FROM person WHERE deleted_at IS NULL",
        )?
        .query_map([], |r| {
            Ok((r.get::<_, String>(0)?.to_lowercase(), r.get(1)?))
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut v: Vec<Contact> = by
        .into_values()
        .map(|(mut c, shop)| {
            c.person_id = known.get(&c.name.to_lowercase()).cloned();
            c.maybe_shop = c.in_minor == 0 && shop * 2 > c.payments;
            c
        })
        .collect();
    v.sort_by(|a, b| {
        a.maybe_shop
            .cmp(&b.maybe_shop)
            .then_with(|| b.payments.cmp(&a.payments))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(v)
}
