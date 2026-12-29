//! Payees from narrations, the built-in list, taught rules and merges
//! (build step 8).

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

const HDFC: &str = "sbi:savings:5678";

fn line(day: &str, amt: i64, text: &str, bal: i64, ord: i64) -> ReadLine {
    on(SAV, day, amt, text, bal, ord)
}

fn on(acc: &str, day: &str, amt: i64, text: &str, bal: i64, ord: i64) -> ReadLine {
    ReadLine {
        ext_ref: acc.into(),
        posted_on: day.into(),
        text: text.into(),
        amount_minor: amt,
        balance_minor: Some(bal),
        ordinal: ord,
    }
}

fn read(lines: Vec<ReadLine>, balance: i64, as_of: &str) -> Read {
    Read {
        accounts: vec![
            ReadAccount {
                ext_ref: SAV.into(),
                kind: "savings".into(),
                last4: Some("1234".into()),
                name: "SBI savings ••1234".into(),
                network: None,
                quiet: false,
            },
            ReadAccount {
                ext_ref: HDFC.into(),
                kind: "savings".into(),
                last4: Some("5678".into()),
                name: "Second savings ••5678".into(),
                network: None,
                quiet: false,
            },
        ],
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

    fn healthy(&mut self) {
        assert_eq!(check::ledger(&self.v.main).unwrap(), Vec::<String>::new());
        assert_eq!(
            check::derived(&mut self.v.main).unwrap(),
            Vec::<String>::new()
        );
    }
}

impl V {
    fn month(&self) -> views::MonthView {
        views::month(&self.v.main, views::parse_month("2026-12").unwrap()).unwrap()
    }

    fn txn_id(&self, text: &str) -> String {
        self.v
            .main
            .query_row("SELECT id FROM txn WHERE text = ?1", [text], |r| r.get(0))
            .unwrap()
    }
}

fn cat(v: &V, key: &str) -> String {
    v.v.main
        .query_row("SELECT id FROM category WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .unwrap()
}

/// (category key, cat_source) of a payment's first line.
fn counted(v: &V, text: &str) -> (Option<String>, String) {
    v.v.main
        .query_row(
            "SELECT c.key, d.cat_source FROM d_txn d JOIN txn t ON t.id = d.txn_id \
             LEFT JOIN category c ON c.id = d.category_id WHERE t.text = ?1 AND d.line_no = 0",
            [text],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

const RAVI1: &str = "TO TRANSFER-UPI/DR/412345678901/RAVI KUMAR/SBIN/ravi@oksbi/UPI--";
const RAVI2: &str = "TO TRANSFER-UPI/DR/998877665544/RAVI KUMAR/YESB/ravi@ybl/tea--";
const RAVI3: &str = "UPI/DR/555566667777/RAVIKUMAR/SBIN/ravi@oksbi/x";

fn payee_vault() -> V {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    v.import(
        &conn,
        &read(
            vec![
                line(
                    "2026-12-01",
                    -412_00,
                    "UPI/DR/111122223333/SWIGGY/YESB/swiggy@ybl/order",
                    99_588_00,
                    0,
                ),
                line("2026-12-02", -300_00, RAVI1, 99_288_00, 1),
                line("2026-12-03", -200_00, RAVI2, 99_088_00, 2),
                line("2026-12-04", -100_00, RAVI3, 98_988_00, 3),
                line(
                    "2026-12-05",
                    65_000_00,
                    "BY TRANSFER-NEFT*HDFC0000123*N1234*ACME SALARY--",
                    163_988_00,
                    4,
                ),
            ],
            163_988_00,
            "2026-12-05",
        ),
    )
    .unwrap();
    v
}

#[test]
fn imports_link_payees_and_use_the_builtin_list() {
    let v = payee_vault();
    let names: Vec<String> = pennywise_store::payee::list(&v.v.main)
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert!(names.contains(&"Ravi Kumar".to_string()), "{names:?}");
    assert!(names.contains(&"Swiggy".to_string()), "{names:?}");
    assert_eq!(
        counted(&v, "UPI/DR/111122223333/SWIGGY/YESB/swiggy@ybl/order"),
        (Some("food_out.delivery".into()), "rule".into())
    );
    // Salary money in is income at once.
    assert_eq!(v.month().income_minor, 65_000_00);
    assert_eq!(counted(&v, RAVI1), (None, "none".into()));
    let rows = views::txns(&v.v.main, &views::TxnFilter::default()).unwrap();
    assert!(
        rows.iter()
            .any(|r| r.payee.as_deref() == Some("Ravi Kumar"))
    );
}

#[test]
fn teach_merge_and_the_users_word_wins() {
    let mut v = payee_vault();
    let food = cat(&v, "food_out.restaurants");
    let (c, _) = v
        .run(
            "payee.teach",
            json!({ "txn_id": v.txn_id(RAVI1), "category_id": food }),
        )
        .unwrap();
    // Both of Ravi's payments follow the rule.
    assert_eq!(
        counted(&v, RAVI1),
        (Some("food_out.restaurants".into()), "payee".into())
    );
    assert_eq!(
        counted(&v, RAVI2),
        (Some("food_out.restaurants".into()), "payee".into())
    );
    // "Ravikumar" is another key: not yet the same payee.
    assert_eq!(counted(&v, RAVI3).1, "none");
    v.healthy();

    // Merge "Ravikumar" into "Ravi Kumar": it takes the rule.
    let id_of = |v: &V, name: &str| -> String {
        v.v.main
            .query_row("SELECT id FROM payee WHERE name = ?1", [name], |r| r.get(0))
            .unwrap()
    };
    let (m, _) = v
        .run(
            "payee.merge",
            json!({ "from_id": id_of(&v, "Ravikumar"), "into_id": id_of(&v, "Ravi Kumar") }),
        )
        .unwrap();
    assert_eq!(
        counted(&v, RAVI3),
        (Some("food_out.restaurants".into()), "payee".into())
    );
    v.healthy();

    // The user's category on one payment beats the payee rule.
    let gifts = cat(&v, "family.gifts");
    v.run(
        "txn.categorise",
        json!({ "id": v.txn_id(RAVI2), "category_id": gifts }),
    )
    .unwrap();
    assert_eq!(
        counted(&v, RAVI2),
        (Some("family.gifts".into()), "txn".into())
    );

    v.run("undo", json!({ "target": m })).unwrap();
    assert_eq!(counted(&v, RAVI3).1, "none");
    v.run("undo", json!({ "target": c })).unwrap();
    // No payee rule any more: the user's pick on the other payment is the guess.
    assert_eq!(
        counted(&v, RAVI1),
        (Some("family.gifts".into()), "guess".into())
    );
    v.healthy();
}

/// The widget import sets `people.split_paid` on money in and `misc.unknown`
/// on both sides; every one of them must stay on the payment.
#[test]
fn import_categories_stick_on_money_in_and_out() {
    let mut v = payee_vault();
    for (text, key) in [
        (
            "BY TRANSFER-NEFT*HDFC0000123*N1234*ACME SALARY--",
            "people.split_paid",
        ),
        (
            "BY TRANSFER-NEFT*HDFC0000123*N1234*ACME SALARY--",
            "misc.unknown",
        ),
        (RAVI1, "people.split_paid"),
        (RAVI1, "misc.unknown"),
    ] {
        let c = cat(&v, key);
        v.run(
            "txn.categorise",
            json!({ "id": v.txn_id(text), "category_id": c }),
        )
        .unwrap();
        assert_eq!(counted(&v, text), (Some(key.into()), "txn".into()), "{key}");
    }
    v.healthy();
}

/// "All from this payee" is one change with one undo, and it says a true number.
#[test]
fn teach_moves_every_payment_that_follows_and_undo_brings_all_back() {
    let mut v = payee_vault();
    let (food, gifts, fun) = (
        cat(&v, "food_out.restaurants"),
        cat(&v, "family.gifts"),
        cat(&v, "food_out.delivery"),
    );
    let (one, two) = (v.txn_id(RAVI1), v.txn_id(RAVI2));
    let teach = |v: &mut V, id: &str, c: &str| {
        v.run("payee.teach", json!({ "txn_id": id, "category_id": c }))
            .unwrap()
    };
    let (_, r) = teach(&mut v, &one, &food);
    assert_eq!(r["payments"], 2, "{r}");

    // The old app left the rule's category on the payment as an own pick, too.
    v.run("txn.categorise", json!({ "id": one, "category_id": food }))
        .unwrap();
    // A change from the other payment takes that one along.
    let (c, r) = teach(&mut v, &two, &gifts);
    assert_eq!(r["payments"], 2, "{r}");
    assert_eq!(counted(&v, RAVI1).0, Some("family.gifts".into()));
    assert_eq!(counted(&v, RAVI2).0, Some("family.gifts".into()));
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(counted(&v, RAVI1).0, Some("food_out.restaurants".into()));
    assert_eq!(counted(&v, RAVI2).0, Some("food_out.restaurants".into()));

    // A real exception stays, and is not counted.
    v.run("txn.categorise", json!({ "id": one, "category_id": fun }))
        .unwrap();
    let (_, r) = teach(&mut v, &two, &gifts);
    assert_eq!(r["payments"], 1, "{r}");
    assert_eq!(counted(&v, RAVI1).0, Some("food_out.delivery".into()));
    // Taught from the exception itself: it changes, too.
    let (_, r) = teach(&mut v, &one, &food);
    assert_eq!(r["payments"], 2, "{r}");
    assert_eq!(counted(&v, RAVI1).0, Some("food_out.restaurants".into()));
    assert_eq!(counted(&v, RAVI2).0, Some("food_out.restaurants".into()));
    v.healthy();
}

// ---- cases a bug hunt proved wrong once ----

#[test]
fn more_than_500_ticked_payments_can_be_changed() {
    let mut v = payee_vault();
    let id = v.txn_id(RAVI1);
    let food = cat(&v, "food_out.restaurants");
    let ids = vec![id; 501];
    let a = v.run("txn.review_many", json!({ "ids": ids, "reviewed": true }));
    let b = v.run(
        "txn.categorise_many",
        json!({ "ids": ids, "category_id": food }),
    );
    assert!(a.is_ok() && b.is_ok());
}
