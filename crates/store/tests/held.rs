//! Held bank lines: the user places them with import.resolve or
//! import.resolve_new, and both undo. Account health for the freshness dot.

#![allow(clippy::inconsistent_digit_grouping)] // amounts are written as rupees_paise

use pennywise_crypto::Dek;
use pennywise_store::bank::{self, Read, ReadAccount, ReadBalance, ReadLine};
use pennywise_store::check;
use pennywise_store::cmd::{self, Command};
use pennywise_store::command::{CmdError, CmdMeta};
use pennywise_store::held;
use pennywise_store::ledger;
use pennywise_store::vault::Vault;
use pennywise_store::views;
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

const SAV: &str = "sbi:savings:1234";

fn line(day: &str, amt: i64, text: &str, bal: i64, ord: i64) -> ReadLine {
    ReadLine {
        ext_ref: SAV.into(),
        posted_on: day.into(),
        text: text.into(),
        amount_minor: amt,
        balance_minor: Some(bal),
        ordinal: ord,
    }
}

fn read(lines: Vec<ReadLine>, balance: i64, as_of: &str) -> Read {
    Read {
        accounts: vec![ReadAccount {
            ext_ref: SAV.into(),
            kind: "savings".into(),
            last4: Some("1234".into()),
            name: "SBI savings ••1234".into(),
            network: None,
            quiet: false,
        }],
        lines,
        balances: vec![ReadBalance {
            ext_ref: SAV.into(),
            as_of: as_of.into(),
            amount_minor: balance,
        }],
        cards: Vec::new(),
        notes: Vec::new(),
    }
}

impl V {
    fn run(&mut self, name: &str, args: Value) -> Result<(String, Value), CmdError> {
        let id = format!("b{}", N.fetch_add(1, Ordering::SeqCst));
        let c = Command::parse(name, &args).map_err(CmdError::Rejected)?;
        let meta = CmdMeta {
            cmd_id: &id,
            name,
            args: &args,
            client: "test",
        };
        cmd::run(&mut self.v.main, &meta, c).map(|o| (id, o.result))
    }

    fn import(&mut self, conn: &str, r: &Read) -> Result<(String, Value), CmdError> {
        let id = format!("b{}", N.fetch_add(1, Ordering::SeqCst));
        let args = json!({ "connector_id": conn });
        let meta = CmdMeta {
            cmd_id: &id,
            name: "import.commit",
            args: &args,
            client: "fetcher",
        };
        bank::commit(&mut self.v.main, &meta, conn, "2026-12-10T10:00:00Z", r)
            .map(|o| (id, o.result))
    }

    fn balance(&self) -> i64 {
        views::accounts(&self.v.main)
            .unwrap()
            .iter()
            .map(|a| a.balance_minor)
            .sum()
    }

    fn txns(&self) -> i64 {
        self.v
            .main
            .query_row(
                "SELECT count(*) FROM txn WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn healthy(&mut self) {
        assert_eq!(check::ledger(&self.v.main).unwrap(), Vec::<String>::new());
        assert_eq!(
            check::derived(&mut self.v.main).unwrap(),
            Vec::<String>::new()
        );
    }
}

/// Two TEA payments on the 2nd and the 4th; a later read shows one TEA on the
/// 3rd. It could be either, so the import holds it.
fn held_vault() -> (V, String) {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let first = read(
        vec![
            line("2026-12-02", -10_00, "TEA", 990_00, 0),
            line("2026-12-04", -10_00, "TEA", 980_00, 1),
        ],
        980_00,
        "2026-12-04",
    );
    v.import(&conn, &first).unwrap();
    let second = read(
        vec![
            line("2026-12-01", -5_00, "MILK", 995_00, 0),
            line("2026-12-03", -10_00, "TEA", 985_00, 1),
        ],
        985_00,
        "2026-12-03",
    );
    let (_, r) = v.import(&conn, &second).unwrap();
    assert_eq!(r["held"], 1);
    (v, conn)
}

#[test]
fn held_line_links_to_a_candidate_and_undoes() {
    let (mut v, _) = held_vault();
    let h = held::held(&v.v.main).unwrap();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].candidates.len(), 2);
    let obs = h[0].observation_id.clone();
    let pick = h[0].candidates[0].id.clone();

    // Not a candidate: refused.
    let err = v
        .run(
            "import.resolve",
            json!({ "observation_id": obs, "txn_id": "nope" }),
        )
        .unwrap_err();
    assert!(matches!(err, CmdError::Rejected(_)));

    let before = v.txns();
    let (cmd, _) = v
        .run(
            "import.resolve",
            json!({ "observation_id": obs, "txn_id": pick }),
        )
        .unwrap();
    assert!(held::held(&v.v.main).unwrap().is_empty());
    assert_eq!(v.txns(), before);
    v.healthy();

    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(held::held(&v.v.main).unwrap().len(), 1);
    v.healthy();
}

#[test]
fn held_line_as_new_payment_and_undo() {
    let (mut v, _) = held_vault();
    let obs = held::held(&v.v.main).unwrap()[0].observation_id.clone();
    let before = v.txns();
    let bal = v.balance();
    let (cmd, _) = v
        .run("import.resolve_new", json!({ "observation_id": obs }))
        .unwrap();
    assert_eq!(v.txns(), before + 1);
    assert_eq!(v.balance(), bal - 10_00);
    assert!(held::held(&v.v.main).unwrap().is_empty());
    // Twice is refused: the line is no longer waiting.
    assert!(
        v.run("import.resolve_new", json!({ "observation_id": obs }))
            .is_err()
    );
    v.healthy();

    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(v.txns(), before);
    assert_eq!(v.balance(), bal);
    assert_eq!(held::held(&v.v.main).unwrap().len(), 1);
    v.healthy();
}

#[test]
fn health_reports_fetch_time_and_chain_break() {
    let (v, _) = held_vault();
    let h = held::health(&v.v.main).unwrap();
    assert_eq!(h.len(), 1);
    assert!(h[0].fetched_at.is_some());
    assert_eq!(h[0].held, 1);
    // The test lines are a clean chain inside each read.
    assert_eq!(h[0].chain_break_on, None);
}
