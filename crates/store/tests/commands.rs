//! Command bus rules added in Phase 2: constraint failures are rejections (recorded,
//! replayed), and no command may leave a dangling reference.

use pennywise_crypto::Dek;
use pennywise_store::cmd::{self, Command};
use pennywise_store::command::{self, CmdError, CmdMeta};
use pennywise_store::history;
use pennywise_store::vault::Vault;
use serde_json::{Value, json};

fn new_vault(root: &std::path::Path) -> Vault {
    let id = uuid::Uuid::now_v7().to_string();
    Vault::create(root, &id, &Dek::generate().unwrap()).unwrap()
}

fn meta<'a>(cmd_id: &'a str, name: &'a str, args: &'a Value) -> CmdMeta<'a> {
    CmdMeta {
        cmd_id,
        name,
        args,
        client: "test",
    }
}

fn probe_tables(v: &Vault) {
    v.main
        .execute_batch(
            "CREATE TABLE p_parent (id TEXT PRIMARY KEY, n INTEGER NOT NULL CHECK (n > 0), \
               updated_at TEXT, deleted_at TEXT) STRICT;
             CREATE TABLE p_child (id TEXT PRIMARY KEY, \
               parent_id TEXT NOT NULL REFERENCES p_parent (id) ON DELETE RESTRICT, \
               updated_at TEXT, deleted_at TEXT) STRICT;",
        )
        .unwrap();
    history::install(&v.main, true).unwrap();
}

fn insert(v: &mut Vault, cmd_id: &str, sql: &'static str) -> Result<(), CmdError> {
    let args = json!({});
    command::execute(&mut v.main, &meta(cmd_id, "probe", &args), |tx| {
        tx.execute(sql, [])?;
        Ok(Value::Null)
    })
    .map(|_| ())
}

fn undo(v: &mut Vault, cmd_id: &str, target: &str) -> Result<(), CmdError> {
    let args = json!({ "target": target });
    command::undo(&mut v.main, &meta(cmd_id, "undo", &args), target).map(|_| ())
}

#[test]
fn constraint_failures_are_recorded_rejections() {
    let root = tempfile::tempdir().unwrap();
    let mut v = new_vault(root.path());
    probe_tables(&v);
    let bad = "INSERT INTO p_parent (id, n) VALUES ('a', 0)";
    match insert(&mut v, "c-check-1", bad) {
        Err(CmdError::Rejected(m)) => assert!(m.contains("CHECK"), "{m}"),
        other => panic!("{other:?}"),
    }
    // Recorded: a replay answers the same without running the handler.
    match insert(&mut v, "c-check-1", "SELECT 1") {
        Err(CmdError::Rejected(m)) => assert!(m.contains("CHECK"), "{m}"),
        other => panic!("{other:?}"),
    }
    insert(
        &mut v,
        "c-ok-1",
        "INSERT INTO p_parent (id, n) VALUES ('a', 1)",
    )
    .unwrap();
    match insert(
        &mut v,
        "c-dup-1",
        "INSERT INTO p_parent (id, n) VALUES ('a', 2)",
    ) {
        Err(CmdError::Rejected(m)) => assert!(m.contains("UNIQUE"), "{m}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn no_command_leaves_a_dangling_reference() {
    let root = tempfile::tempdir().unwrap();
    let mut v = new_vault(root.path());
    probe_tables(&v);
    insert(
        &mut v,
        "c-parent-1",
        "INSERT INTO p_parent (id, n) VALUES ('p', 1)",
    )
    .unwrap();
    insert(
        &mut v,
        "c-child-1",
        "INSERT INTO p_child (id, parent_id) VALUES ('c', 'p')",
    )
    .unwrap();

    // Undo of the parent's insert would orphan the child.
    match undo(&mut v, "u-parent-1", "c-parent-1") {
        Err(CmdError::Rejected(m)) => assert!(m.contains("p_child"), "{m}"),
        other => panic!("{other:?}"),
    }
    // Undo the child first, then the parent is free.
    undo(&mut v, "u-child-1", "c-child-1").unwrap();
    undo(&mut v, "u-parent-2", "c-parent-1").unwrap();

    // A new row may not point at a removed row.
    match insert(
        &mut v,
        "c-child-2",
        "INSERT INTO p_child (id, parent_id) VALUES ('d', 'p')",
    ) {
        Err(CmdError::Rejected(m)) => assert!(m.contains("removed"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert!(v.integrity().unwrap().is_empty());
}

#[test]
fn typed_commands_parse_and_run() {
    let root = tempfile::tempdir().unwrap();
    let mut v = new_vault(root.path());
    assert!(Command::parse("nope", &json!({})).is_err());
    assert!(Command::parse("setting.set", &json!({"key": "a"})).is_err());
    assert!(Command::parse("setting.set", &json!({"key": "a", "value": 1, "x": 2})).is_err());
    let args = json!({"key": "fy_start_month", "value": 4});
    let c = Command::parse("setting.set", &args).unwrap();
    let o = cmd::run(&mut v.main, &meta("t-set-1", "setting.set", &args), c).unwrap();
    assert!(o.seq.is_some());
    let args = json!({"target": "t-set-1"});
    let c = Command::parse("undo", &args).unwrap();
    cmd::run(&mut v.main, &meta("t-undo-1", "undo", &args), c).unwrap();
}
