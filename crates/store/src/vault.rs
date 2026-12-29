//! One user's vault: two SQLCipher files under `<root>/vaults/<vault_id>/`.
//!
//! - `main.db`: all user data (key: `HKDF(DEK, "pw2/main")`);
//! - `blobs.db`: photos, statement files, bank sessions (key: `HKDF(DEK, "pw2/blobs")`).

use crate::db::Db;
use crate::migrate::{self, Kind};
use crate::{Error, Result};
use pennywise_crypto::Dek;
use rusqlite::OptionalExtension;
use std::path::{Path, PathBuf};

pub const MAIN_LABEL: &str = "pw2/main";
pub const BLOBS_LABEL: &str = "pw2/blobs";
/// Most that [`Vault::read_ahead`] reads of one file.
const AHEAD_MOST: u64 = 1 << 29;
pub const MAIN_FILE: &str = "main.db";
pub const BLOBS_FILE: &str = "blobs.db";

pub struct Vault {
    pub id: String,
    pub main: Db,
    pub blobs: Db,
    dir: PathBuf,
}

/// Schema versions of a vault's two files: (have, this build's latest).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Versions {
    pub main: (i64, i64),
    pub blobs: (i64, i64),
}

impl Versions {
    pub fn pending(&self) -> bool {
        self.main.0 < self.main.1 || self.blobs.0 < self.blobs.1
    }
}

/// A vault id must be a plain UUID, so it can never act as a path.
pub fn check_id(vault_id: &str) -> Result<()> {
    match uuid::Uuid::parse_str(vault_id) {
        Ok(u) if u.hyphenated().to_string() == vault_id => Ok(()),
        _ => Err(Error::Invalid("vault id is not a UUID".into())),
    }
}

pub fn dir_for(root: &Path, vault_id: &str) -> Result<PathBuf> {
    check_id(vault_id)?;
    Ok(root.join("vaults").join(vault_id))
}

/// Create the folder (and parents) as 0700, and tighten it if it already exists.
pub(crate) fn private_dir(path: &Path) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

/// The marker that a vault was cleared by an admin: the next unlock makes a
/// new, empty vault with the same key (and removes the marker). Without it a
/// missing vault is an error, never silently a new one.
pub fn cleared_marker(root: &Path, vault_id: &str) -> Result<PathBuf> {
    check_id(vault_id)?;
    Ok(root.join("vaults").join(format!("{vault_id}.cleared")))
}

/// Erase a vault's files (data, bills, backups, the bank browser profile)
/// and leave the marker. The login and the key slots in system.db stay.
pub fn clear(root: &Path, vault_id: &str) -> Result<()> {
    let dir = dir_for(root, vault_id)?;
    let marker = cleared_marker(root, vault_id)?;
    crate::db::create_private_file(&marker)?;
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

impl Vault {
    /// Create a new, empty vault. Fails if the folder already exists.
    pub fn create(root: &Path, vault_id: &str, dek: &Dek) -> Result<Vault> {
        Self::create_at_version(root, vault_id, dek, migrate::latest(Kind::Main))
    }

    /// Create a vault whose `main.db` stops at migration `main_version`.
    /// Only tests call this, to check that old vaults migrate safely.
    #[doc(hidden)]
    pub fn create_at_version(
        root: &Path,
        vault_id: &str,
        dek: &Dek,
        main_version: i64,
    ) -> Result<Vault> {
        let dir = dir_for(root, vault_id)?;
        if dir.exists() {
            return Err(Error::Invalid("vault already exists".into()));
        }
        private_dir(&dir)?;
        let mut main = Db::open_keyed(&dir.join(MAIN_FILE), &dek.sqlcipher_key(MAIN_LABEL))?;
        migrate::migrate_to(&mut main, Kind::Main, main_version)?;
        main.execute(
            &format!(
                "INSERT INTO vault_meta (key, value) VALUES ('vault_id', ?1), ('created_at', {})",
                crate::NOW_SQL
            ),
            [vault_id],
        )?;
        let mut blobs = Db::open_keyed(&dir.join(BLOBS_FILE), &dek.sqlcipher_key(BLOBS_LABEL))?;
        migrate::migrate(&mut blobs, Kind::Blobs)?;
        Ok(Vault {
            id: vault_id.to_string(),
            main,
            blobs,
            dir,
        })
    }

    /// Open an existing vault with its data key, then apply pending migrations.
    /// Before a migration changes anything, an encrypted copy of both files goes to
    /// `backups/pre-m<main>-b<blobs>/` (once per starting version, so a failed
    /// migration can be retried and the first copy is kept).
    pub fn open(root: &Path, vault_id: &str, dek: &Dek) -> Result<Vault> {
        let marker = cleared_marker(root, vault_id)?;
        if marker.exists() && !dir_for(root, vault_id)?.exists() {
            let v = Self::create(root, vault_id, dek)?;
            std::fs::remove_file(&marker)?;
            return Ok(v);
        }
        let t0 = std::time::Instant::now();
        let mut v = Self::open_unmigrated(root, vault_id, dek)?;
        let t_keyed = t0.elapsed().as_millis() as u64;
        let ver = v.versions()?;
        if ver.pending() {
            let backups = v.dir.join("backups");
            private_dir(&backups)?;
            let name = format!("pre-m{}-b{}", ver.main.0, ver.blobs.0);
            let done = backups.join(&name);
            if !done.exists() {
                // Copy into a temporary name, then rename: a crash never leaves a
                // half-written copy under the final name.
                let tmp = backups.join(format!("{name}.partial-{}", crate::new_id()));
                v.backup_copy(&tmp)?;
                std::fs::rename(&tmp, &done)?;
            }
        }
        let t1 = std::time::Instant::now();
        migrate::migrate(&mut v.main, Kind::Main)?;
        migrate::migrate(&mut v.blobs, Kind::Blobs)?;
        let t_migrate = t1.elapsed().as_millis() as u64;
        // Bills read before migration 24 get their item rows. Once: later bills get
        // their rows when they are saved, and `pw vault check` reports any gap.
        let t2 = std::time::Instant::now();
        let done: Option<String> = v
            .main
            .query_row(
                "SELECT value FROM vault_meta WHERE key = 'items_backfilled'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if done.is_none() {
            crate::items::backfill(&v.main)?;
            v.main.execute(
                "INSERT OR REPLACE INTO vault_meta (key, value) VALUES ('items_backfilled', '1')",
                [],
            )?;
        }
        // The rule for a balance changed (a payment made after the bank's figure is
        // not compared with it): work the saved ones out again, once.
        let done: bool = v.main.query_row(
            "SELECT EXISTS (SELECT 1 FROM vault_meta WHERE key = 'balances_v4')",
            [],
            |r| r.get(0),
        )?;
        if !done {
            let tx = v
                .main
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            crate::derive::refresh_balances(&tx)?;
            tx.execute(
                "INSERT OR REPLACE INTO vault_meta (key, value) VALUES ('balances_v4', '1')",
                [],
            )?;
            tx.commit()?;
        }
        tracing::info!(
            keyed_ms = t_keyed,
            migrate_ms = t_migrate,
            backfill_ms = t2.elapsed().as_millis() as u64,
            "vault open steps"
        );
        Ok(v)
    }

    /// Open an existing vault without applying migrations (`pw vault check`).
    pub fn open_unmigrated(root: &Path, vault_id: &str, dek: &Dek) -> Result<Vault> {
        let dir = dir_for(root, vault_id)?;
        let (mp, bp) = (dir.join(MAIN_FILE), dir.join(BLOBS_FILE));
        if !mp.is_file() || !bp.is_file() {
            return Err(Error::Invalid("vault not found".into()));
        }
        let main = Db::open_keyed(&mp, &dek.sqlcipher_key(MAIN_LABEL))?;
        let stored: String = main.query_row(
            "SELECT value FROM vault_meta WHERE key = 'vault_id'",
            [],
            |r| r.get(0),
        )?;
        if stored != vault_id {
            return Err(Error::Invalid("vault files belong to another vault".into()));
        }
        let blobs = Db::open_keyed(&bp, &dek.sqlcipher_key(BLOBS_LABEL))?;
        Ok(Vault {
            id: vault_id.to_string(),
            main,
            blobs,
            dir,
        })
    }

    /// Read the main file of a vault (or its photos) once from start to end, so that the system holds it
    /// in memory. The lists jump all over the file: on a disk that turns, a vault nobody used for some
    /// hours took 10 to 20 s for the first page, and one pass in order takes two or three. The bytes
    /// stay encrypted, so this needs no key, and the system drops them when it needs the memory.
    /// Gives the number of bytes.
    pub fn read_ahead(root: &Path, vault_id: &str, photos: bool) -> Result<u64> {
        use std::io::Read;
        let dir = dir_for(root, vault_id)?;
        let file = if photos { BLOBS_FILE } else { MAIN_FILE };
        let mut buf = vec![0; 1 << 20];
        let mut all = 0;
        for name in [file.to_string(), format!("{file}-wal")] {
            let Ok(f) = std::fs::File::open(dir.join(name)) else {
                continue;
            };
            let mut f = f.take(AHEAD_MOST);
            loop {
                match f.read(&mut buf)? {
                    0 => break,
                    n => all += n as u64,
                }
            }
        }
        Ok(all)
    }

    /// The vaults there are, by the names of their folders.
    pub fn ids(root: &Path) -> Vec<String> {
        std::fs::read_dir(root.join("vaults"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|d| d.file_name().into_string().ok())
            .filter(|id| dir_for(root, id).is_ok_and(|d| d.join(MAIN_FILE).is_file()))
            .collect()
    }

    /// One more connection to a vault that is open (and migrated) already, for reading only:
    /// SQLite refuses every write on it. It is dropped, not `close`d: the writer folds the WAL.
    pub fn open_reader(root: &Path, vault_id: &str, dek: &Dek) -> Result<Vault> {
        let v = Self::open_unmigrated(root, vault_id, dek)?;
        for db in [&v.main, &v.blobs] {
            db.pragma_update(None, "query_only", "ON")?;
        }
        Ok(v)
    }

    pub fn versions(&self) -> Result<Versions> {
        Ok(Versions {
            main: (migrate::version(&self.main)?, migrate::latest(Kind::Main)),
            blobs: (migrate::version(&self.blobs)?, migrate::latest(Kind::Blobs)),
        })
    }

    /// Write an encrypted copy of both files into `dest` (same keys).
    /// Uses `ATTACH … KEY` + `sqlcipher_export` (see `tests/sqlcipher_spike.rs`).
    /// The fast copy taken before a migration: the two files as they are on disk
    /// (already encrypted with this vault's key, so nothing is decrypted or
    /// re-encrypted), after the WAL is folded in. Only the open lock holder calls it,
    /// so nothing writes meanwhile. `backup_to` rewrote every page through SQLCipher
    /// with a disk sync each, which took 30 s or more for 100 MB on the external drive.
    pub fn backup_copy(&self, dest: &Path) -> Result<()> {
        private_dir(dest)?;
        for (db, file) in [(&self.main, MAIN_FILE), (&self.blobs, BLOBS_FILE)] {
            let target = dest.join(file);
            if target.metadata().is_ok_and(|m| m.len() > 0) {
                return Err(Error::Invalid(format!(
                    "{} already exists",
                    target.display()
                )));
            }
            db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
            let source = self.dir.join(file);
            crate::db::create_private_file(&target)?;
            let mut from = std::fs::File::open(&source)?;
            let mut to = std::fs::OpenOptions::new().write(true).open(&target)?;
            let copied = std::io::copy(&mut from, &mut to)?;
            to.sync_all()?;
            if copied != source.metadata()?.len() {
                return Err(Error::Invalid(format!(
                    "{} was not copied whole",
                    target.display()
                )));
            }
        }
        Ok(())
    }

    pub fn backup_to(&self, dest: &Path, dek: &Dek) -> Result<()> {
        private_dir(dest)?;
        for (db, label, file) in [
            (&self.main, MAIN_LABEL, MAIN_FILE),
            (&self.blobs, BLOBS_LABEL, BLOBS_FILE),
        ] {
            let target = dest.join(file);
            if target.metadata().is_ok_and(|m| m.len() > 0) {
                return Err(Error::Invalid(format!(
                    "{} already exists",
                    target.display()
                )));
            }
            crate::db::create_private_file(&target)?;
            let version = migrate::version(db)?;
            let key = dek.sqlcipher_key(label);
            db.execute(
                "ATTACH DATABASE ?1 AS bk KEY ?2",
                rusqlite::params![target.to_string_lossy(), key.as_str()],
            )?;
            let r = db
                .query_row("SELECT sqlcipher_export('bk')", [], |_| Ok(()))
                .and_then(|_| db.pragma_update(Some("bk"), "user_version", version));
            db.execute("DETACH DATABASE bk", [])?;
            r?;
        }
        Ok(())
    }

    /// Problems found by SQLCipher, SQLite and foreign-key checks. Empty means healthy.
    pub fn integrity(&self) -> Result<Vec<String>> {
        let mut problems = Vec::new();
        for (name, db) in [("main", &self.main), ("blobs", &self.blobs)] {
            let mut st = db.prepare("PRAGMA cipher_integrity_check")?;
            for row in st.query_map([], |r| r.get::<_, String>(0))? {
                problems.push(format!("{name}: cipher: {}", row?));
            }
            let ok: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
            if ok != "ok" {
                problems.push(format!("{name}: integrity: {ok}"));
            }
            let mut st = db.prepare("PRAGMA foreign_key_check")?;
            for row in st.query_map([], |r| r.get::<_, String>(0))? {
                problems.push(format!("{name}: foreign key broken in table {}", row?));
            }
            if name == "main" {
                let unattributed: i64 = db.query_row(
                    "SELECT count(*) FROM history WHERE cmd_id IS NULL",
                    [],
                    |r| r.get(0),
                )?;
                if unattributed > 0 {
                    problems.push(format!(
                        "main: {unattributed} history rows were written outside a command"
                    ));
                }
            }
            let missing = crate::history::missing_triggers(db, name == "main")?;
            if !missing.is_empty() {
                problems.push(format!("{name}: missing triggers: {}", missing.join(", ")));
            }
        }
        Ok(problems)
    }

    /// Checkpoint both WALs and close. The files are then self-contained.
    pub fn close(self) -> Result<()> {
        self.main.close()?;
        self.blobs.close()
    }
}
