//! Numbered SQL migrations, tracked with `PRAGMA user_version`.

use crate::{Error, Result, history};
use rusqlite::Connection;

/// Which database a migration set belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A user's `main.db`: user data, with history and delete guards.
    Main,
    /// A user's `blobs.db`: content-addressed bytes, delete guards only.
    Blobs,
    /// The shared `system.db`: logins and key slots only.
    System,
}

const MAIN: &[&str] = &[
    include_str!("../migrations/main/0001_core.sql"),
    include_str!("../migrations/main/0002_ledger.sql"),
    include_str!("../migrations/main/0003_bank.sql"),
    include_str!("../migrations/main/0004_transfer.sql"),
    include_str!("../migrations/main/0005_refund.sql"),
    include_str!("../migrations/main/0006_payee.sql"),
    include_str!("../migrations/main/0007_bill.sql"),
    include_str!("../migrations/main/0008_lock.sql"),
    include_str!("../migrations/main/0009_split.sql"),
    include_str!("../migrations/main/0010_recurring.sql"),
    include_str!("../migrations/main/0011_card_bill.sql"),
    include_str!("../migrations/main/0012_category_icon.sql"),
    include_str!("../migrations/main/0013_goal.sql"),
    include_str!("../migrations/main/0014_guess.sql"),
    include_str!("../migrations/main/0015_wealth.sql"),
    include_str!("../migrations/main/0016_account_network.sql"),
    include_str!("../migrations/main/0017_banks.sql"),
    include_str!("../migrations/main/0018_trip.sql"),
    include_str!("../migrations/main/0019_envelope.sql"),
    include_str!("../migrations/main/0020_bill_filed.sql"),
    include_str!("../migrations/main/0021_observation_indexes.sql"),
    include_str!("../migrations/main/0022_bill_category.sql"),
    include_str!("../migrations/main/0023_run_notes.sql"),
    include_str!("../migrations/main/0024_bill_items.sql"),
    include_str!("../migrations/main/0025_coming.sql"),
    include_str!("../migrations/main/0026_split_items.sql"),
    include_str!("../migrations/main/0027_custom_rule.sql"),
    include_str!("../migrations/main/0028_item_photos.sql"),
    include_str!("../migrations/main/0029_bill_pages_delivery.sql"),
    include_str!("../migrations/main/0030_guess_reason.sql"),
    include_str!("../migrations/main/0031_person_alias.sql"),
    include_str!("../migrations/main/0032_model_time.sql"),
    include_str!("../migrations/main/0033_bill_parts.sql"),
    include_str!("../migrations/main/0034_vehicle.sql"),
    include_str!("../migrations/main/0035_recount.sql"),
    include_str!("../migrations/main/0036_refund_rules.sql"),
    include_str!("../migrations/main/0037_split_refunds.sql"),
    include_str!("../migrations/main/0038_split_refunds_again.sql"),
    include_str!("../migrations/main/0039_rules_see_the_shown_name.sql"),
    include_str!("../migrations/main/0040_one_way_to_read_a_remark.sql"),
    include_str!("../migrations/main/0041_activity_indexes.sql"),
    include_str!("../migrations/main/0042_guess_facts.sql"),
    include_str!("../migrations/main/0043_model_work.sql"),
    include_str!("../migrations/main/0044_guess_suggest.sql"),
];
const BLOBS: &[&str] = &[
    include_str!("../migrations/blobs/0001_blobs.sql"),
    include_str!("../migrations/blobs/0002_secrets.sql"),
    include_str!("../migrations/blobs/0003_profile.sql"),
    include_str!("../migrations/blobs/0004_fetch_log.sql"),
    include_str!("../migrations/blobs/0005_fetch_photo.sql"),
    include_str!("../migrations/blobs/0006_look.sql"),
    include_str!("../migrations/blobs/0007_small.sql"),
    include_str!("../migrations/blobs/0008_photo_fact.sql"),
    include_str!("../migrations/blobs/0009_photo_turn.sql"),
];
const SYSTEM: &[&str] = &[
    include_str!("../migrations/system/0001_auth.sql"),
    include_str!("../migrations/system/0002_sessions.sql"),
    include_str!("../migrations/system/0003_passcode.sql"),
];

pub fn steps(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Main => MAIN,
        Kind::Blobs => BLOBS,
        Kind::System => SYSTEM,
    }
}

/// The schema version this build expects.
pub fn latest(kind: Kind) -> i64 {
    steps(kind).len() as i64
}

pub fn version(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

/// Apply pending migrations in one transaction, then regenerate the triggers.
/// Refuses a database newer than this build.
pub fn migrate(conn: &mut Connection, kind: Kind) -> Result<()> {
    migrate_to(conn, kind, latest(kind))
}

/// A migration whose first line is this rebuilds a table that other tables
/// point at (SQLite cannot change a CHECK in place). It runs with foreign keys
/// off, as <https://sqlite.org/lang_altertable.html> says, and the keys are
/// checked before the commit.
const FOREIGN_KEYS_OFF: &str = "-- pw:foreign-keys-off";

/// A migration whose first line is this changes how the derived tables are worked
/// out: they are computed again once every pending migration is in.
const REBUILD: &str = "-- pw:rebuild";

/// Apply migrations up to version `upto` only. Tests use it to build an old vault.
pub fn migrate_to(conn: &mut Connection, kind: Kind, upto: i64) -> Result<()> {
    let have = version(conn)?;
    let pending = steps(kind)
        .iter()
        .take(upto.max(0) as usize)
        .skip(have.max(0) as usize);
    let keys_off = pending.into_iter().any(|s| s.starts_with(FOREIGN_KEYS_OFF));
    let keys_were_on: bool = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
    if keys_off && keys_were_on {
        // A no-op inside a transaction, so it is done before the transaction.
        conn.pragma_update(None, "foreign_keys", "OFF")?;
    }
    let r = apply(conn, kind, have, upto, keys_off);
    if keys_off && keys_were_on {
        // On every path, also when the migration failed.
        conn.pragma_update(None, "foreign_keys", "ON")?;
    }
    r
}

fn apply(conn: &mut Connection, kind: Kind, have: i64, upto: i64, check_keys: bool) -> Result<()> {
    let want = latest(kind);
    if have > want {
        return Err(Error::Schema(format!(
            "database is at version {have}, this build knows {want}"
        )));
    }
    if upto > want {
        return Err(Error::Schema(format!("no migration {upto}")));
    }
    // It reads before it writes: without the write lock at the start, SQLite refuses it at once
    // ("database is locked") when another login writes in between.
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    // Read again behind the lock: another program can have done them meanwhile.
    let have = version(&tx)?.max(have);
    let pending = (upto - have).max(0) as usize;
    let mut rebuild = false;
    for (i, sql) in steps(kind)
        .iter()
        .enumerate()
        .skip(have as usize)
        .take(pending)
    {
        tx.execute_batch(sql)?;
        rebuild |= sql.starts_with(REBUILD);
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
    }
    if check_keys {
        let broken: i64 =
            tx.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })?;
        if broken > 0 {
            return Err(Error::Schema(format!(
                "migration left {broken} rows with a broken foreign key"
            )));
        }
    }
    if rebuild {
        crate::derive::rebuild_all(&tx)?;
    }
    match kind {
        Kind::Main => history::install(&tx, true)?,
        Kind::Blobs => history::install(&tx, false)?,
        Kind::System => {}
    }
    tx.commit()?;
    Ok(())
}
