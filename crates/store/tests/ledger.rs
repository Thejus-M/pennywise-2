//! Phase 2 ledger: accounts, manual payments, splits, derived totals, undo, and
//! safe migration of old vaults (`docs/PLAN.md` section 7, Phase 2).

use pennywise_core::account::{Kind, Purpose};
use pennywise_core::flow::Flow;
use pennywise_core::rail::{Rail, Status};
use pennywise_crypto::Dek;
use pennywise_store::check;
use pennywise_store::cmd::{self, Command};
use pennywise_store::command::{CmdError, CmdMeta, Outcome};
use pennywise_store::db::Db;
use pennywise_store::ledger;
use pennywise_store::migrate;
use pennywise_store::vault::{self, Vault};
use pennywise_store::views::{self, TxnFilter};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

static N: AtomicU64 = AtomicU64::new(0);

struct V {
    _dir: tempfile::TempDir,
    v: Vault,
}

fn vault() -> V {
    let dir = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::now_v7().to_string();
    let mut v = Vault::create(dir.path(), &id, &Dek::generate().unwrap()).unwrap();
    ledger::seed(&mut v.main).unwrap();
    V { _dir: dir, v }
}

impl V {
    fn run(&mut self, name: &str, args: Value) -> Result<(String, Outcome), CmdError> {
        let id = format!("t{}", N.fetch_add(1, Ordering::SeqCst));
        let c = Command::parse(name, &args).map_err(CmdError::Rejected)?;
        let meta = CmdMeta {
            cmd_id: &id,
            name,
            args: &args,
            client: "test",
        };
        cmd::run(&mut self.v.main, &meta, c).map(|o| (id, o))
    }

    fn ok(&mut self, name: &str, args: Value) -> (String, Value) {
        let (id, o) = self.run(name, args).unwrap();
        (id, o.result)
    }

    fn new_id(&mut self, name: &str, args: Value) -> (String, String) {
        let (cmd, r) = self.ok(name, args);
        (cmd, r["id"].as_str().unwrap().to_string())
    }

    fn cat(&self, key: &str) -> String {
        self.v
            .main
            .query_row("SELECT id FROM category WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .unwrap()
    }

    fn healthy(&mut self) {
        assert_eq!(check::ledger(&self.v.main).unwrap(), Vec::<String>::new());
        assert_eq!(
            check::derived(&mut self.v.main).unwrap(),
            Vec::<String>::new()
        );
        assert!(self.v.integrity().unwrap().is_empty());
    }

    fn month(&self, m: &str) -> views::MonthView {
        views::month(&self.v.main, views::parse_month(m).unwrap()).unwrap()
    }

    fn balance(&self, account: &str) -> i64 {
        views::accounts(&self.v.main)
            .unwrap()
            .into_iter()
            .find(|a| a.id == account)
            .unwrap()
            .balance_minor
    }
}

fn spend(account: &str, on: &str, amount: &str, text: &str) -> Value {
    json!({"account_id": account, "booked_on": on, "direction": "out", "amount": amount, "text": text})
}

#[test]
fn sql_lists_match_core_enums() {
    let sql = include_str!("../migrations/main/0002_ledger.sql");
    for (col, list) in [
        ("kind", Kind::sql_list()),
        ("purpose", Purpose::sql_list()),
        ("flow_default", Flow::sql_list()),
        ("flow", Flow::sql_list()),
        ("rail", Rail::sql_list()),
        ("status", Status::sql_list()),
    ] {
        assert!(sql.contains(&format!("{col} IN ({list})")), "{col}");
    }
}

#[test]
fn seed_is_idempotent_and_cannot_be_undone() {
    let mut t = vault();
    let n: i64 =
        t.v.main
            .query_row("SELECT count(*) FROM category", [], |r| r.get(0))
            .unwrap();
    assert_eq!(
        n as usize,
        pennywise_core::category::seed_in().categories.len()
    );
    ledger::seed(&mut t.v.main).unwrap();
    let again: i64 =
        t.v.main
            .query_row("SELECT count(*) FROM category", [], |r| r.get(0))
            .unwrap();
    assert_eq!(n, again);
    let target = format!(
        "seed.categories.IN.v{}",
        pennywise_core::category::seed_in().version
    );
    let r = t.run("undo", json!({ "target": target }));
    assert!(matches!(r, Err(CmdError::Rejected(m)) if m.contains("stay as they are")));
    t.healthy();
}

#[test]
fn a_new_seed_version_renames_and_hides_built_ins_but_keeps_user_names() {
    let mut t = vault();
    let name = |t: &V, key: &str| -> (String, bool) {
        t.v.main
            .query_row(
                "SELECT name, archived_at IS NOT NULL FROM category WHERE key = ?1",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    };
    // As an older vault had them: the old built-in name, a name the user chose,
    // and a built-in that is no longer offered still showing.
    t.v.main
        .execute_batch(
            "UPDATE category SET name = 'Eating out' WHERE key = 'food_out';
             UPDATE category SET name = 'Kirana' WHERE key = 'groceries';
             UPDATE category SET archived_at = NULL WHERE key = 'tax';",
        )
        .unwrap();
    let v = pennywise_core::category::seed_in().version;
    t.v.main
        .execute(
            "DELETE FROM command_log WHERE cmd_id = ?1",
            [format!("seed.categories.IN.v{v}")],
        )
        .unwrap();
    ledger::seed(&mut t.v.main).unwrap();
    assert_eq!(name(&t, "food_out"), ("Food Out".into(), false));
    assert_eq!(name(&t, "groceries"), ("Kirana".into(), false));
    assert_eq!(name(&t, "tax"), ("Taxes".into(), true));
    assert_eq!(name(&t, "rewards.refund"), ("Refund".into(), false));
}

#[test]
fn manual_payments_drive_month_totals_and_balance() {
    let mut t = vault();
    let (_, bank) = t.new_id(
        "account.create",
        json!({"name": "Savings", "kind": "savings", "opening": "25,000", "opening_date": "2026-03-31"}),
    );
    assert_eq!(t.balance(&bank), 2_500_000);

    // A payment on the opening day is inside the opening balance.
    t.ok("txn.create", spend(&bank, "2026-03-31", "100", "old tea"));
    assert_eq!(t.balance(&bank), 2_500_000);

    let tea = t.cat("food_out.restaurants");
    let mut a = spend(&bank, "2026-04-02", "250", "Tea stall");
    a["category_id"] = json!(tea);
    let (_, tea_txn) = t.new_id("txn.create", a);
    assert_eq!(t.balance(&bank), 2_475_000);
    let m = t.month("2026-04");
    assert_eq!((m.income_minor, m.expense_minor), (0, 25_000));
    assert_eq!(m.discretionary_minor, 25_000);

    // Money in with no category is not counted until classified.
    let (_, credit) = t.new_id(
        "txn.create",
        json!({"account_id": bank, "booked_on": "2026-04-05", "direction": "in", "amount": "5000", "text": "NEFT from someone"}),
    );
    let m = t.month("2026-04");
    assert_eq!(m.income_minor, 0);
    assert_eq!(m.unclassified_in_minor, 500_000);
    assert_eq!(m.n_to_review, 1);
    assert_eq!(t.balance(&bank), 2_975_000);

    let salary = t.cat("salary.monthly");
    let (cat_cmd, _) = t.ok(
        "txn.categorise",
        json!({"id": credit, "category_id": salary}),
    );
    let m = t.month("2026-04");
    assert_eq!((m.income_minor, m.unclassified_in_minor), (500_000, 0));
    assert_eq!(m.n_to_review, 0);

    // Undo puts it back; history lists both commands.
    t.ok("undo", json!({"target": cat_cmd}));
    assert_eq!(t.month("2026-04").income_minor, 0);
    let d = views::txn(&t.v.main, &credit).unwrap().unwrap();
    assert_eq!(d.history.len(), 3, "create, categorise, undo");

    // An uncategorised debit counts as spending and asks for review.
    t.ok("txn.create", spend(&bank, "2026-04-06", "40", "Something"));
    let m = t.month("2026-04");
    assert_eq!(m.expense_minor, 29_000);
    assert_eq!(m.n_uncategorised, 1);

    // Delete (void) removes it from totals; restore brings it back.
    t.ok("txn.void", json!({"id": tea_txn}));
    assert_eq!(t.month("2026-04").expense_minor, 4_000);
    assert_eq!(
        t.balance(&bank),
        2_975_000 + 25_000 - 25_000 + 25_000 - 4_000
    );
    t.ok("txn.restore", json!({"id": tea_txn}));
    assert_eq!(t.month("2026-04").expense_minor, 29_000);

    let list = views::txns(
        &t.v.main,
        &TxnFilter {
            q: Some("TEA".into()),
            ..TxnFilter::default()
        },
    )
    .unwrap();
    assert_eq!(list.len(), 2);
    t.healthy();
}

#[test]
fn splits_sum_exactly_and_undo() {
    let mut t = vault();
    let (_, card) = t.new_id(
        "account.create",
        json!({"name": "Card", "kind": "credit_card", "opening_date": "2026-04-01", "card": {"limit": "1l", "statement_day": 15, "due_day": 5}}),
    );
    let (_, x) = t.new_id("txn.create", spend(&card, "2026-04-10", "1000", "Shop"));
    let r = t.run(
        "alloc.set",
        json!({"txn_id": x, "lines": [{"amount": "-600"}, {"amount": "-300"}]}),
    );
    assert!(matches!(r, Err(CmdError::Rejected(m)) if m.contains("add up")));
    let (groc, home) = (t.cat("groceries.provisions"), t.cat("shopping.home"));
    let (split, _) = t.ok(
        "alloc.set",
        json!({"txn_id": x, "lines": [
            {"amount": "-600", "category_id": groc},
            {"amount": "-400", "category_id": home}]}),
    );
    let m = t.month("2026-04");
    assert_eq!(m.expense_minor, 100_000);
    assert_eq!(m.essential_minor, 60_000);
    assert_eq!(m.discretionary_minor, 40_000);
    // A split payment's amount cannot change under its lines.
    let r = t.run("txn.update", json!({"id": x, "amount": "999"}));
    assert!(matches!(r, Err(CmdError::Rejected(_))));
    t.healthy();
    t.ok("undo", json!({"target": split}));
    assert_eq!(t.month("2026-04").essential_minor, 0);
    assert_eq!(t.balance(&card), -100_000);
    t.healthy();
}

#[test]
fn stale_edits_conflict_and_dangling_undo_is_refused() {
    let mut t = vault();
    let (_, bank) = t.new_id(
        "account.create",
        json!({"name": "B", "kind": "savings", "opening_date": "2026-04-01"}),
    );
    let (create, x) = t.new_id("txn.create", spend(&bank, "2026-04-02", "10", "x"));
    let seen = views::txn(&t.v.main, &x).unwrap().unwrap().updated_at;
    std::thread::sleep(std::time::Duration::from_millis(5));
    t.ok(
        "txn.update",
        json!({"id": x, "text": "first", "if_updated_at": seen}),
    );
    let r = t.run(
        "txn.update",
        json!({"id": x, "text": "second", "if_updated_at": seen}),
    );
    assert!(matches!(r, Err(CmdError::Conflict(_))), "{r:?}");

    // The payment changed after it was created: undo of the create is a conflict.
    let r = t.run("undo", json!({"target": create}));
    assert!(matches!(r, Err(CmdError::Conflict(_))), "{r:?}");
    // Undoing a create while a note still points at the payment would orphan it.
    let (create2, y) = t.new_id("txn.create", spend(&bank, "2026-04-03", "20", "y"));
    t.ok("txn.note", json!({"id": y, "note": "keep me"}));
    let r = t.run("undo", json!({"target": create2}));
    assert!(
        matches!(&r, Err(CmdError::Rejected(m)) if m.contains("a note")),
        "{r:?}"
    );
    // Bank lines cannot be edited.
    t.v.main
        .execute("UPDATE _ctx SET cmd_id = 'x'", [])
        .unwrap();
    t.v.main
        .execute("UPDATE txn SET origin = 'import' WHERE id = ?1", [&x])
        .unwrap();
    t.v.main
        .execute("UPDATE _ctx SET cmd_id = NULL", [])
        .unwrap();
    let r = t.run("txn.update", json!({"id": x, "text": "nope"}));
    assert!(matches!(r, Err(CmdError::Rejected(m)) if m.contains("bank line")));
}

#[test]
fn old_vault_migrates_after_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::now_v7().to_string();
    let dek = Dek::generate().unwrap();
    let mut v = Vault::create_at_version(dir.path(), &id, &dek, 1).unwrap();
    let args = json!({"key": "note", "value": "kept"});
    let meta = CmdMeta {
        cmd_id: "old-1",
        name: "setting.set",
        args: &args,
        client: "test",
    };
    cmd::run(
        &mut v.main,
        &meta,
        Command::parse("setting.set", &args).unwrap(),
    )
    .unwrap();
    assert!(v.versions().unwrap().pending());
    v.close().unwrap();

    let mut v = Vault::open(dir.path(), &id, &dek).unwrap();
    assert!(!v.versions().unwrap().pending());
    assert_eq!(
        pennywise_store::settings::get(&v.main, "note").unwrap(),
        Some(json!("kept"))
    );
    ledger::seed(&mut v.main).unwrap();
    assert!(v.integrity().unwrap().is_empty());
    v.close().unwrap();

    let backup = vault::dir_for(dir.path(), &id).unwrap().join(format!(
        "backups/pre-m1-b{}",
        migrate::latest(migrate::Kind::Blobs)
    ));
    let old = Db::open_keyed(
        &backup.join(vault::MAIN_FILE),
        &dek.sqlcipher_key(vault::MAIN_LABEL),
    )
    .unwrap();
    assert_eq!(migrate::version(&old).unwrap(), 1);
    drop(old);
    // A second open neither fails on the existing backup nor makes another.
    Vault::open(dir.path(), &id, &dek).unwrap().close().unwrap();
    let n = std::fs::read_dir(backup.parent().unwrap()).unwrap().count();
    assert_eq!(n, 1);
}

// Random command sequences: after every step the derived tables equal a full
// recompute, and the ledger invariants hold.
#[derive(Clone, Debug)]
enum Op {
    Create { day: u8, amount: i64, out: bool },
    Categorise { pick: usize, cat: usize },
    Clear { pick: usize },
    Void { pick: usize },
    Split { pick: usize },
    Undo { pick: usize },
}

fn op() -> impl proptest::strategy::Strategy<Value = Op> {
    use proptest::prelude::*;
    prop_oneof![
        3 => (1u8..=28, 1i64..500_000, any::<bool>()).prop_map(|(day, amount, out)| Op::Create { day, amount, out }),
        2 => (any::<usize>(), any::<usize>()).prop_map(|(pick, cat)| Op::Categorise { pick, cat }),
        1 => any::<usize>().prop_map(|pick| Op::Clear { pick }),
        1 => any::<usize>().prop_map(|pick| Op::Void { pick }),
        1 => any::<usize>().prop_map(|pick| Op::Split { pick }),
        2 => any::<usize>().prop_map(|pick| Op::Undo { pick }),
    ]
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(12))]
    #[test]
    fn derived_tables_always_equal_a_recompute(ops in proptest::collection::vec(op(), 1..25)) {
        let mut t = vault();
        let (_, bank) = t.new_id(
            "account.create",
            json!({"name": "B", "kind": "savings", "opening": "1000", "opening_date": "2026-04-03"}),
        );
        let cats: Vec<String> = ["salary.monthly", "groceries.produce", "returns.maturity", "rewards.refund", "adjust"]
            .iter()
            .map(|k| t.cat(k))
            .collect();
        let mut txns: Vec<(String, i64)> = vec![];
        let mut cmds: Vec<String> = vec![];
        for o in ops {
            let r = match o {
                Op::Create { day, amount, out } => {
                    let a = json!({"account_id": bank, "booked_on": format!("2026-04-{day:02}"),
                        "direction": if out { "out" } else { "in" }, "amount": {"minor": amount}, "text": "p"});
                    t.run("txn.create", a).map(|(c, o)| {
                        txns.push((o.result["id"].as_str().unwrap().to_string(), if out { -amount } else { amount }));
                        c
                    })
                }
                Op::Categorise { pick, cat } if !txns.is_empty() => {
                    let id = &txns[pick % txns.len()].0;
                    t.run("txn.categorise", json!({"id": id, "category_id": cats[cat % cats.len()]})).map(|r| r.0)
                }
                Op::Clear { pick } if !txns.is_empty() => {
                    let id = &txns[pick % txns.len()].0;
                    t.run("txn.categorise", json!({"id": id, "category_id": null})).map(|r| r.0)
                }
                Op::Void { pick } if !txns.is_empty() => {
                    let id = &txns[pick % txns.len()].0;
                    t.run("txn.void", json!({"id": id})).map(|r| r.0)
                }
                Op::Split { pick } if !txns.is_empty() => {
                    let (id, amount) = &txns[pick % txns.len()];
                    let first = amount / 2;
                    if first == 0 { continue; }
                    t.run("alloc.set", json!({"txn_id": id, "lines": [
                        {"amount": {"minor": first}, "category_id": cats[1]},
                        {"amount": {"minor": amount - first}}]})).map(|r| r.0)
                }
                Op::Undo { pick } if !cmds.is_empty() => {
                    let target = cmds[pick % cmds.len()].clone();
                    t.run("undo", json!({"target": target})).map(|r| r.0)
                }
                _ => continue,
            };
            match r {
                Ok(c) => cmds.push(c),
                Err(CmdError::Rejected(_)) | Err(CmdError::Conflict(_)) => {}
                Err(e) => panic!("{e}"),
            }
            proptest::prop_assert_eq!(check::ledger(&t.v.main).unwrap(), Vec::<String>::new());
            proptest::prop_assert_eq!(check::derived(&mut t.v.main).unwrap(), Vec::<String>::new());
        }
        // The balance is opening + every counted payment after the opening day.
        let want: i64 = 100_000 + t.v.main.query_row(
            "SELECT coalesce(sum(amount_minor), 0) FROM txn WHERE deleted_at IS NULL \
             AND status = 'settled' AND booked_on > '2026-04-03'", [], |r| r.get::<_, i64>(0)).unwrap();
        proptest::prop_assert_eq!(t.balance(&bank), want);
    }
}
