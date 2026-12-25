//! Phase 0 tests: vault encryption, history triggers, delete guard, command bus,
//! undo and user provisioning (`docs/PLAN.md` section 7, `docs/PRINCIPLES.md`).

use pennywise_crypto::Dek;
use pennywise_store::command::{self, CmdError, CmdMeta};
use pennywise_store::history;
use pennywise_store::system::{
    self as system, AUTH_FAILED, KdfPolicy, LOCKOUT_AFTER, Role, System,
};
use pennywise_store::vault::{self, Vault};
use rusqlite::Transaction;
use serde_json::{Value, json};
use std::path::Path;

const CANARY: &str = "CANARY-5e1d-PRIVATE-MERCHANT";

fn vault_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

fn contains(path: &Path, needle: &str) -> bool {
    std::fs::read(path)
        .map(|b| b.windows(needle.len()).any(|w| w == needle.as_bytes()))
        .unwrap_or(false)
}

fn all_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(all_files(&p));
        } else {
            out.push(p);
        }
    }
    out
}

fn meta<'a>(cmd_id: &'a str, name: &'a str, args: &'a Value) -> CmdMeta<'a> {
    CmdMeta {
        cmd_id,
        name,
        args,
        client: "test",
    }
}

fn set_setting(tx: &Transaction, key: &str, value: &Value) -> Result<Value, CmdError> {
    tx.execute(
        "INSERT INTO setting (key, value, updated_at) VALUES (?1, ?2, 'now') \
         ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at, deleted_at = NULL",
        rusqlite::params![key, value.to_string()],
    )?;
    Ok(json!({ "key": key }))
}

fn setting(v: &Vault, key: &str) -> Option<(String, Option<String>)> {
    use rusqlite::OptionalExtension;
    v.main
        .query_row(
            "SELECT value, deleted_at FROM setting WHERE key = ?1",
            [key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .unwrap()
}

fn new_vault(root: &Path) -> (Vault, Dek) {
    let dek = Dek::generate().unwrap();
    let v = Vault::create(root, &vault_id(), &dek).unwrap();
    (v, dek)
}

// ------------------------------------------------------------------ privacy

#[test]
fn vault_files_and_backup_hold_no_plaintext_and_need_the_key() {
    let root = tempfile::tempdir().unwrap();
    let (mut v, dek) = new_vault(root.path());
    let id = v.id.clone();
    command::execute(&mut v.main, &meta("c1", "setting.set", &json!({})), |tx| {
        set_setting(tx, "merchant", &json!(CANARY))
    })
    .unwrap();

    let bk = root.path().join("backup");
    v.backup_to(&bk, &dek).unwrap();
    v.close().unwrap();

    for f in all_files(root.path()) {
        assert!(!contains(&f, CANARY), "plaintext canary in {}", f.display());
    }

    // The right key opens the vault; another key does not.
    let v = Vault::open(root.path(), &id, &dek).unwrap();
    assert_eq!(setting(&v, "merchant").unwrap().0, format!("\"{CANARY}\""));
    assert!(v.integrity().unwrap().is_empty(), "{:?}", v.integrity());
    v.close().unwrap();
    assert!(Vault::open(root.path(), &id, &Dek::generate().unwrap()).is_err());

    // The backup is a working vault under the same key.
    let restored = root.path().join("restored");
    std::fs::create_dir_all(restored.join("vaults")).unwrap();
    std::fs::rename(&bk, restored.join("vaults").join(&id)).unwrap();
    let r = Vault::open(&restored, &id, &dek).unwrap();
    assert_eq!(setting(&r, "merchant").unwrap().0, format!("\"{CANARY}\""));
    assert!(r.integrity().unwrap().is_empty());
}

#[test]
fn vault_ids_cannot_be_paths() {
    let root = tempfile::tempdir().unwrap();
    let dek = Dek::generate().unwrap();
    for bad in ["../x", "a/b", "", "not-a-uuid"] {
        assert!(Vault::create(root.path(), bad, &dek).is_err(), "{bad}");
        assert!(vault::dir_for(root.path(), bad).is_err());
    }
}

// ------------------------------------------------------------------ auditability

#[test]
fn every_user_table_has_history_and_guard_triggers() {
    let root = tempfile::tempdir().unwrap();
    let (v, _) = new_vault(root.path());
    assert!(history::missing_triggers(&v.main, true).unwrap().is_empty());
    assert!(
        history::missing_triggers(&v.blobs, false)
            .unwrap()
            .is_empty()
    );
    assert!(
        history::user_tables(&v.main)
            .unwrap()
            .contains(&"setting".to_string())
    );

    // A table added later gets triggers when the generator runs (as after a migration).
    v.main
        .execute_batch("CREATE TABLE note (id TEXT PRIMARY KEY, body TEXT, deleted_at TEXT)")
        .unwrap();
    assert_eq!(history::missing_triggers(&v.main, true).unwrap().len(), 4);
    history::install(&v.main, true).unwrap();
    assert!(history::missing_triggers(&v.main, true).unwrap().is_empty());

    // An open of a vault that is up to date writes no trigger; one that an older build wrote is made new.
    let schema = || -> i64 {
        v.main
            .query_row("PRAGMA schema_version", [], |r| r.get(0))
            .unwrap()
    };
    let sql = || -> String {
        v.main
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE name = '_h_upd_note'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    };
    let (was, good) = (schema(), sql());
    history::install(&v.main, true).unwrap();
    assert_eq!(schema(), was);
    v.main
        .execute_batch("DROP TRIGGER _h_upd_note; CREATE TRIGGER _h_upd_note AFTER UPDATE ON note BEGIN SELECT 1; END;")
        .unwrap();
    history::install(&v.main, true).unwrap();
    assert_eq!(sql(), good);

    // A BLOB column in a user table is refused.
    v.main
        .execute_batch("CREATE TABLE bad (id TEXT PRIMARY KEY, b BLOB, deleted_at TEXT)")
        .unwrap();
    let e = history::install(&v.main, true).err().unwrap();
    assert!(e.to_string().contains("BLOB"), "{e}");
    v.main.execute_batch("DROP TABLE bad").unwrap();

    // A user table without deleted_at is refused: undo could not soft-delete.
    v.main
        .execute_batch("CREATE TABLE bad2 (id TEXT PRIMARY KEY, body TEXT)")
        .unwrap();
    let e = history::install(&v.main, true).err().unwrap();
    assert!(e.to_string().contains("deleted_at"), "{e}");
}

#[test]
fn changes_are_recorded_with_their_command() {
    let root = tempfile::tempdir().unwrap();
    let (mut v, _) = new_vault(root.path());
    let out = command::execute(
        &mut v.main,
        &meta("c1", "setting.set", &json!({"k": "a"})),
        |tx| {
            set_setting(tx, "a", &json!(1))?;
            set_setting(tx, "a", &json!(2))
        },
    )
    .unwrap();
    let (from, to) = out.seq.unwrap();
    assert_eq!(to - from, 1, "two history rows");
    let rows: Vec<(String, String, Option<String>)> = v
        .main
        .prepare("SELECT op, cmd_id, new FROM history ORDER BY seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, "insert");
    assert_eq!(rows[1].0, "update");
    assert!(rows.iter().all(|r| r.1 == "c1"));
    let ctx: Option<String> = v
        .main
        .query_row("SELECT cmd_id FROM _ctx", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ctx, None, "context cleared after the command");
}

#[test]
fn hard_delete_is_refused_except_in_purge_mode() {
    let root = tempfile::tempdir().unwrap();
    let (mut v, _) = new_vault(root.path());
    command::execute(&mut v.main, &meta("c1", "setting.set", &json!({})), |tx| {
        set_setting(tx, "a", &json!(1))
    })
    .unwrap();
    let err = v
        .main
        .execute("DELETE FROM setting WHERE key = 'a'", [])
        .unwrap_err();
    assert!(err.to_string().contains("delete refused"), "{err}");
    assert!(setting(&v, "a").is_some());

    // The same refusal inside a command rolls the whole command back.
    let r = command::execute(&mut v.main, &meta("c2", "setting.drop", &json!({})), |tx| {
        set_setting(tx, "b", &json!(1))?;
        tx.execute("DELETE FROM setting WHERE key = 'a'", [])?;
        Ok(Value::Null)
    });
    // The guard's RAISE(ABORT) is a constraint failure: a recorded rejection.
    assert!(
        matches!(&r, Err(CmdError::Rejected(m)) if m.contains("delete refused")),
        "{r:?}"
    );
    assert!(setting(&v, "b").is_none(), "partial command rolled back");

    // A purge command allows it, and the delete is in history with its cmd_id.
    command::purge(&mut v.main, &meta("p1", "purge", &json!({})), |tx| {
        tx.execute("DELETE FROM setting WHERE key = 'a'", [])?;
        Ok(Value::Null)
    })
    .unwrap();
    assert!(setting(&v, "a").is_none());
    let ops: i64 = v
        .main
        .query_row(
            "SELECT count(*) FROM history WHERE op = 'delete' AND cmd_id = 'p1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ops, 1);
    // And the switch is off again afterwards.
    assert!(
        v.main.execute("DELETE FROM setting", []).is_ok(),
        "no rows left to refuse"
    );
    command::execute(&mut v.main, &meta("c3", "setting.set", &json!({})), |tx| {
        set_setting(tx, "c", &json!(1))
    })
    .unwrap();
    assert!(
        v.main
            .execute("DELETE FROM setting WHERE key = 'c'", [])
            .is_err()
    );
}

// ------------------------------------------------------------------ command bus

#[test]
fn replaying_a_command_does_not_run_it_twice() {
    let root = tempfile::tempdir().unwrap();
    let (mut v, _) = new_vault(root.path());
    let mut runs = 0;
    let args = json!({"key": "a"});
    let first = command::execute(&mut v.main, &meta("same-id", "setting.set", &args), |tx| {
        runs += 1;
        set_setting(tx, "a", &json!(1))
    })
    .unwrap();
    let again = command::execute(&mut v.main, &meta("same-id", "setting.set", &args), |tx| {
        runs += 1;
        set_setting(tx, "a", &json!(99))
    })
    .unwrap();
    assert_eq!(runs, 1);
    assert!(again.replayed && !first.replayed);
    assert_eq!(again.result, first.result);
    assert_eq!(again.seq, first.seq);
    assert_eq!(setting(&v, "a").unwrap().0, "1");

    // The same cmd_id for another command is refused.
    let r = command::execute(&mut v.main, &meta("same-id", "other.cmd", &args), |_| {
        Ok(Value::Null)
    });
    assert!(matches!(r, Err(CmdError::Rejected(_))));
}

#[test]
fn a_rejected_command_is_rolled_back_recorded_and_replayed_as_rejected() {
    let root = tempfile::tempdir().unwrap();
    let (mut v, _) = new_vault(root.path());
    let r = command::execute(&mut v.main, &meta("r1", "setting.set", &json!({})), |tx| {
        set_setting(tx, "a", &json!(1))?;
        Err(CmdError::Rejected("amount must be positive".into()))
    });
    assert!(matches!(r, Err(CmdError::Rejected(ref m)) if m == "amount must be positive"));
    assert!(setting(&v, "a").is_none());
    let again = command::execute(&mut v.main, &meta("r1", "setting.set", &json!({})), |_| {
        panic!("must not run again")
    });
    assert!(matches!(again, Err(CmdError::Rejected(ref m)) if m == "amount must be positive"));
    let outcome: String = v
        .main
        .query_row(
            "SELECT outcome FROM command_log WHERE cmd_id = 'r1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(outcome, "rejected");
}

#[test]
fn undo_restores_updates_and_soft_deletes_inserts() {
    let root = tempfile::tempdir().unwrap();
    let (mut v, _) = new_vault(root.path());
    let e = json!({});
    command::execute(&mut v.main, &meta("c1", "setting.set", &e), |tx| {
        set_setting(tx, "a", &json!("old"))
    })
    .unwrap();
    command::execute(&mut v.main, &meta("c2", "setting.set", &e), |tx| {
        set_setting(tx, "a", &json!("new"))?;
        set_setting(tx, "b", &json!("added"))
    })
    .unwrap();

    let out = command::undo(&mut v.main, &meta("u1", "undo", &e), "c2").unwrap();
    assert_eq!(out.result["rows"], 2);
    assert_eq!(setting(&v, "a").unwrap(), ("\"old\"".into(), None));
    let b = setting(&v, "b").unwrap();
    assert!(b.1.is_some(), "inserted row is soft-deleted, not removed");

    // Undo of the undo brings the change back (redo).
    command::undo(&mut v.main, &meta("u2", "undo", &e), "u1").unwrap();
    assert_eq!(setting(&v, "a").unwrap().0, "\"new\"");
    assert_eq!(setting(&v, "b").unwrap(), ("\"added\"".into(), None));
}

#[test]
fn undo_after_a_later_change_is_a_conflict_and_changes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let (mut v, _) = new_vault(root.path());
    let e = json!({});
    command::execute(&mut v.main, &meta("c1", "setting.set", &e), |tx| {
        set_setting(tx, "a", &json!(1))
    })
    .unwrap();
    command::execute(&mut v.main, &meta("c2", "setting.set", &e), |tx| {
        set_setting(tx, "a", &json!(2))
    })
    .unwrap();
    command::execute(&mut v.main, &meta("c3", "setting.set", &e), |tx| {
        set_setting(tx, "a", &json!(3))
    })
    .unwrap();

    let r = command::undo(&mut v.main, &meta("u1", "undo", &e), "c2");
    match r {
        Err(CmdError::Conflict(c)) => {
            assert_eq!(c["table"], "setting");
            assert_eq!(c["current"]["value"], "3");
        }
        other => panic!("expected conflict, got {other:?}"),
    }
    assert_eq!(setting(&v, "a").unwrap().0, "3");
    assert!(command::undo(&mut v.main, &meta("u2", "undo", &e), "nope").is_err());
}

// ------------------------------------------------------------------ users and slots

#[test]
fn users_unlock_with_password_or_recovery_code_only() {
    let root = tempfile::tempdir().unwrap();
    let mut sys = System::init(root.path(), KdfPolicy::INSECURE_TESTS).unwrap();
    let anu = sys
        .add_user("Anu", Role::User, "anu-long-password-1")
        .unwrap();
    let ben = sys
        .add_user("ben", Role::Admin, "ben-long-password-2")
        .unwrap();
    assert_ne!(anu.vault_id, ben.vault_id);
    assert!(
        sys.add_user("anu", Role::User, "another-password-3")
            .is_err(),
        "names are case-insensitive"
    );
    assert!(sys.add_user("cat", Role::User, "short").is_err());
    assert!(
        sys.add_user("../etc", Role::User, "cat-long-password-4")
            .is_err()
    );

    // Password unlock opens only the user's own vault.
    let a = sys
        .unlock_with_password("ANU", "anu-long-password-1")
        .unwrap();
    assert_eq!(a.vault_id, anu.vault_id);
    let mut va = sys.open_vault(&a).unwrap();
    command::execute(&mut va.main, &meta("c1", "setting.set", &json!({})), |tx| {
        set_setting(tx, "merchant", &json!(CANARY))
    })
    .unwrap();
    va.close().unwrap();
    // Anu's key cannot open Ben's vault.
    assert!(Vault::open(root.path(), &ben.vault_id, &a.dek).is_err());

    // Wrong password and unknown user give the same answer.
    for (u, p) in [
        ("anu", "wrong-password-xx"),
        ("nobody", "anu-long-password-1"),
    ] {
        let e = sys.unlock_with_password(u, p).err().unwrap();
        assert_eq!(e.to_string(), AUTH_FAILED);
    }

    // Recovery code unlocks, then a new password works and the old one does not.
    let typed = anu.recovery.display().to_lowercase().replace('-', " ");
    let r = sys.unlock_with_recovery("anu", &typed).unwrap();
    // A recovery login must set a new password AND get a new recovery code.
    let pw = system::prepare_password(KdfPolicy::INSECURE_TESTS, "anu-new-password-5").unwrap();
    let (code2, rc) = system::prepare_recovery(KdfPolicy::INSECURE_TESTS).unwrap();
    sys.reset_after_recovery(&r, &pw, &rc).unwrap();
    assert!(
        sys.unlock_with_recovery("anu", &typed).is_err(),
        "old code is dead"
    );
    assert!(sys.unlock_with_recovery("anu", code2.display()).is_ok());
    assert!(
        sys.unlock_with_password("anu", "anu-long-password-1")
            .is_err()
    );
    let a2 = sys
        .unlock_with_password("anu", "anu-new-password-5")
        .unwrap();
    let va = sys.open_vault(&a2).unwrap();
    assert_eq!(
        setting(&va, "merchant").unwrap().0,
        format!("\"{CANARY}\""),
        "same data after the change"
    );
    va.close().unwrap();
    assert!(sys.unlock_with_recovery("anu", "AAAA-AAAA").is_err());

    let users = sys.users().unwrap();
    assert_eq!(
        users
            .iter()
            .map(|u| u.username.as_str())
            .collect::<Vec<_>>(),
        ["anu", "ben"]
    );
    sys.close().unwrap();

    // system.db never holds vault content.
    assert!(!contains(&root.path().join("system.db"), CANARY));
    for f in all_files(root.path()) {
        assert!(!contains(&f, CANARY), "plaintext canary in {}", f.display());
    }
}

#[test]
fn a_panic_inside_a_purge_turns_deletes_off_again() {
    let root = tempfile::tempdir().unwrap();
    let (mut v, _) = new_vault(root.path());
    command::execute(&mut v.main, &meta("c1", "setting.set", &json!({})), |tx| {
        set_setting(tx, "a", &json!(1))
    })
    .unwrap();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = command::purge(&mut v.main, &meta("p1", "purge", &json!({})), |_| {
            panic!("handler bug")
        });
    }));
    assert!(r.is_err());
    assert!(
        v.main
            .execute("DELETE FROM setting WHERE key = 'a'", [])
            .is_err()
    );
}

#[test]
fn writes_outside_a_command_are_reported() {
    let root = tempfile::tempdir().unwrap();
    let (v, _) = new_vault(root.path());
    assert!(v.integrity().unwrap().is_empty());
    v.main
        .execute(
            "INSERT INTO setting (key, value, updated_at) VALUES ('x', '1', 'now')",
            [],
        )
        .unwrap();
    let problems = v.integrity().unwrap();
    assert!(
        problems.iter().any(|p| p.contains("outside a command")),
        "{problems:?}"
    );
}

#[test]
fn data_files_are_private_to_the_os_user() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    std::fs::create_dir(&data).unwrap();
    std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o755)).unwrap();

    let mut sys = System::init(&data, KdfPolicy::INSECURE_TESTS).unwrap();
    let u = sys
        .add_user("anu", Role::User, "anu-long-password-1")
        .unwrap();
    let who = sys
        .unlock_with_password("anu", "anu-long-password-1")
        .unwrap();
    let mut v = sys.open_vault(&who).unwrap();
    command::execute(&mut v.main, &meta("c1", "setting.set", &json!({})), |tx| {
        set_setting(tx, "a", &json!(1))
    })
    .unwrap();
    v.backup_to(&root.path().join("bk"), &who.dek).unwrap();

    assert_eq!(mode(&data), 0o700, "init tightens an existing data folder");
    assert_eq!(mode(&data.join("vaults")), 0o700);
    let vdir = data.join("vaults").join(&u.vault_id);
    assert_eq!(mode(&vdir), 0o700);
    let mut files = vec![
        data.join("system.db"),
        data.join("system.db-wal"),
        data.join("server.key"),
    ];
    for f in ["main.db", "blobs.db", "main.db-wal"] {
        files.push(vdir.join(f));
    }
    files.push(root.path().join("bk/main.db"));
    files.push(root.path().join("bk/blobs.db"));
    for f in files {
        assert!(f.exists(), "{} should exist", f.display());
        assert_eq!(mode(&f), 0o600, "{}", f.display());
    }
    v.close().unwrap();
    sys.close().unwrap();

    // Opening refuses a data folder that others can read.
    std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o755)).unwrap();
    let e = System::open(&data, KdfPolicy::INSECURE_TESTS)
        .err()
        .unwrap();
    assert!(e.to_string().contains("readable by other users"), "{e}");
}

#[test]
fn repeated_wrong_passwords_lock_the_account_with_the_same_error() {
    let root = tempfile::tempdir().unwrap();
    let mut sys = System::init(root.path(), KdfPolicy::INSECURE_TESTS).unwrap();
    sys.add_user("anu", Role::User, "anu-long-password-1")
        .unwrap();
    for _ in 0..LOCKOUT_AFTER {
        let e = sys
            .unlock_with_password("anu", "wrong-password-xx")
            .err()
            .unwrap();
        assert_eq!(e.to_string(), AUTH_FAILED);
    }
    // Now locked: even the right password gets the same answer.
    let e = sys
        .unlock_with_password("anu", "anu-long-password-1")
        .err()
        .unwrap();
    assert_eq!(e.to_string(), AUTH_FAILED);
    // An unknown user gets the same answer too.
    let e = sys
        .unlock_with_password("nobody", "anu-long-password-1")
        .err()
        .unwrap();
    assert_eq!(e.to_string(), AUTH_FAILED);
}

#[test]
fn sessions_invites_and_disable() {
    let root = tempfile::tempdir().unwrap();
    let mut sys = System::init(root.path(), KdfPolicy::INSECURE_TESTS).unwrap();
    let admin = sys
        .add_user("boss", Role::Admin, "boss-long-password")
        .unwrap();

    let token = sys.create_invite(Some(&admin.user_id), Role::User).unwrap();
    assert!(sys.invite_valid(&token).unwrap());
    let p = system::prepare_user(KdfPolicy::INSECURE_TESTS, "anu-long-password-1").unwrap();
    let anu = sys
        .commit_user("anu", Role::Admin, p, Some(&token))
        .unwrap();
    assert_eq!(
        anu.role,
        Role::User,
        "the invite sets the role, not the caller"
    );
    assert!(!sys.invite_valid(&token).unwrap(), "single use");
    let p = system::prepare_user(KdfPolicy::INSECURE_TESTS, "ravi-long-password-1").unwrap();
    assert!(
        sys.commit_user("ravi", Role::User, p, Some(&token))
            .is_err()
    );
    let p = system::prepare_user(KdfPolicy::INSECURE_TESTS, "ravi-long-password-1").unwrap();
    assert!(
        sys.commit_user("ravi", Role::User, p, Some("made-up"))
            .is_err()
    );
    assert!(
        !root.path().join("vaults").read_dir().unwrap().any(|e| {
            let id = e.unwrap().file_name().into_string().unwrap();
            id != anu.vault_id && id != admin.vault_id
        }),
        "a refused signup leaves no vault folder"
    );

    let (cookie, csrf) = sys.create_session(&anu.user_id).unwrap();
    let s = sys.session(&cookie).unwrap().unwrap();
    assert_eq!(
        (s.username.as_str(), s.csrf.as_str()),
        ("anu", csrf.as_str())
    );
    assert!(sys.session("not-a-token").unwrap().is_none());

    sys.set_user_state("anu", false).unwrap();
    assert!(
        sys.session(&cookie).unwrap().is_none(),
        "disable ends sessions"
    );
    let e = sys
        .unlock_with_password("anu", "anu-long-password-1")
        .err()
        .unwrap();
    assert_eq!(e.to_string(), AUTH_FAILED);
    sys.set_user_state("anu", true).unwrap();
    assert!(
        sys.session(&cookie).unwrap().is_none(),
        "enable does not revive them"
    );
    let (c2, _) = sys.create_session(&anu.user_id).unwrap();
    sys.revoke_session(&c2).unwrap();
    assert!(sys.session(&c2).unwrap().is_none());
}

#[test]
fn derived_tables_have_no_history_and_can_be_rebuilt() {
    let root = tempfile::tempdir().unwrap();
    let (v, _) = new_vault(root.path());
    v.main
        .execute_batch(
            "CREATE TABLE d_probe (month TEXT PRIMARY KEY, spend_minor INTEGER NOT NULL) STRICT;",
        )
        .unwrap();
    history::install(&v.main, true).unwrap();
    assert!(
        !history::user_tables(&v.main)
            .unwrap()
            .contains(&"d_probe".to_string())
    );
    v.main
        .execute("INSERT INTO d_probe VALUES ('2026-04', 100)", [])
        .unwrap();
    v.main.execute("DELETE FROM d_probe", []).unwrap();
    let n: i64 = v
        .main
        .query_row(
            "SELECT count(*) FROM history WHERE tbl = 'd_probe'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 0);
}
