//! Bank import: the first read makes the accounts with the right opening, a
//! later overlapping read adds only the new lines, and the whole import can be
//! undone.

#![allow(clippy::inconsistent_digit_grouping)] // amounts are written as rupees_paise

use pennywise_crypto::Dek;
use pennywise_store::bank::{self, Read, ReadAccount, ReadBalance, ReadLine};
use pennywise_store::check;
use pennywise_store::cmd::{self, Command};
use pennywise_store::command::{CmdError, CmdMeta};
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

#[test]
fn first_read_then_overlap_and_no_undo() {
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "sbi" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    assert_eq!(bank::window_from(&t.v.main, &conn).unwrap(), None);

    // First read: everything the bank shows. Balance after each line.
    let first = read(
        vec![
            line("2026-12-01", 5_000_00, "SALARY", 15_000_00, 0),
            line("2026-12-05", -250_00, "UPI/DR/TEA", 14_750_00, 1),
            line("2026-12-05", -250_00, "UPI/DR/TEA", 14_500_00, 2),
        ],
        14_500_00,
        "2026-12-05",
    );
    let (_, r) = t.import(&conn, &first).unwrap();
    assert_eq!(r["added"], json!(3), "{r}");
    assert_eq!(
        t.balance(),
        14_500_00,
        "opening + lines = the bank's balance"
    );
    assert_eq!(
        bank::window_from(&t.v.main, &conn).unwrap().as_deref(),
        Some("2026-12-05")
    );
    t.healthy();

    // Second read starts on the last saved day, in full, plus one new line.
    let second = read(
        vec![
            line("2026-12-05", -250_00, "UPI/DR/TEA", 14_750_00, 1),
            line("2026-12-05", -250_00, "UPI/DR/TEA", 14_500_00, 2),
            line("2026-12-07", -90_00, "UPI/DR/BUS", 14_410_00, 3),
        ],
        14_410_00,
        "2026-12-07",
    );
    let (undo_me, r) = t.import(&conn, &second).unwrap();
    assert_eq!(
        (r["added"].clone(), r["matched"].clone()),
        (json!(1), json!(2)),
        "{r}"
    );
    assert_eq!(t.txns(), 4);
    assert_eq!(t.balance(), 14_410_00);
    // The same read again changes nothing.
    let (again, r) = t.import(&conn, &second).unwrap();
    assert_eq!(r["added"], json!(0));
    t.healthy();

    // An empty read where the account has payments is refused.
    assert!(matches!(
        t.import(&conn, &read(vec![], 14_410_00, "2026-12-07")),
        Err(CmdError::Rejected(_))
    ));

    // The web app cannot add payments by hand any more.
    assert!(Command::parse_client("txn.create", &json!({})).is_err());
    assert!(
        Command::parse_client("txn.categorise", &json!({"id": "x", "category_id": null})).is_ok()
    );

    // The bank is the source of truth: no fetch can be taken back, new or old.
    for target in [again, undo_me] {
        assert!(matches!(
            t.run("undo", json!({ "target": target })),
            Err(CmdError::Rejected(_))
        ));
    }
    assert_eq!(t.txns(), 4);
    assert_eq!(t.balance(), 14_410_00);
    t.healthy();
}

#[test]
fn secrets_live_in_blobs_without_history() {
    let mut t = vault();
    let (_, r) = t
        .run("bank.add", json!({ "bank": "sbi", "label": "My SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    bank::set_secret(
        &t.v.blobs,
        &conn,
        &json!({ "username": "u", "password": "CANARY-pw" }),
    )
    .unwrap();
    bank::set_secret(
        &t.v.blobs,
        &conn,
        &json!({ "username": "u", "password": "new" }),
    )
    .unwrap();
    assert_eq!(
        bank::secret(&t.v.blobs, &conn).unwrap().unwrap()["password"],
        json!("new")
    );
    let in_history: i64 = t
        .v
        .main
        .query_row("SELECT count(*) FROM history WHERE coalesce(old, '') || coalesce(new, '') LIKE '%CANARY%'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(in_history, 0);
    assert_eq!(bank::profile(&t.v.blobs, &conn).unwrap(), None);
    bank::set_profile(&t.v.blobs, &conn, b"one").unwrap();
    bank::set_profile(&t.v.blobs, &conn, b"two").unwrap();
    assert_eq!(
        bank::profile(&t.v.blobs, &conn).unwrap().as_deref(),
        Some(&b"two"[..])
    );
    let views = bank::connectors(&t.v.main, &t.v.blobs).unwrap();
    assert!(views[0].has_login);
    assert!(Command::parse("bank.add", &json!({ "bank": "foo" })).is_ok());
    assert!(matches!(
        t.run("bank.add", json!({ "bank": "foo" })),
        Err(CmdError::Rejected(_))
    ));
}

#[test]
fn every_bank_can_be_added_and_qr_banks_need_no_login() {
    let mut t = vault();
    for (bank, label, login) in [
        ("sbi", "SBI", true),
        ("hdfc", "HDFC", false),
        ("icici", "ICICI", false),
        ("axis", "Axis", true),
        ("indmoney", "INDmoney", false),
    ] {
        let (_, r) = t.run("bank.add", json!({ "bank": bank })).unwrap();
        let id = r["id"].as_str().unwrap().to_string();
        let views = bank::connectors(&t.v.main, &t.v.blobs).unwrap();
        let v = views.iter().find(|v| v.id == id).unwrap();
        assert_eq!((v.bank.as_str(), v.label.as_str()), (bank, label));
        assert_eq!(bank::needs_login(bank), login, "{bank}");
        // Fetch is enabled at once for a bank that keeps no login.
        assert_eq!(v.has_login, !login, "{bank}");
    }
    assert!(bank::QR_BANKS.contains(&"hdfc") && bank::QR_BANKS.contains(&"icici"));
    assert!(
        bank::takes_login("hdfc") && bank::takes_login("icici") && !bank::takes_login("indmoney")
    );
}

#[test]
fn an_hdfc_read_makes_an_hdfc_account() {
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "hdfc" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let first = read(
        vec![line("2026-12-01", 5_000_00, "SALARY", 15_000_00, 0)],
        15_000_00,
        "2026-12-01",
    );
    t.import(&conn, &first).unwrap();
    let institution: String = t
        .v
        .main
        .query_row(
            "SELECT institution FROM account WHERE deleted_at IS NULL AND institution IS NOT NULL \
             ORDER BY created_at DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(institution, "HDFC");
}

/// A vault made before migration 17 (only SBI) keeps its bank, its accounts
/// and its imports, gets a backup first, and then takes the new banks.
#[test]
fn migration_17_widens_the_banks_and_keeps_every_row() {
    use pennywise_store::{db::Db, migrate, vault};
    let dir = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::now_v7().to_string();
    let dek = Dek::generate().unwrap();
    let v = Vault::create_at_version(dir.path(), &id, &dek, 16).unwrap();
    let mut t = V {
        _dir: tempfile::tempdir().unwrap(),
        v,
    };
    ledger::seed(&mut t.v.main).unwrap();
    let (_, r) = t.run("bank.add", json!({ "bank": "sbi" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let first = read(
        vec![
            line("2026-12-01", 5_000_00, "SALARY", 15_000_00, 0),
            line("2026-12-05", -250_00, "UPI/DR/TEA", 14_750_00, 1),
        ],
        14_750_00,
        "2026-12-05",
    );
    t.import(&conn, &first).unwrap();
    // Migration 16 refuses the new banks.
    assert!(
        t.v.main
            .execute(
                "INSERT INTO connector (id, bank, label, created_at, updated_at) \
                 VALUES ('x', 'hdfc', 'HDFC', 'now', 'now')",
                [],
            )
            .is_err()
    );
    let count = |db: &Db, sql: &str| -> i64 { db.query_row(sql, [], |r| r.get(0)).unwrap() };
    let before = [
        "SELECT count(*) FROM connector",
        "SELECT count(*) FROM connector_account",
        "SELECT count(*) FROM import_run",
        "SELECT count(*) FROM observation",
        "SELECT count(*) FROM txn",
    ]
    .map(|q| (q, count(&t.v.main, q)));
    assert!(before.iter().all(|(_, n)| *n > 0), "{before:?}");
    t.v.close().unwrap();

    let v = Vault::open(dir.path(), &id, &dek).unwrap();
    assert!(!v.versions().unwrap().pending());
    assert_eq!(migrate::version(&v.main).unwrap(), 44);
    for (q, n) in before {
        assert_eq!(count(&v.main, q), n, "{q}");
    }
    let fk_on: i64 = count(&v.main, "PRAGMA foreign_keys");
    assert_eq!(fk_on, 1, "foreign keys are on again");
    assert_eq!(
        count(&v.main, "SELECT count(*) FROM pragma_foreign_key_check"),
        0
    );
    assert!(
        pennywise_store::history::missing_triggers(&v.main, true)
            .unwrap()
            .is_empty()
    );
    // The children still point at `connector`, not at a leftover table.
    let fk_target: String = v
        .main
        .query_row(
            "SELECT \"table\" FROM pragma_foreign_key_list('connector_account') WHERE \"from\" = 'connector_id'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(fk_target, "connector");
    assert!(v.integrity().unwrap().is_empty());
    let mut t = V {
        _dir: tempfile::tempdir().unwrap(),
        v,
    };
    assert_eq!(
        bank::connector_bank(&t.v.main, &conn).unwrap().as_deref(),
        Some("sbi")
    );
    t.run("bank.add", json!({ "bank": "hdfc" })).unwrap();
    assert!(
        t.v.main
            .execute(
                "INSERT INTO connector (id, bank, label, created_at, updated_at) \
                 VALUES ('y', 'foo', 'Foo', 'now', 'now')",
                [],
            )
            .is_err()
    );
    // Deleting a connector that accounts point at is still refused.
    assert!(t.v.main.execute("DELETE FROM connector", []).is_err());
    t.healthy();
    t.v.close().unwrap();

    let backup = vault::dir_for(dir.path(), &id).unwrap().join(format!(
        "backups/pre-m16-b{}",
        migrate::latest(migrate::Kind::Blobs)
    ));
    let old = Db::open_keyed(
        &backup.join(vault::MAIN_FILE),
        &dek.sqlcipher_key(vault::MAIN_LABEL),
    )
    .unwrap();
    assert_eq!(migrate::version(&old).unwrap(), 16);
}

#[test]
fn a_card_keeps_the_network_the_bank_shows() {
    let mut v = vault();
    let conn = v.run("bank.add", json!({ "bank": "sbi" })).unwrap().1["id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut r = read(
        vec![line("2026-12-01", -100_00, "TEST SHOP", -100_00, 0)],
        -100_00,
        "2026-12-01",
    );
    r.accounts[0].kind = "credit_card".into();
    let network = |v: &V| views::accounts(&v.v.main).unwrap()[0].network.clone();
    v.import(&conn, &r).unwrap();
    assert_eq!(network(&v), None);
    // A card saved before gets its network from the next fetch.
    for (sent, kept) in [
        (Some("RUPAY"), "rupay"),
        (None, "rupay"),
        (Some(""), "rupay"),
        (Some("other"), "rupay"),
        (Some("visa"), "visa"),
    ] {
        r.accounts[0].network = sent.map(str::to_string);
        v.import(&conn, &r).unwrap();
        assert_eq!(network(&v).as_deref(), Some(kept));
    }
    v.healthy();
}

#[test]
fn a_card_with_no_new_payments_never_stops_the_other_accounts() {
    const CARD: &str = "hdfc:card:9001";
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "hdfc", "label": "HDFC" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let both = |lines: Vec<ReadLine>, card: bool, quiet: bool| {
        let mut r = read(lines, 900_00, "2026-12-17");
        r.accounts.push(ReadAccount {
            ext_ref: CARD.into(),
            kind: "credit_card".into(),
            last4: Some("9001".into()),
            name: "HDFC card ••9001".into(),
            network: None,
            quiet,
        });
        if card {
            let mut l = line("2026-11-30", -50_00, "CARD SHOP", 0, 0);
            l.ext_ref = CARD.into();
            l.balance_minor = None;
            r.lines.push(l);
        }
        r
    };
    let a = line("2026-12-01", -10_00, "SHOP A", 990_00, 0);
    v.import(&conn, &both(vec![a.clone()], true, false))
        .unwrap();
    // The bill day passed: the card's list is empty, and the bank says so.
    let b = line("2026-12-15", -90_00, "SHOP B", 900_00, 1);
    let (_, r) = v
        .import(&conn, &both(vec![a.clone(), b.clone()], false, true))
        .unwrap();
    assert_eq!((&r["added"], &r["skipped"]), (&json!(1), &json!([])));
    // A blank card page without that word: skipped and named, the rest is saved.
    let c = line("2026-12-16", -1_00, "SHOP C", 899_00, 2);
    let (_, r) = v.import(&conn, &both(vec![a, b, c], false, false)).unwrap();
    assert_eq!(r["added"], json!(1));
    assert_eq!(r["skipped"], json!(["HDFC card ••9001"]));
    assert_eq!(v.txns(), 4);
}

/// Payments of an Axis card come apart from the fetch that lists the card.
#[test]
fn axis_card_payments_set_the_opening_and_older_ones_keep_what_is_owed() {
    const CARD: &str = "axis:card:1234";
    let mut v = vault();
    let conn = v.run("bank.add", json!({ "bank": "axis" })).unwrap().1["id"]
        .as_str()
        .unwrap()
        .to_string();
    let card = |lines: &[(&str, i64, &str)], owed: Option<i64>| Read {
        cards: Vec::new(),
        notes: Vec::new(),
        accounts: vec![ReadAccount {
            ext_ref: CARD.into(),
            kind: "credit_card".into(),
            last4: Some("1234".into()),
            name: "Axis card ••1234".into(),
            network: None,
            quiet: lines.is_empty(),
        }],
        lines: lines
            .iter()
            .enumerate()
            .map(|(i, (d, a, t))| ReadLine {
                ext_ref: CARD.into(),
                posted_on: (*d).into(),
                text: (*t).into(),
                amount_minor: *a,
                balance_minor: None,
                ordinal: i as i64,
            })
            .collect(),
        balances: owed
            .map(|o| ReadBalance {
                ext_ref: CARD.into(),
                as_of: "2026-12-17".into(),
                amount_minor: -o,
            })
            .into_iter()
            .collect(),
    };
    let state = |v: &V| {
        let a = &views::accounts(&v.v.main).unwrap()[0];
        (a.balance_minor, a.opening_date.clone())
    };
    // The fetch lists the card: no payment, opening 0 today.
    v.import(&conn, &card(&[], None)).unwrap();
    // Two equal payments on one day stay two; 500 was owed from before.
    let now = [
        ("2026-12-12", -45_00, "TEA"),
        ("2026-12-12", -45_00, "TEA"),
        ("2026-12-13", 10_00, "BACK"),
    ];
    let r = v.import(&conn, &card(&now, Some(580_00))).unwrap().1;
    assert_eq!(r["added"], json!(3));
    assert_eq!(state(&v), (-580_00, "2026-12-11".into()));
    // The same again adds nothing.
    let r = v.import(&conn, &card(&now, None)).unwrap().1;
    assert_eq!((&r["added"], &r["matched"]), (&json!(0), &json!(3)));
    // An older statement: what is owed now stays, the opening moves back.
    let old = [
        ("2026-11-02", -300_00, "OLD SHOP"),
        ("2026-12-10", 100_00, "PAID"),
    ];
    let r = v.import(&conn, &card(&old, None)).unwrap().1;
    assert_eq!(r["added"], json!(2));
    assert_eq!(state(&v), (-580_00, "2026-11-01".into()));
    // A listing between never changes it, and the card sets no fetch window.
    v.import(&conn, &card(&[], None)).unwrap();
    assert_eq!(state(&v), (-580_00, "2026-11-01".into()));
    assert_eq!(bank::window_from(&v.v.main, &conn).unwrap(), None);
    v.healthy();
}

#[test]
fn the_fetch_log_keeps_the_last_ten_fetches_of_each_bank() {
    let t = vault();
    let steps = vec!["12:00:00 Starting the fetch…".to_string()];
    let result = json!({ "accounts": [{ "name": "HDFC savings", "read": 5, "new": 0, "already_saved": 3, "held": 2 }] });
    for n in 1..=12 {
        let started = format!("2026-12-18T10:{n:02}:00Z");
        bank::log_fetch(
            &t.v.blobs,
            "c1",
            &bank::FetchLog {
                started_at: &started,
                finished_at: &started,
                full: n % 2 == 0,
                outcome: if n == 12 { "failed" } else { "done" },
                error: (n == 12).then_some("the bank said no"),
                steps: &steps,
                warnings: &[],
                result: Some(&result),
            },
        )
        .unwrap();
    }
    // Another bank has its own log.
    bank::log_fetch(
        &t.v.blobs,
        "c2",
        &bank::FetchLog {
            started_at: "2026-12-18T11:00:00Z",
            finished_at: "2026-12-18T11:00:01Z",
            full: false,
            outcome: "done",
            error: None,
            steps: &steps,
            warnings: &[],
            result: None,
        },
    )
    .unwrap();
    let logs = bank::fetch_logs(&t.v.blobs, "c1").unwrap();
    assert_eq!(logs.len(), 10);
    assert_eq!(logs[0]["seq"], json!(12));
    assert_eq!(logs[0]["outcome"], json!("failed"));
    assert_eq!(logs[0]["error"], json!("the bank said no"));
    assert_eq!(logs[0]["full"], json!(true));
    assert_eq!(logs[9]["seq"], json!(3), "the two oldest were overwritten");
    assert_eq!(logs[1]["result"]["accounts"][0]["held"], json!(2));
    assert_eq!(bank::fetch_logs(&t.v.blobs, "c2").unwrap().len(), 1);
}

#[test]
fn a_kept_fetch_lists_its_payments_as_new_or_saved_before() {
    let mut v = vault();
    let (_, r) = v.run("bank.add", json!({ "bank": "sbi" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let keep = |v: &V, result: Option<&Value>| {
        let at = "2026-12-18T11:00:00Z";
        let l = bank::FetchLog {
            started_at: at,
            finished_at: at,
            full: false,
            outcome: "done",
            error: None,
            steps: &[],
            warnings: &[],
            result,
        };
        bank::log_fetch(&v.v.blobs, &conn, &l).unwrap();
    };
    let a = line("2026-12-01", -100_00, "UPI/DEMO SHOP/1", 900_00, 0);
    let b = line("2026-12-03", -50_00, "UPI/DEMO CAFE/2", 850_00, 1);
    let one = v
        .import(
            &conn,
            &read(vec![a.clone(), b.clone()], 850_00, "2026-12-03"),
        )
        .unwrap()
        .1;
    keep(&v, Some(&one));
    std::thread::sleep(std::time::Duration::from_millis(5));
    let c = line("2026-12-05", 20_00, "UPI/DEMO FRIEND/3", 870_00, 2);
    let two = v
        .import(&conn, &read(vec![a, b, c], 870_00, "2026-12-05"))
        .unwrap()
        .1;
    keep(&v, Some(&two));
    keep(&v, None);
    let lines = |seq: i64| bank::fetch_lines(&v.v.main, &v.v.blobs, &conn, seq).unwrap();
    let states = |seq: i64| -> Vec<(String, String)> {
        let s = |x: &Value| x.as_str().unwrap().to_string();
        lines(seq)
            .unwrap()
            .iter()
            .map(|l| (s(&l["on"]), s(&l["state"])))
            .collect()
    };
    let is = |d: &str, s: &str| (d.to_string(), s.to_string());
    assert_eq!(
        states(1),
        [is("2026-12-03", "new"), is("2026-12-01", "new")]
    );
    assert_eq!(
        states(2),
        [
            is("2026-12-05", "new"),
            is("2026-12-03", "saved"),
            is("2026-12-01", "saved")
        ]
    );
    assert_eq!(lines(2).unwrap()[0]["amount_minor"], json!(20_00));
    // A fetch that saved nothing, one that is not kept, and another bank's id.
    assert!(lines(3).is_none() && lines(9).is_none());
    assert!(
        bank::fetch_lines(&v.v.main, &v.v.blobs, "other", 2)
            .unwrap()
            .is_none()
    );
    // The figures too, with the balance of the fetch before.
    assert_eq!(
        two["accounts"][0]["balance"],
        json!({ "as_of": "2026-12-05", "amount_minor": 870_00, "was_minor": 850_00 })
    );
}

#[test]
fn a_no_note_rule_on_hdfc_savings_files_friend_split_paid() {
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "hdfc" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let rd = read(
        vec![
            line(
                "2026-12-01",
                -250_00,
                "UPI-RAVI KUMAR-ravi@okhdfc-HDFC0001-412345678901-NO REMARK",
                100_00,
                0,
            ),
            line(
                "2026-12-02",
                -90_00,
                "UPI-RAVI KUMAR-ravi@okhdfc-HDFC0001-412345678902-DINNER",
                10_00,
                1,
            ),
        ],
        10_00,
        "2026-12-02",
    );
    t.import(&conn, &rd).unwrap();
    let acc: String =
        t.v.main
            .query_row(
                "SELECT id FROM account WHERE kind = 'savings' AND deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    let friend: String =
        t.v.main
            .query_row(
                "SELECT id FROM category WHERE key = 'people.split_paid'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    t.run(
        "rule.add",
        json!({ "name": "HDFC friends", "cond": { "account_ids": [acc], "no_note": true }, "act": { "category_id": friend } }),
    )
    .unwrap();
    let src = |t: &V, num: &str| -> String {
        t.v.main
            .query_row(
                "SELECT d.cat_source || ':' || coalesce(d.category_id, '') FROM d_txn d JOIN txn x ON x.id = d.txn_id WHERE x.text LIKE ?1",
                [format!("%{num}%")],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert_eq!(src(&t, "412345678901"), format!("custom:{friend}"));
    assert!(
        !src(&t, "412345678902").starts_with("custom:"),
        "a remark means the rule does not match"
    );
}

#[test]
fn a_legacy_copy_and_a_fetched_line_worded_differently_become_one_payment() {
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "sbi" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    // Two payments the matcher kept apart (it held them), same day and amount.
    let first = read(
        vec![
            line("2026-12-19", -677_00, "KHYMA", 9_323_00, 0),
            line("2026-12-19", -677_00, "KHYMA -EXAMPLETOWNIA", 8_646_00, 1),
        ],
        8_646_00,
        "2026-12-19",
    );
    t.import(&conn, &first).unwrap();
    assert_eq!(t.txns(), 2);
    // The user's work is on "KHYMA": a note. The other line came from another read
    // (a later fetch) and carries no balance.
    let ids: Vec<(String, String)> =
        t.v.main
            .prepare("SELECT id, text FROM txn ORDER BY text")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
    let (khyma, long) = (ids[0].0.clone(), ids[1].0.clone());
    t.run("txn.note", json!({ "id": khyma, "note": "lunch" }))
        .unwrap();
    t.v.main
        .execute_batch(&format!(
            "INSERT INTO import_run (id, connector_id, started_at, lines, added, matched, held, created_at, updated_at) \
             SELECT 'run2', connector_id, started_at, 1, 1, 0, 0, created_at, updated_at FROM import_run LIMIT 1; \
             UPDATE observation SET run_id = 'run2', balance_minor = NULL, created_at = '2030-01-01T00:00:00Z' WHERE txn_id = '{long}';"
        ))
        .unwrap();
    let (before, plan) = {
        let tx = t.v.main.unchecked_transaction().unwrap();
        let p = pennywise_store::refund::twin_plan(&tx).unwrap();
        (t.balance(), p)
    };
    assert_eq!(plan["plan"].as_array().unwrap().len(), 1, "{plan}");
    assert_eq!(plan["plan"][0]["keep"]["id"], json!(khyma));
    assert_eq!(plan["plan"][0]["drop"]["id"], json!(long));
    assert_eq!(plan["hidden"], json!(1));
    let void_before: i64 =
        t.v.main
            .query_row("SELECT count(*) FROM txn WHERE status = 'void'", [], |r| {
                r.get(0)
            })
            .unwrap();
    assert_eq!(void_before, 0, "a plan hides nothing");

    // The next import runs the twin pass: the copy without work is hidden, undoably.
    let again = read(
        vec![line("2026-12-20", -10_00, "TEA", 8_636_00, 2)],
        8_636_00,
        "2026-12-20",
    );
    let (id, r) = t.import(&conn, &again).unwrap();
    assert_eq!(r["copies"], json!(1), "{r}");
    let status: String =
        t.v.main
            .query_row("SELECT status FROM txn WHERE id = ?1", [&long], |x| {
                x.get(0)
            })
            .unwrap();
    assert_eq!(status, "void");
    assert_eq!(
        t.balance(),
        before - 10_00 + 677_00,
        "the hidden copy no longer counts"
    );
    t.run("undo", json!({ "cmd_id": id })).ok();
}

#[test]
fn a_category_pick_on_a_split_payment_reaches_my_part() {
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "sbi" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    t.import(
        &conn,
        &read(
            vec![line("2026-12-22", -1220_00, "INDA CAFES", 8_780_00, 0)],
            8_780_00,
            "2026-12-22",
        ),
    )
    .unwrap();
    let id: String =
        t.v.main
            .query_row("SELECT id FROM txn", [], |r| r.get(0))
            .unwrap();
    let cats: Vec<String> = t
        .v
        .main
        .prepare("SELECT id FROM category WHERE parent_id IS NOT NULL AND archived_at IS NULL ORDER BY id LIMIT 2")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    // A split made from a bill: my part keeps the bill's category.
    t.run(
        "split.set",
        json!({ "txn_id": id, "shares": [{ "name": "Aanchal", "amount_minor": 482_19 }] }),
    )
    .unwrap();
    t.run(
        "split.category",
        json!({ "txn_id": id, "category_id": cats[0] }),
    )
    .unwrap();
    let part = |t: &V| -> Option<String> {
        t.v.main
            .query_row(
                "SELECT category_id FROM d_txn WHERE txn_id = ?1 AND amount_minor < 0 AND flow <> 'lent' ORDER BY line_no LIMIT 1",
                [&id],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert_eq!(part(&t), Some(cats[0].clone()));
    let (cmd, _) = t
        .run(
            "txn.categorise",
            json!({ "id": id, "category_id": cats[1] }),
        )
        .unwrap();
    assert_eq!(part(&t), Some(cats[1].clone()), "the pick reaches my part");
    let lent: Option<String> =
        t.v.main
            .query_row(
                "SELECT category_id FROM d_txn WHERE txn_id = ?1 AND flow = 'lent'",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(lent, None, "the other person's part is untouched");
    t.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(
        part(&t),
        Some(cats[0].clone()),
        "undo puts the bill's category back"
    );
}

#[test]
fn a_rule_finds_the_name_on_the_screen_in_the_payments_that_come_later() {
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "hdfc" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let first = line(
        "2026-12-01",
        -50_00,
        "UPI-RAVI M-ravi.m@okaxis-UTIB0000001-412345678900-UPI",
        200_00,
        0,
    );
    t.import(&conn, &read(vec![first], 200_00, "2026-12-01"))
        .unwrap();
    let cat = |t: &V, key: &str| -> String {
        t.v.main
            .query_row("SELECT id FROM category WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .unwrap()
    };
    let friend = cat(&t, "people.split_paid");
    // A rule above that only marks as reviewed stops nothing.
    t.run(
        "rule.add",
        json!({ "name": "Money out", "cond": { "direction": "out" }, "act": { "reviewed": true } }),
    )
    .unwrap();
    // Written from what the screen says, for payments from now on.
    let (_, rule) = t.run(
        "rule.add",
        json!({ "name": "Ravi", "from_now": true, "cond": { "payee_contains": ["Ravi  M"] }, "act": { "category_id": friend } }),
    )
    .unwrap();
    let next = vec![
        line(
            "2026-12-01",
            -50_00,
            "UPI-RAVI M-ravi.m@okaxis-UTIB0000001-412345678900-UPI",
            200_00,
            0,
        ),
        line(
            "2026-12-02",
            -60_00,
            "UPI-RAVI M-ravi.m@okaxis-UTIB0000001-412345678901-UPI",
            140_00,
            1,
        ),
    ];
    t.import(&conn, &read(next, 140_00, "2026-12-02")).unwrap();
    let got = |t: &V, reference: &str| -> (String, bool, String) {
        t.v.main
            .query_row(
                "SELECT d.cat_source, d.reviewed, coalesce(h.rule_id, '') FROM d_txn d JOIN txn x ON x.id = d.txn_id \
                 LEFT JOIN d_rule_hit h ON h.txn_id = x.id WHERE x.text LIKE ?1",
                [format!("%{reference}%")],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap()
    };
    let new = got(&t, "412345678901");
    assert_eq!(
        (new.0.as_str(), new.1, new.2.as_str()),
        ("custom", true, rule["id"].as_str().unwrap())
    );
    assert_ne!(
        got(&t, "412345678900").0,
        "custom",
        "it was here before the rule"
    );
    let draft: pennywise_core::rule::Rule = serde_json::from_value(
        json!({ "cond": { "payee_contains": ["ravi m"] }, "act": { "category_id": friend } }),
    )
    .unwrap();
    assert_eq!(
        pennywise_store::rule::preview(&t.v.main, &draft)
            .unwrap()
            .matches,
        2
    );
}

/// The fetcher is told which cards are in use, to name one that the bank's page did not show.
#[test]
fn only_cards_in_use_are_missed() {
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "icici" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    assert!(bank::open_cards(&t.v.main, &conn).unwrap().is_empty());
    for (id, kind, last4, archived, gone) in [
        ("a", "credit_card", "1234", false, false),
        ("b", "credit_card", "5678", false, false),
        ("c", "credit_card", "9012", true, false),
        ("d", "savings", "3456", false, false),
        ("e", "credit_card", "7890", false, true),
    ] {
        let day = "2026-12-01T00:00:00.000Z";
        let class = if kind == "savings" {
            "asset"
        } else {
            "liability"
        };
        let sql = "INSERT INTO account (id, name, kind, class, tracking, liquidity, purpose, last4, opening_date, \
                   archived_at, created_at, updated_at, deleted_at) \
                   VALUES (?1, ?1, ?2, ?3, 'ledger', 'instant', 'spending', ?4, '2026-12-01', ?5, ?6, ?6, ?7)";
        let (put_away, deleted) = (archived.then_some(day), gone.then_some(day));
        let row = rusqlite::params![id, kind, class, last4, put_away, day, deleted];
        t.v.main.execute(sql, row).unwrap();
        let sql = "INSERT INTO connector_account (id, connector_id, ext_ref, account_id, created_at, updated_at) \
                   VALUES (?1, ?2, ?1, ?1, ?3, ?3)";
        t.v.main.execute(sql, [id, &conn, day]).unwrap();
    }
    assert_eq!(
        bank::open_cards(&t.v.main, &conn).unwrap(),
        ["1234", "5678"]
    );
    assert!(
        bank::open_cards(&t.v.main, "another bank")
            .unwrap()
            .is_empty()
    );
}

/// An HDFC account with money in from Asha (her UPI id has a hyphen), and the ids of its account
/// and payments, oldest first.
fn hdfc_money_in(remarks: &[&str]) -> (V, String, String, Vec<String>) {
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "hdfc" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    t.import(&conn, &money_in(remarks, 0)).unwrap();
    let ids = all_ids(&t);
    let account =
        t.v.main
            .query_row("SELECT id FROM account WHERE kind = 'savings'", [], |r| {
                r.get(0)
            })
            .unwrap();
    (t, conn, account, ids)
}

fn money_in(remarks: &[&str], from: usize) -> Read {
    let bal = |i: usize| (i as i64 + 1) * 100_00;
    let lines: Vec<ReadLine> = remarks
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let i = i + from;
            line(
                &format!("2026-12-{:02}", i + 1),
                100_00,
                &format!("UPI-ASHA NAIR-asha-1@okaxis-UTIB0000001-6123456789{i:02}-{r}"),
                bal(i),
                0,
            )
        })
        .collect();
    let n = from + remarks.len();
    read(lines, bal(n - 1), &format!("2026-12-{n:02}"))
}

fn all_ids(t: &V) -> Vec<String> {
    t.v.main
        .prepare("SELECT id FROM txn ORDER BY booked_on")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// The category's source of each payment: "custom" when a rule gave it.
fn sources(t: &V) -> Vec<String> {
    t.v.main
        .prepare("SELECT cat_source FROM d_txn ORDER BY booked_on")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn income(t: &V) -> (String, String, String) {
    t.v.main
        .query_row(
            "SELECT id, name, (SELECT x.id FROM category x WHERE x.flow_default = 'income' AND x.parent_id IS NULL \
             AND x.archived_at IS NULL AND x.id <> c.id ORDER BY x.id LIMIT 1) \
             FROM category c WHERE flow_default = 'income' AND parent_id IS NULL AND archived_at IS NULL \
             ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap()
}

#[test]
fn a_change_of_a_rule_reaches_all_payments_and_waiting_ai_answers_at_once() {
    use pennywise_store::guess;
    let (mut t, _, account, ids) =
        hdfc_money_in(&["UPI", "SENT USING PAYTM U", "PAID VIA CRED", "rent dec"]);
    let (cat, name, other) = income(&t);
    let rows = guess::asked(&t.v.main, &ids).unwrap();
    let answers: Vec<Value> = ids
        .iter()
        .map(|i| json!({ "id": i, "category": name, "reason": "x" }))
        .collect();
    guess::save(&t.v.main, "m", &rows, &answers).unwrap();
    let waiting = |t: &V| guess::list(&t.v.main).unwrap().len();
    assert_eq!((waiting(&t), sources(&t)), (4, vec!["guess".into(); 4]));

    let rule = |c: &str| {
        json!({ "name": "Settlement", "cond": { "account_ids": [account], "direction": "in", "no_note": true },
                "act": { "category_id": c } })
    };
    let by_rule = ["custom", "custom", "custom", "guess"];
    let (_, r) = t.run("rule.add", rule(&other)).unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    assert_eq!(sources(&t), by_rule);
    assert_eq!(
        waiting(&t),
        1,
        "the rule's payments no longer wait for a yes"
    );

    // Off and on again, an edit, a move and an undo: each time at once.
    t.run("rule.enable", json!({ "id": id, "enabled": false }))
        .unwrap();
    assert_eq!((waiting(&t), sources(&t)), (4, vec!["guess".into(); 4]));
    t.run("rule.enable", json!({ "id": id, "enabled": true }))
        .unwrap();
    assert_eq!(sources(&t), by_rule);
    let mut wide = rule(&other);
    wide["id"] = json!(id);
    wide["cond"]["no_note"] = json!(false);
    let (edit, _) = t.run("rule.update", wide).unwrap();
    assert_eq!((waiting(&t), sources(&t)), (0, vec!["custom".into(); 4]));
    t.run("undo", json!({ "target": edit })).unwrap();
    assert_eq!((waiting(&t), sources(&t).join(" ")), (1, by_rule.join(" ")));

    let (_, second) = t.run("rule.add", rule(&cat)).unwrap();
    let first = |t: &V| -> String {
        t.v.main
            .query_row(
                "SELECT category_id FROM d_txn WHERE txn_id = ?1",
                [&ids[0]],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert_eq!(first(&t), other);
    let (moved, _) = t
        .run("rule.move", json!({ "id": second["id"], "by": -1 }))
        .unwrap();
    assert_eq!(first(&t), cat);
    t.run("undo", json!({ "target": moved })).unwrap();
    assert_eq!(first(&t), other);
    t.run("rule.remove", json!({ "id": second["id"] })).unwrap();
    t.run("rule.remove", json!({ "id": id })).unwrap();
    assert_eq!((waiting(&t), sources(&t)), (4, vec!["guess".into(); 4]));
    t.healthy();
}

#[test]
fn a_rule_for_new_payments_keeps_its_day_until_it_is_opened_to_old_ones() {
    let (mut t, conn, account, _) = hdfc_money_in(&["UPI", "UPI"]);
    let (_, _, cat) = income(&t);
    let body = json!({ "name": "In", "from_now": true, "cond": { "account_ids": [account], "direction": "in", "no_note": true },
                       "act": { "category_id": cat } });
    let (_, r) = t.run("rule.add", body.clone()).unwrap();
    t.import(&conn, &money_in(&["UPI", "UPI"], 2)).unwrap();
    assert_eq!(sources(&t), ["none", "none", "custom", "custom"]);
    let since = |t: &V| {
        pennywise_store::rule::list(&t.v.main).unwrap()[0]
            .rule
            .cond
            .added_after
            .clone()
    };
    let made = since(&t);
    assert!(made.is_some());
    // An edit does not move the day forward: what it filed stays filed.
    let mut edit = body;
    edit["id"] = r["id"].clone();
    edit["name"] = json!("Money in");
    t.run("rule.update", edit.clone()).unwrap();
    assert_eq!(since(&t), made);
    assert_eq!(sources(&t), ["none", "none", "custom", "custom"]);
    // "Use on old payments too".
    edit["from_now"] = json!(false);
    let (opened, _) = t.run("rule.update", edit).unwrap();
    assert_eq!(since(&t), None);
    assert_eq!(sources(&t), ["custom"; 4]);
    t.run("undo", json!({ "target": opened })).unwrap();
    assert_eq!(since(&t), made);
    assert_eq!(sources(&t), ["none", "none", "custom", "custom"]);
    t.healthy();
}

#[test]
fn a_payment_says_which_rule_nearly_fits_and_a_rule_without_its_category_is_broken() {
    use pennywise_core::rule::Miss;
    use pennywise_store::rule::{list, why_not};
    let (mut t, _, account, ids) = hdfc_money_in(&["UPI", "rent dec"]);
    let (_, _, cat) = income(&t);
    t.run(
        "rule.add",
        json!({ "name": "In", "cond": { "account_ids": [account], "direction": "in", "no_note": true },
                "act": { "category_id": cat } }),
    )
    .unwrap();
    let near = |t: &V, id: &str| -> Vec<(String, Miss)> {
        why_not(&t.v.main, id)
            .unwrap()
            .expect("a payment")
            .into_iter()
            .map(|w| (w.name, w.miss))
            .collect()
    };
    assert_eq!(near(&t, &ids[0]), [], "a rule filed it");
    assert!(why_not(&t.v.main, "nobody's").unwrap().is_none());
    assert_eq!(near(&t, &ids[1]), [("In".to_string(), Miss::Note)]);
    // A pick of the user needs no reason.
    let (picked, _) = t
        .run(
            "txn.categorise",
            json!({ "id": ids[1], "category_id": cat }),
        )
        .unwrap();
    assert_eq!(near(&t, &ids[1]), []);
    t.run("undo", json!({ "target": picked })).unwrap();
    assert_eq!(near(&t, &ids[1]).len(), 1);

    assert!(!list(&t.v.main).unwrap()[0].broken);
    t.run("category.archive", json!({ "id": cat, "archived": true }))
        .unwrap();
    let r = &list(&t.v.main).unwrap()[0];
    assert!(r.hidden && !r.broken, "it still files payments");
    assert_eq!(near(&t, &ids[1]).len(), 1);
}

/// Money out by UPI: `(name, UPI id, remark)` for each day of December.
fn hdfc_money_out(who: &[(&str, &str, &str)]) -> (V, Vec<String>) {
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "hdfc" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let n = who.len() as i64;
    let lines = who.iter().enumerate().map(|(i, (name, upi, remark))| {
        line(
            &format!("2026-12-{:02}", i + 1),
            -100_00,
            &format!("UPI-{name}-{upi}-UTIB0000001-6123456789{i:02}-{remark}"),
            (n - i as i64) * 100_00,
            0,
        )
    });
    let r = read(lines.collect(), 100_00, &format!("2026-12-{n:02}"));
    t.import(&conn, &r).unwrap();
    let ids = all_ids(&t);
    (t, ids)
}

fn expense(t: &V, at: i64) -> (String, String) {
    t.v.main
        .query_row(
            "SELECT id, name FROM category WHERE flow_default = 'expense' AND parent_id IS NULL AND archived_at IS NULL \
             ORDER BY id LIMIT 1 OFFSET ?1",
            [at],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

#[test]
fn the_users_own_pick_files_the_payees_other_upi_payments_while_the_picks_agree() {
    use pennywise_store::guess;
    let asha = ("ASHA NAIR", "asha-1@okaxis", "UPI");
    let (mut t, ids) = hdfc_money_out(&[
        asha,
        asha,
        ("ASHA N", "asha-1@okaxis", "PAID VIA CRED"), // another name, the same UPI id
        ("ASHA NAIR", "asha-1@okaxis", "as we said"), // says what it is
        ("RAVI KUMAR", "ravi@ybl", "UPI"),
        asha,
    ]);
    let (one, _) = expense(&t, 0);
    let (two, _) = expense(&t, 1);
    let of = |t: &V, i: usize| {
        guess::of_txn(&t.v.main, &ids[i])
            .unwrap()
            .and_then(|g| g.category_id)
    };
    let (cmd, _) = t
        .run(
            "txn.categorise",
            json!({ "id": ids[0], "category_id": one }),
        )
        .unwrap();
    assert_eq!(
        sources(&t),
        ["txn", "guess", "guess", "none", "none", "guess"]
    );
    let g = guess::of_txn(&t.v.main, &ids[1]).unwrap().unwrap();
    assert_eq!(
        (g.category_id.as_deref().unwrap_or(""), g.change),
        (one.as_str(), false)
    );
    assert_eq!(
        g.reason,
        "You chose it for 1 other payment with this payee."
    );
    // It waits for a yes, and the AI is not asked about it.
    let open: Vec<_> = guess::candidates(&t.v.main, 100)
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(open, [ids[4].clone(), ids[3].clone()]);
    t.healthy();

    // The undo of the pick takes them back.
    t.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(sources(&t), ["none"; 6]);
    t.run(
        "txn.categorise",
        json!({ "id": ids[0], "category_id": one }),
    )
    .unwrap();
    // A no counts for that payment, for good.
    guess::dismiss(&t.v.main, &ids[1..2]).unwrap();
    t.run("txn.note", json!({ "id": ids[4], "note": "x" }))
        .unwrap();
    assert_eq!((of(&t, 1), of(&t, 2)), (None, Some(one.clone())));
    // A second pick that differs: nothing is sure any more.
    let (cmd, _) = t
        .run(
            "txn.categorise",
            json!({ "id": ids[5], "category_id": two }),
        )
        .unwrap();
    assert_eq!(of(&t, 2), None);
    t.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(of(&t, 2), Some(one));
    t.healthy();
}

#[test]
fn a_payment_with_no_answer_is_asked_again_only_with_new_facts() {
    use pennywise_store::guess;
    let asha = ("ASHA NAIR", "asha@okaxis", "UPI");
    let (mut t, ids) = hdfc_money_out(&[asha, asha, asha, ("RAVI KUMAR", "ravi@ybl", "UPI")]);
    // The last 90 days of the real clock do not matter once facts are kept.
    let open = |t: &V| -> Vec<Value> { guess::candidates(&t.v.main, 100).unwrap() };
    let none = |t: &V| {
        let rows = open(t);
        let r: Vec<Value> = rows
            .iter()
            .map(|r| json!({ "id": r["id"], "category": "" }))
            .collect();
        guess::save(&t.v.main, "m", &rows, &r).unwrap();
    };
    assert_eq!(open(&t).len(), 4);
    none(&t);
    assert_eq!(open(&t).len(), 0);
    assert_eq!(guess::no_clue(&t.v.main).unwrap().len(), 4);
    // An answer for another payment, or a review, is no new fact.
    t.run("txn.review", json!({ "id": ids[3], "reviewed": true }))
        .unwrap();
    assert_eq!(open(&t).len(), 0);
    // Two picks that differ: a clue, but not a sure one. Asked once, with the history.
    let (one, name) = expense(&t, 0);
    let (two, _) = expense(&t, 1);
    t.run(
        "txn.categorise",
        json!({ "id": ids[0], "category_id": one }),
    )
    .unwrap();
    t.run(
        "txn.categorise",
        json!({ "id": ids[1], "category_id": two }),
    )
    .unwrap();
    let rows = open(&t);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], json!(ids[2]));
    assert_eq!(rows[0]["on"], "2026-12-03");
    let past = rows[0]["history"].as_array().unwrap();
    assert_eq!(past.len(), 2);
    assert_eq!(
        (&past[1]["on"], &past[1]["category"]),
        (&json!("2026-12-01"), &json!(name))
    );
    none(&t);
    assert_eq!(open(&t).len(), 0, "never in a loop");
    // A note is a new fact.
    t.run("txn.note", json!({ "id": ids[3], "note": "tea" }))
        .unwrap();
    assert_eq!(open(&t).len(), 1);
    none(&t);
    assert_eq!(open(&t).len(), 0);
    // The model thinks while the user picks: the pick files it, the answer comes too late.
    t.run("txn.note", json!({ "id": ids[3], "note": "" }))
        .unwrap();
    let late = guess::asked(&t.v.main, &ids[2..3]).unwrap();
    t.run(
        "txn.categorise",
        json!({ "id": ids[1], "category_id": one }),
    )
    .unwrap();
    let (_, other) = expense(&t, 2);
    let r = [json!({ "id": ids[2], "category": other })];
    guess::save(&t.v.main, "m", &late, &r).unwrap();
    assert_eq!(
        guess::of_txn(&t.v.main, &ids[2])
            .unwrap()
            .unwrap()
            .category_id,
        Some(one.clone())
    );
    t.healthy();
}

/// "New" is for what a fetch added, for half an hour. A payment typed by hand never has it.
#[test]
fn a_fetched_payment_is_new_for_half_an_hour() {
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "sbi" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let tea = line("2026-12-08", -100_00, "TEA SHOP", 900_00, 0);
    let book = line("2026-12-09", -200_00, "BOOK SHOP", 700_00, 0);
    let new = |t: &V| -> Vec<String> {
        views::txns(&t.v.main, &Default::default())
            .unwrap()
            .into_iter()
            .filter(|r| r.added_at.is_some())
            .map(|r| r.text)
            .collect()
    };
    t.import(&conn, &read(vec![tea.clone()], 900_00, "2026-12-08"))
        .unwrap();
    assert_eq!(new(&t), ["TEA SHOP"]);
    let old = "UPDATE txn SET created_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-31 minutes')";
    t.v.main.execute(old, []).unwrap();
    assert_eq!(new(&t), Vec::<String>::new());
    // The next fetch reads the old one again: only the other one is new.
    t.import(&conn, &read(vec![tea, book], 700_00, "2026-12-09"))
        .unwrap();
    assert_eq!(new(&t), ["BOOK SHOP"]);
    let args = json!({ "name": "Cash", "kind": "cash", "opening_date": "2026-12-01" });
    let cash = t.run("account.create", args).unwrap().1["id"].clone();
    let args = json!({ "account_id": cash, "booked_on": "2026-12-09", "direction": "out", "amount": "5.00", "text": "BUS" });
    t.run("txn.create", args).unwrap();
    assert_eq!(new(&t), ["BOOK SHOP"]);
}

/// SBI cuts the app's own words to "Paid". Nobody typed them, so they do not send a payment that the
/// owner's choice filed to the model.
#[test]
fn the_banks_own_word_does_not_send_a_filed_payment_to_the_model() {
    use pennywise_store::guess;
    let mut t = vault();
    let (_, r) = t.run("bank.add", json!({ "bank": "sbi" })).unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let lines = ["UPI", "Paid", "Sent", "as we said"]
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let text = format!("UPI/DR/41234567890{i}/RAMESH K/SBIN/rameshk@ok/{w}");
            line(
                &format!("2026-12-0{}", i + 1),
                -100_00,
                &text,
                (4 - i as i64) * 100_00,
                0,
            )
        });
    let r = read(lines.collect(), 100_00, "2026-12-04");
    t.import(&conn, &r).unwrap();
    let ids = all_ids(&t);
    let (one, _) = expense(&t, 0);
    let pick = json!({ "id": ids[0], "category_id": one });
    t.run("txn.categorise", pick).unwrap();
    assert_eq!(sources(&t), ["txn", "guess", "guess", "none"]);
    let open = guess::candidates(&t.v.main, 100).unwrap();
    let open: Vec<_> = open.iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(open, [ids[3].as_str()], "only the one with a typed remark");
    t.healthy();
}

#[test]
fn the_model_may_name_a_new_category_with_its_icon() {
    use pennywise_store::guess;
    let (t, _, _, ids) = hdfc_money_in(&["UPI", "rent dec"]);
    let (_, name, _) = income(&t);
    let rows = guess::asked(&t.v.main, &ids).unwrap();
    let answers = vec![
        json!({ "id": ids[0], "category": name, "reason": "x",
                "suggest": { "category": name, "subcategory": "Dividends", "parent": true, "icon": "coins" } }),
        json!({ "id": ids[1], "category": name, "reason": "y" }),
    ];
    guess::save(&t.v.main, "m", &rows, &answers).unwrap();
    let list = guess::list(&t.v.main).unwrap();
    let of = |id: &str| list.iter().find(|g| g.txn_id == id).unwrap();
    assert_eq!(
        of(&ids[0]).suggest.as_ref().unwrap()["subcategory"],
        "Dividends"
    );
    assert_eq!(of(&ids[0]).suggest.as_ref().unwrap()["icon"], "coins");
    assert!(of(&ids[1]).suggest.is_none());
}

#[test]
fn asking_again_after_a_no_shows_the_answer_again() {
    use pennywise_store::guess;
    let (t, _, _, ids) = hdfc_money_in(&["UPI"]);
    let (_, name, _) = income(&t);
    let answer = vec![json!({ "id": ids[0], "category": name, "reason": "the remark says so" })];
    let rows = guess::asked(&t.v.main, &ids).unwrap();
    guess::save(&t.v.main, "m", &rows, &answer).unwrap();
    guess::dismiss(&t.v.main, &ids).unwrap();
    let rows = guess::asked(&t.v.main, &ids).unwrap();
    guess::save(&t.v.main, "m", &rows, &answer).unwrap();
    assert!(
        guess::list(&t.v.main).unwrap().is_empty(),
        "a No holds while not asked again"
    );
    guess::forget_no(&t.v.main, &ids).unwrap();
    let rows = guess::asked(&t.v.main, &ids).unwrap();
    guess::save(&t.v.main, "m", &rows, &answer).unwrap();
    let l = guess::list(&t.v.main).unwrap();
    assert_eq!((l.len(), l[0].reason.as_str()), (1, "the remark says so"));
}

#[test]
fn with_no_fitting_category_only_the_new_name_waits() {
    use pennywise_store::guess;
    let (t, _, _, ids) = hdfc_money_in(&["UPI"]);
    let (_, name, _) = income(&t);
    let rows = guess::asked(&t.v.main, &ids).unwrap();
    guess::save(
        &t.v.main,
        "m",
        &rows,
        &[json!({ "id": ids[0], "category": name, "reason": "a word" })],
    )
    .unwrap();
    let rows = guess::asked(&t.v.main, &ids).unwrap();
    let only_new = json!({ "id": ids[0], "category": "", "reason": "money to my own new account",
                           "suggest": { "category": "Savings", "subcategory": "", "parent": false, "icon": "piggy-bank" } });
    guess::save(&t.v.main, "m", &rows, &[only_new]).unwrap();
    let l = guess::list(&t.v.main).unwrap();
    assert_eq!(l.len(), 1);
    assert!(l[0].category_id.is_none(), "the wrong category is gone");
    assert_eq!(l[0].suggest.as_ref().unwrap()["category"], "Savings");
    assert_eq!(l[0].reason, "money to my own new account");
    // A No to it takes the new name away too.
    guess::dismiss(&t.v.main, &ids[..1]).unwrap();
    assert!(guess::list(&t.v.main).unwrap().is_empty());
    // Asked again, with no category and no new name: its reason still shows.
    guess::forget_no(&t.v.main, &ids[..1]).unwrap();
    let rows = guess::asked(&t.v.main, &ids[..1]).unwrap();
    guess::save(
        &t.v.main,
        "m",
        &rows,
        &[json!({ "id": ids[0], "category": "", "reason": "no listed category fits" })],
    )
    .unwrap();
    assert_eq!(
        guess::reasons(&t.v.main).unwrap()[&ids[0]],
        "no listed category fits"
    );
}
