//! Which payments an account's opening balance already holds.
//!
//! The opening balance is worked out from the first figure the bank gave: that
//! figure less the payments known then. So it holds every payment from before that
//! day, also those Pennywise did not have. When such a payment turns up later, or
//! proves to be a copy, the opening must move the other way, or the payment counts
//! twice.
//!
//! Dates alone cannot tell which payments those are, so the bank's own figures
//! decide where they can: a move that makes the account agree with the bank is
//! right, a move that breaks an agreement is wrong. Nothing here hides a
//! difference that these payments do not explain to the paisa.

use crate::card;
use crate::command::CmdError;
use pennywise_core::calendar::Date;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

type R<T> = Result<T, CmdError>;

/// Days before the first bank balance in which a card's payment can still have
/// been unsettled, so not in the opening (`bank::account_for`).
pub const UNSETTLED_DAYS: i64 = 10;

/// A payment that came in or went out of an account's list.
pub struct Moved {
    pub txn_id: String,
    pub booked_on: String,
    pub amount_minor: i64,
}

struct Anchor {
    as_of: String,
    at: String,
    bank: i64,
    is_card: bool,
    opening_date: String,
}

/// The bank figure the opening was worked out from. A card the bank only listed
/// at first gets its opening with its first lines, so its earlier figures do not count.
fn anchor(tx: &Transaction, account_id: &str) -> R<Option<Anchor>> {
    Ok(tx
        .query_row(
            "SELECT b.as_of, b.created_at, b.amount_minor, a.kind = 'credit_card', a.opening_date \
             FROM balance_reading b JOIN account a ON a.id = b.account_id \
             WHERE b.account_id = ?1 AND b.deleted_at IS NULL AND b.source = 'import' \
             AND (NOT EXISTS (SELECT 1 FROM connector_account c WHERE c.account_id = ?1 \
                    AND c.ext_ref LIKE 'axis:card:%') \
                  OR b.created_at >= (SELECT min(o.created_at) FROM observation o WHERE o.account_id = ?1)) \
             ORDER BY b.as_of, b.created_at LIMIT 1",
            [account_id],
            |r| {
                Ok(Anchor {
                    as_of: r.get(0)?,
                    at: r.get(1)?,
                    bank: r.get(2)?,
                    is_card: r.get(3)?,
                    opening_date: r.get(4)?,
                })
            },
        )
        .optional()?)
}

/// The balance by the payments at the moment the bank gave a figure: everything up
/// to that day, less what was made later on that same day. A bank line counts from
/// the first time any fetch saw it, not from the time it got its place here.
pub fn balance_when(
    conn: &Connection,
    account_id: &str,
    day: &str,
    at: &str,
) -> crate::Result<i64> {
    let later: i64 = conn.query_row(
        "SELECT coalesce(sum(t.amount_minor), 0) FROM txn t JOIN account a ON a.id = t.account_id \
         WHERE t.account_id = ?1 AND t.booked_on = ?2 AND t.booked_on > a.opening_date \
         AND t.deleted_at IS NULL AND t.merged_into IS NULL AND t.status IN ('settled', 'pending') \
         AND coalesce((SELECT min(o.created_at) FROM observation o WHERE o.txn_id = t.id), t.created_at) > ?3",
        params![account_id, day, at],
        |r| r.get(0),
    )?;
    Ok(crate::lock::balance_at(conn, account_id, day)? - later)
}

/// Did the bank give a figure yet? Before that the opening holds nothing.
pub fn has_figure(tx: &Transaction, account_id: &str) -> R<bool> {
    Ok(anchor(tx, account_id)?.is_some())
}

fn shift(tx: &Transaction, account_id: &str, by: i64) -> R<()> {
    if by == 0 {
        return Ok(());
    }
    let opening: i64 = tx.query_row(
        "SELECT opening_minor FROM account WHERE id = ?1",
        [account_id],
        |r| r.get(0),
    )?;
    card::shift_opening(tx, account_id, opening + by)
}

/// These payments were added to (`added`) or taken off an account that is already
/// there. Call it once for all of them, after they are written.
pub fn hold(tx: &Transaction, account_id: &str, moved: &[Moved], added: bool) -> R<()> {
    let Some(a) = anchor(tx, account_id)? else {
        return Ok(()); // the bank gave no figure yet: the opening holds nothing
    };
    let parse = |s: &str| {
        Date::parse(s).ok_or_else(|| CmdError::Rejected("a date is not YYYY-MM-DD".into()))
    };
    let margin = if a.is_card { UNSETTLED_DAYS } else { 0 };
    let Some(sure_before) = parse(&a.as_of)?.add_days(-margin) else {
        return Ok(());
    };
    // `inside`: the opening holds it, by its day or because it was there at the
    // time. `unsure`: a card's payment that may not have been settled then.
    let (mut inside, mut unsure) = (0i64, 0i64);
    for m in moved {
        // On or before the opening day a payment is in no balance at all.
        if m.booked_on <= a.opening_date || m.booked_on > a.as_of {
            continue;
        }
        let there: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM observation WHERE txn_id = ?1 AND created_at <= ?2)",
            params![m.txn_id, a.at],
            |r| r.get(0),
        )?;
        let amount = if added {
            m.amount_minor
        } else {
            -m.amount_minor
        };
        if there || parse(&m.booked_on)? < sure_before {
            inside += amount;
        } else if a.is_card {
            unsure += amount;
        }
    }
    if a.is_card {
        shift(tx, account_id, -inside)?;
        return card::explain(tx, account_id, inside, unsure);
    }
    // A savings account agreed with its first figure, unless its opening came from
    // somewhere else (an old copy) and a payment was missing: this may be it.
    let gap = balance_when(tx, account_id, &a.as_of, &a.at)? - a.bank;
    if (gap - inside).abs() < gap.abs() {
        shift(tx, account_id, -inside)?;
    }
    Ok(())
}
