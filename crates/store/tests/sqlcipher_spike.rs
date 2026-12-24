//! Phase 0 spike: facts about SQLCipher that the vault design depends on.
//! These tests stay in the suite so a dependency upgrade cannot silently change them.

use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::time::Instant;

const KEY: &str = "x'2b7e151628aed2a6abf7158809cf4f3c2b7e151628aed2a6abf7158809cf4f3c'";
const CANARY: &str = "CANARY-7f3a9c-PENNYWISE";

fn open_keyed(path: &Path, key: &str) -> Connection {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // The first open alone: SQLite says it is ready before the cipher is.
    ONCE.call_once(|| drop(Connection::open_in_memory()));
    let c = Connection::open(path).unwrap();
    c.pragma_update(None, "key", key).unwrap();
    c
}

fn tmp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn contains(path: &Path, needle: &str) -> bool {
    match std::fs::read(path) {
        Ok(bytes) => bytes.windows(needle.len()).any(|w| w == needle.as_bytes()),
        Err(_) => false,
    }
}

fn seed(path: &Path) {
    let c = open_keyed(path, KEY);
    c.pragma_update(None, "journal_mode", "WAL").unwrap();
    c.execute_batch(&format!(
        "CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT); INSERT INTO t(v) VALUES('{CANARY}');"
    ))
    .unwrap();
}

#[test]
fn raw_key_file_and_wal_hold_no_plaintext() {
    let d = tmp();
    let p = d.path().join("main.db");
    let c = open_keyed(&p, KEY);
    c.pragma_update(None, "journal_mode", "WAL").unwrap();
    c.execute_batch(&format!(
        "CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT); INSERT INTO t(v) VALUES('{CANARY}');"
    ))
    .unwrap();
    // While the connection is open, data sits in the WAL: it must be encrypted too.
    let wal = d.path().join("main.db-wal");
    assert!(wal.exists(), "WAL file expected while open");
    assert!(!contains(&wal, CANARY), "canary found in WAL");
    drop(c);
    for f in ["main.db", "main.db-wal", "main.db-shm"] {
        assert!(!contains(&d.path().join(f), CANARY), "canary found in {f}");
    }
    // Reopen: right key reads, wrong key and no key fail.
    let c = open_keyed(&p, KEY);
    let v: String = c.query_row("SELECT v FROM t", [], |r| r.get(0)).unwrap();
    assert_eq!(v, CANARY);
    let bad = open_keyed(
        &p,
        "x'00000000000000000000000000000000000000000000000000000000000000ff'",
    );
    assert!(
        bad.query_row("SELECT count(*) FROM t", [], |r| r.get::<_, i64>(0))
            .is_err()
    );
    let none = Connection::open_with_flags(&p, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert!(
        none.query_row("SELECT count(*) FROM t", [], |r| r.get::<_, i64>(0))
            .is_err()
    );
}

/// How each backup method behaves. The vault code uses whichever of these is keyed.
#[test]
fn backup_methods() {
    let d = tmp();
    let src = d.path().join("src.db");
    seed(&src);
    let c = open_keyed(&src, KEY);

    // 1. VACUUM INTO
    let vi = d.path().join("vacuum_into.db");
    let vacuum = c.execute(&format!("VACUUM INTO '{}'", vi.display()), []);
    let vacuum_plain = vacuum.is_ok() && contains(&vi, CANARY);
    eprintln!(
        "VACUUM INTO: ok={} plaintext={}",
        vacuum.is_ok(),
        vacuum_plain
    );
    assert!(!vacuum_plain, "VACUUM INTO wrote plaintext");
    // The vault code uses sqlcipher_export (below). VACUUM INTO is only checked for leaks.

    // 2. sqlcipher_export into an attached, keyed database
    let ex = d.path().join("export.db");
    c.execute(
        &format!("ATTACH DATABASE '{}' AS bk KEY \"{KEY}\"", ex.display()),
        [],
    )
    .unwrap();
    c.query_row("SELECT sqlcipher_export('bk')", [], |_| Ok(()))
        .unwrap();
    c.execute("DETACH DATABASE bk", []).unwrap();
    assert!(
        !contains(&ex, CANARY),
        "sqlcipher_export output is plaintext"
    );
    let e = open_keyed(&ex, KEY);
    let v: String = e.query_row("SELECT v FROM t", [], |r| r.get(0)).unwrap();
    assert_eq!(v, CANARY, "export opens with the key");
    let e2 = Connection::open(&ex).unwrap();
    assert!(
        e2.query_row("SELECT v FROM t", [], |r| r.get::<_, String>(0))
            .is_err()
    );

    eprintln!("sqlcipher_export: keyed, ok");
}

/// A trigger in the main schema cannot read a temp table, so the purge switch is a
/// connection-scoped SQL function instead (see `store::guard`).
#[test]
fn main_trigger_cannot_reference_temp_table() {
    let d = tmp();
    let c = open_keyed(&d.path().join("m.db"), KEY);
    c.execute_batch("CREATE TABLE t(id INTEGER PRIMARY KEY)")
        .unwrap();
    let r = c.execute_batch(
        "CREATE TRIGGER g BEFORE DELETE ON t
         WHEN NOT EXISTS (SELECT 1 FROM temp.purge_mode)
         BEGIN SELECT RAISE(ABORT, 'delete refused'); END;",
    );
    assert!(
        r.is_err(),
        "SQLite now allows it; the purge design can be revisited"
    );
}

#[test]
fn open_and_first_query_is_fast() {
    let d = tmp();
    let p = d.path().join("main.db");
    seed(&p);
    let t = Instant::now();
    let c = open_keyed(&p, KEY);
    let _: i64 = c
        .query_row("SELECT count(*) FROM t", [], |r| r.get(0))
        .unwrap();
    let ms = t.elapsed().as_millis();
    eprintln!("open + first query: {ms} ms");
    assert!(ms < 250, "open took {ms} ms");
}
