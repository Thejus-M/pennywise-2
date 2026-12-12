//! Credit card bills: the bill from the statement, the payments to the card
//! found in the bank lines, and the state worked out from the numbers
//! (paid, part paid, not paid, overdue, in credit).

use crate::command::CmdError;
use crate::{NOW_SQL, new_id};
use pennywise_core::calendar::{Date, days_in_month};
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

#[derive(Debug, Serialize)]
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
}

/// The day `day` in the month of `d` (clamped), moved by `months`.
fn on_day(d: Date, day: i64, months: i64) -> Option<Date> {
    let total = d.year() as i64 * 12 + (d.month() as i64 - 1) + months;
    let y = total.div_euclid(12) as i32;
    let m = (total.rem_euclid(12) + 1) as u8;
    Date::new(y, m, (day.clamp(1, 31) as u8).min(days_in_month(y, m)))
}

/// The last bill day on or before today, and its due day.
fn cycle(today: Date, statement_day: i64, due_day: Option<i64>) -> Option<(Date, Date)> {
    let mut c = on_day(today, statement_day, 0)?;
    if c > today {
        c = on_day(today, statement_day, -1)?;
    }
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
                next_closes_on: None,
                next_due_on: None,
                statements: vec![],
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let n_cards = out.len();
    for c in &mut out {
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
                   OR EXISTS (SELECT 1 FROM transfer_link l WHERE l.out_txn_id = t.id AND l.deleted_at IS NULL \
                       AND l.state = 'linked' AND l.kind = 'card_bill' AND l.in_txn_id IS NULL \
                       AND (?5 = 1 OR (?4 IS NOT NULL AND t.text LIKE '%' || ?4 || '%')))) \
                 ORDER BY t.booked_on",
            )?;
            let payments: Vec<Payment> = ps
                .query_map(
                    params![c.account_id, closes, until, c.last4, (n_cards == 1) as i64],
                    |r| {
                        Ok(Payment {
                            txn_id: r.get(0)?,
                            booked_on: r.get(1)?,
                            amount_minor: r.get(2)?,
                        })
                    },
                )?
                .collect::<std::result::Result<_, _>>()?;
            let paid: i64 = payments.iter().map(|p| p.amount_minor).sum();
            let left = (amount - paid).max(0);
            let days_left = Date::parse(&due).map(|d| today.days_until(d)).unwrap_or(0);
            let state = if amount <= 0 {
                "in_credit"
            } else if left == 0 || marked {
                "paid"
            } else if days_left < 0 {
                "overdue"
            } else if paid > 0 {
                "part_paid"
            } else {
                "not_paid"
            };
            c.statements.push(StatementView {
                id,
                closes_on: closes.clone(),
                due_on: due,
                amount_minor: amount,
                min_due_minor: min_due,
                paid_marked: marked,
                paid_minor: paid,
                left_minor: if marked { 0 } else { left },
                state: state.into(),
                days_left,
                payments,
            });
            later = Some(closes);
        }
    }
    Ok(out)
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
