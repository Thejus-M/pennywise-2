//! A SQLite/SQLCipher connection with pennywise's SQL functions.

use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;
use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A connection plus its purge switch.
///
/// The delete-guard triggers call `pw_purge_allowed()`. It is a function of this
/// connection only, so plain SQL cannot turn it on, and any other tool that opens
/// the file has no such function, so its deletes fail too. (A main-schema trigger
/// cannot read a temp table; see `tests/sqlcipher_spike.rs`.)
pub struct Db {
    conn: Connection,
    purge: Arc<AtomicBool>,
}

/// SQLite marks itself ready before SQLCipher has added itself: a file opened
/// by another thread in between has no cipher. So one thread opens first.
fn first_use() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| drop(Connection::open_in_memory()));
}

impl Db {
    /// Open a SQLCipher file with a raw key (`x'<hex>'`).
    pub fn open_keyed(path: &Path, key: &str) -> crate::Result<Db> {
        first_use();
        create_private_file(path)?;
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "key", key)?;
        // Touch the schema: fails here, not later, when the key is wrong.
        conn.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
        conn.pragma_update(None, "cipher_memory_security", "ON")?;
        Self::setup(conn)
    }

    /// Open an unencrypted file (`system.db` and tests).
    pub fn open_plain(path: &Path) -> crate::Result<Db> {
        first_use();
        create_private_file(path)?;
        Self::setup(Connection::open(path)?)
    }

    fn setup(conn: Connection) -> crate::Result<Db> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        // Every page that is not in here is read and decrypted again: with the 2 MB that SQLite
        // takes by itself, one look at all bills of a large vault took seconds.
        conn.pragma_update(None, "cache_size", -32_768)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let purge = Arc::new(AtomicBool::new(false));
        let flag = purge.clone();
        // Not DIRECTONLY: triggers must be able to call it.
        conn.create_scalar_function(
            "pw_purge_allowed",
            0,
            FunctionFlags::SQLITE_UTF8,
            move |_| Ok(i64::from(flag.load(Ordering::SeqCst))),
        )?;
        Ok(Db { conn, purge })
    }

    /// Allow hard deletes until the guard is dropped (also on panic).
    /// Only `command::purge` calls this, so every purge is a recorded command.
    pub(crate) fn allow_deletes(&self) -> PurgeGuard {
        self.purge.store(true, Ordering::SeqCst);
        PurgeGuard(self.purge.clone())
    }

    /// Flush the WAL into the main file and close.
    pub fn close(self) -> crate::Result<()> {
        self.conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        self.conn.close().map_err(|(_, e)| e.into())
    }
}

/// A transaction that holds the write lock from its start. One that reads first and then
/// writes is refused at once when another login wrote in between; this one waits its turn.
pub(crate) fn write_tx(conn: &Connection) -> rusqlite::Result<rusqlite::Transaction<'_>> {
    rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)
}

pub(crate) struct PurgeGuard(Arc<AtomicBool>);

impl Drop for PurgeGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Create the file with mode 0600 if it does not exist yet. SQLite gives the
/// `-wal` and `-shm` files the same mode as the main file.
pub(crate) fn create_private_file(path: &Path) -> crate::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.into()),
    }
}

// Store-internal convenience. Request code must never get a `Db` (Phase 1: `UserDb`
// exposes commands and views only, never a raw connection).
impl Deref for Db {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.conn
    }
}

impl DerefMut for Db {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}
