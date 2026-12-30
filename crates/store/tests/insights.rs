//! Insights: spend pace, totals, changed categories, top payees, balance lines
//! (build step 9).

#![allow(clippy::inconsistent_digit_grouping)] // amounts are written as rupees_paise

use pennywise_crypto::Dek;
use pennywise_store::bank::{self, Read, ReadAccount, ReadBalance, ReadLine};
use pennywise_store::check;
use pennywise_store::cmd::{self, Command};
use pennywise_store::command::{CmdError, CmdMeta};
use pennywise_store::ledger;
use pennywise_store::vault::Vault;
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

use pennywise_core::calendar::{Date, Month};
use pennywise_store::insights;

#[test]
fn insights_add_up_and_skip_transfers() {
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
                    "2026-11-03",
                    -300_00,
                    "UPI/DR/111122223333/SWIGGY/YESB/swiggy@ybl/a",
                    99_700_00,
                    0,
                ),
                line(
                    "2026-12-01",
                    -412_00,
                    "UPI/DR/111122223334/SWIGGY/YESB/swiggy@ybl/b",
                    99_288_00,
                    1,
                ),
                line(
                    "2026-12-02",
                    -100_00,
                    "UPI/DR/111122223335/ZOMATO/YESB/z@ybl/c",
                    99_188_00,
                    2,
                ),
                line(
                    "2026-12-03",
                    65_000_00,
                    "BY TRANSFER-NEFT*HDFC0000123*N1234*ACME SALARY--",
                    164_188_00,
                    3,
                ),
            ],
            164_188_00,
            "2026-12-03",
        ),
    )
    .unwrap();
    v.healthy();
    let today = Date::parse("2026-12-03").unwrap();
    let i = insights::insights(&v.v.main, Month::parse("2026-12").unwrap(), today).unwrap();
    assert_eq!(i.days, 31);
    assert_eq!(i.spend_by_day, vec![412_00, 512_00, 512_00]);
    assert_eq!(i.month_totals.spend_minor, 512_00);
    assert_eq!(i.month_totals.income_minor, 65_000_00);
    // November is the only history: the pace is its own cumulative spend.
    assert_eq!(i.pace_by_day.len(), 31);
    assert_eq!(i.pace_by_day[1], 0);
    assert_eq!(i.pace_by_day[2], 300_00);
    assert_eq!(i.top_payees[0].name, "Swiggy");
    assert_eq!(i.top_sources.len(), 1);
    // The FY (from April) holds both months.
    assert_eq!(i.fy, 2026);
    assert_eq!(i.fy_totals.spend_minor, 812_00);

    let lines = insights::balance_lines(&v.v.main, today).unwrap();
    let l = &lines[0];
    assert_eq!(l.points.len(), 91);
    assert_eq!(
        l.points.last().unwrap(),
        &("2026-12-03".to_string(), 164_188_00)
    );
    let on = |d: &str| l.points.iter().find(|p| p.0 == d).unwrap().1;
    assert_eq!(on("2026-12-02"), 99_188_00);
    assert_eq!(on("2026-11-03"), 99_700_00);
}

#[test]
fn search_by_amount_size_dates_and_direction() {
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
                    -3_200_00,
                    "UPI/DR/1/SWIGGY/YESB/s@ybl/a",
                    96_800_00,
                    0,
                ),
                line(
                    "2026-12-02",
                    -150_000_00,
                    "UPI/DR/2/LANDLORD/YESB/l@ybl/b",
                    -53_200_00,
                    1,
                ),
                line(
                    "2026-12-03",
                    2_000_00,
                    "UPI/CR/3/RAVIKUMAR/YESB/r@ybl/c",
                    -51_200_00,
                    2,
                ),
            ],
            -51_200_00,
            "2026-12-03",
        ),
    )
    .unwrap();
    let find = |f: pennywise_store::views::TxnFilter| -> Vec<i64> {
        pennywise_store::views::txns(&v.v.main, &f)
            .unwrap()
            .into_iter()
            .map(|t| t.amount_minor)
            .collect()
    };
    use pennywise_store::views::TxnFilter;
    let q = |s: &str| TxnFilter {
        q: Some(s.into()),
        ..Default::default()
    };
    assert_eq!(find(q("3,200")), vec![-3_200_00]);
    assert_eq!(find(q("1.5l")), vec![-150_000_00]);
    assert_eq!(find(q("2k")), vec![2_000_00]);
    assert_eq!(find(q("swiggy")), vec![-3_200_00]);
    assert_eq!(
        find(TxnFilter {
            min_minor: Some(2_000_00),
            max_minor: Some(5_000_00),
            ..Default::default()
        }),
        vec![2_000_00, -3_200_00]
    );
    assert_eq!(
        find(TxnFilter {
            dir: Some("in".into()),
            ..Default::default()
        }),
        vec![2_000_00]
    );
    assert_eq!(
        find(TxnFilter {
            from: Some("2026-12-02".into()),
            to: Some("2026-12-02".into()),
            ..Default::default()
        }),
        vec![-150_000_00]
    );
}

#[test]
fn bulk_categorise_is_one_undo() {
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
                    -100_00,
                    "UPI/DR/1/TEA STALL/YESB/t@ybl/a",
                    99_900_00,
                    0,
                ),
                line(
                    "2026-12-02",
                    -120_00,
                    "UPI/DR/2/TEA STALL/YESB/t@ybl/b",
                    99_780_00,
                    1,
                ),
            ],
            99_780_00,
            "2026-12-02",
        ),
    )
    .unwrap();
    let ids: Vec<String> = pennywise_store::views::txns(&v.v.main, &Default::default())
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    let cat: String =
        v.v.main
            .query_row("SELECT id FROM category WHERE key = 'groceries'", [], |r| {
                r.get(0)
            })
            .unwrap();
    let count = |v: &V| -> i64 {
        v.v.main
            .query_row(
                "SELECT count(*) FROM d_txn WHERE category_id = ?1",
                [&cat],
                |r| r.get(0),
            )
            .unwrap()
    };
    let (c, r) = v
        .run(
            "txn.categorise_many",
            json!({ "ids": ids, "category_id": cat }),
        )
        .unwrap();
    assert_eq!(r["n"], 2);
    assert_eq!(count(&v), 2);
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(count(&v), 0);
    assert!(
        v.run(
            "txn.categorise_many",
            json!({ "ids": [], "category_id": cat })
        )
        .is_err()
    );
    v.healthy();
}

#[test]
fn reconcile_locks_and_unlock_is_undoable() {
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
                    -100_00,
                    "UPI/DR/1/TEA STALL/YESB/t@ybl/a",
                    99_900_00,
                    0,
                ),
                line(
                    "2026-12-05",
                    -120_00,
                    "UPI/DR/2/TEA STALL/YESB/t@ybl/b",
                    99_780_00,
                    1,
                ),
            ],
            99_780_00,
            "2026-12-05",
        ),
    )
    .unwrap();
    let acc: String =
        v.v.main
            .query_row("SELECT account_id FROM txn LIMIT 1", [], |r| r.get(0))
            .unwrap();
    let at = pennywise_store::lock::balance_at(&v.v.main, &acc, "2026-12-01").unwrap();
    // A wrong balance is refused, with the difference.
    assert!(
        v.run(
            "account.reconcile",
            json!({ "account_id": acc, "up_to": "2026-12-01", "balance_minor": at + 5_00 })
        )
        .is_err()
    );
    v.run(
        "account.reconcile",
        json!({ "account_id": acc, "up_to": "2026-12-01", "balance_minor": at }),
    )
    .unwrap();
    let ids: Vec<(String, String)> = {
        let mut st =
            v.v.main
                .prepare("SELECT id, booked_on FROM txn ORDER BY booked_on")
                .unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|x| x.unwrap())
            .collect()
    };
    let cat: String =
        v.v.main
            .query_row("SELECT id FROM category WHERE key = 'groceries'", [], |r| {
                r.get(0)
            })
            .unwrap();
    // Locked: the 1st. Open: the 5th.
    assert!(
        v.run(
            "txn.categorise",
            json!({ "id": ids[0].0, "category_id": cat })
        )
        .is_err()
    );
    v.run(
        "txn.categorise",
        json!({ "id": ids[1].0, "category_id": cat }),
    )
    .unwrap();
    let (c, _) = v
        .run("account.unlock", json!({ "account_id": acc }))
        .unwrap();
    v.run(
        "txn.categorise",
        json!({ "id": ids[0].0, "category_id": null }),
    )
    .unwrap();
    v.run("undo", json!({ "target": c })).unwrap();
    assert!(
        pennywise_store::lock::of_account(&v.v.main, &acc)
            .unwrap()
            .is_some()
    );
    v.healthy();
}

#[test]
fn split_counts_only_my_part_and_settles() {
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
                    -900_00,
                    "UPI/DR/1/PIZZA PLACE/YESB/p@ybl/a",
                    99_100_00,
                    0,
                ),
                line(
                    "2026-12-03",
                    300_00,
                    "UPI/CR/2/RIYA S/HDFC/r@ok/b",
                    99_400_00,
                    1,
                ),
            ],
            99_400_00,
            "2026-12-03",
        ),
    )
    .unwrap();
    let (pizza, credit): (String, String) = {
        let g = |amt: i64| -> String {
            v.v.main
                .query_row("SELECT id FROM txn WHERE amount_minor = ?1", [amt], |r| {
                    r.get(0)
                })
                .unwrap()
        };
        (g(-900_00), g(300_00))
    };
    let spend = |v: &V| -> i64 {
        v.v.main
            .query_row(
                "SELECT expense_minor FROM d_month WHERE month = '2026-12'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    };
    let income = |v: &V| -> i64 {
        v.v.main
            .query_row(
                "SELECT income_minor FROM d_month WHERE month = '2026-12'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    };
    let before = spend(&v);
    // Too much is refused.
    assert!(
        v.run(
            "split.set",
            json!({ "txn_id": pizza, "shares": [{ "name": "Riya", "amount_minor": 1000_00 }] })
        )
        .is_err()
    );
    v.run(
        "split.set",
        json!({ "txn_id": pizza, "shares": [{ "name": "Riya", "amount_minor": 300_00 }, { "name": "Arjun", "amount_minor": 300_00 }], "detail": { "people": ["Riya", "Arjun"] } }),
    )
    .unwrap();
    assert_eq!(spend(&v), before - 600_00, "only my ₹300 is spending");
    let people = pennywise_store::split::people(&v.v.main).unwrap();
    assert_eq!(people.len(), 2);
    assert!(people.iter().all(|p| p.owes_minor == 300_00));
    let riya = people.iter().find(|p| p.name == "Riya").unwrap();
    let share = riya.shares[0].id.clone();
    let inc0 = income(&v);
    let (c, _) = v
        .run("split.settle", json!({ "id": share, "txn_id": credit }))
        .unwrap();
    let flow = |v: &V| -> Option<String> {
        v.v.main
            .query_row("SELECT flow FROM d_txn WHERE txn_id = ?1", [&credit], |r| {
                r.get(0)
            })
            .unwrap()
    };
    assert_eq!(
        flow(&v).as_deref(),
        Some("repaid"),
        "money paid back is not income"
    );
    assert_eq!(income(&v), inc0);
    let people = pennywise_store::split::people(&v.v.main).unwrap();
    assert_eq!(
        people.iter().find(|p| p.name == "Riya").unwrap().owes_minor,
        0
    );
    // A settled split cannot be changed.
    assert!(v.run("split.remove", json!({ "txn_id": pizza })).is_err());
    v.run("undo", json!({ "target": c })).unwrap();
    assert_ne!(flow(&v).as_deref(), Some("repaid"));
    v.run("split.remove", json!({ "txn_id": pizza })).unwrap();
    assert_eq!(spend(&v), before);
    // All of it for one person: the payment is money lent.
    v.run(
        "split.set",
        json!({ "txn_id": pizza, "shares": [{ "name": "riya", "amount_minor": 900_00 }] }),
    )
    .unwrap();
    assert_eq!(spend(&v), before - 900_00);
    assert_eq!(
        pennywise_store::split::people(&v.v.main).unwrap().len(),
        2,
        "same name, same person"
    );
    v.healthy();
}

#[test]
fn recurring_found_tracked_and_late() {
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
                    "2026-08-01",
                    -20_000_00,
                    "UPI/DR/11/MR LANDLORD/HDFC/l@ok/rent",
                    80_000_00,
                    0,
                ),
                line(
                    "2026-09-01",
                    -20_000_00,
                    "UPI/DR/12/MR LANDLORD/HDFC/l@ok/rent",
                    60_000_00,
                    1,
                ),
                line(
                    "2026-10-02",
                    -20_000_00,
                    "UPI/DR/13/MR LANDLORD/HDFC/l@ok/rent",
                    40_000_00,
                    2,
                ),
                line(
                    "2026-11-01",
                    -20_000_00,
                    "UPI/DR/14/MR LANDLORD/HDFC/l@ok/rent",
                    20_000_00,
                    3,
                ),
            ],
            20_000_00,
            "2026-11-01",
        ),
    )
    .unwrap();
    v.run("payee.scan", json!({})).unwrap();
    let d = |s: &str| pennywise_core::calendar::Date::parse(s).unwrap();
    let sug = pennywise_store::recurring::suggestions(&v.v.main, d("2026-11-20")).unwrap();
    assert_eq!(sug.len(), 1, "{sug:?}");
    let s = &sug[0];
    assert_eq!(
        (s.cadence.as_str(), s.amount_minor, s.next_on.as_str()),
        ("monthly", -20_000_00, "2026-12-01")
    );
    v.run(
        "recurring.add",
        json!({ "name": "Rent", "kind": "rent", "payee_id": s.payee_id, "amount_minor": s.amount_minor, "cadence": "monthly", "start_on": "2026-08-01" }),
    )
    .unwrap();
    assert!(
        pennywise_store::recurring::suggestions(&v.v.main, d("2026-11-20"))
            .unwrap()
            .is_empty()
    );
    let st = |v: &V, day: &str| {
        pennywise_store::recurring::series(&v.v.main, d(day))
            .unwrap()
            .remove(0)
    };
    let a = st(&v, "2026-11-20");
    assert_eq!(
        (a.state.as_str(), a.next_on.as_deref()),
        ("paid", Some("2026-12-01"))
    );
    assert_eq!(
        st(&v, "2026-11-29").state,
        "due",
        "a few days early is the next cycle"
    );
    let late = st(&v, "2026-12-09");
    assert_eq!((late.state.as_str(), late.in_days), ("late", Some(-8)));
    let missed = st(&v, "2026-12-25");
    assert_eq!(
        (
            missed.state.as_str(),
            missed.missed_on.as_deref(),
            missed.due_on.as_deref()
        ),
        ("due", Some("2026-12-01"), Some("2027-01-01"))
    );
    let (c, _) = v
        .run(
            "recurring.end",
            json!({ "id": a.id, "ended_on": "2026-12-01" }),
        )
        .unwrap();
    assert_eq!(st(&v, "2026-12-09").state, "ended");
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(st(&v, "2026-12-09").state, "late");
    v.healthy();
}

#[test]
fn own_categories_with_icons() {
    let mut v = vault();
    let food: String =
        v.v.main
            .query_row("SELECT id FROM category WHERE key = 'food_out'", [], |r| {
                r.get(0)
            })
            .unwrap();
    // The widget's subcategories are built in now.
    let lunch: i64 =
        v.v.main
            .query_row(
                "SELECT count(*) FROM category WHERE key = 'food_out.lunch'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(lunch, 1);
    let (_, r) = v
        .run(
            "category.create",
            json!({ "name": "Late-night snacks", "parent_id": food, "icon": "moon" }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    let (flow, icon): (String, String) =
        v.v.main
            .query_row(
                "SELECT flow_default, icon FROM category WHERE id = ?1",
                [&id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
    assert_eq!((flow.as_str(), icon.as_str()), ("expense", "moon"));
    assert!(
        v.run(
            "category.create",
            json!({ "name": "late-night  snacks", "parent_id": food })
        )
        .is_err(),
        "same name"
    );
    assert!(
        v.run(
            "category.create",
            json!({ "name": "Deeper", "parent_id": id })
        )
        .is_err(),
        "two levels only"
    );
    assert!(
        v.run("category.create", json!({ "name": "Bad", "icon": "<svg>" }))
            .is_err()
    );
    let (_, r) = v
        .run(
            "category.create",
            json!({ "name": "Side gigs", "direction": "income", "icon": "guitar" }),
        )
        .unwrap();
    let gig = r["id"].as_str().unwrap().to_string();
    v.run(
        "category.update",
        json!({ "id": gig, "name": "Side gigs & tips", "icon": "" }),
    )
    .unwrap();
    let (c, _) = v
        .run("category.archive", json!({ "id": gig, "archived": true }))
        .unwrap();
    let cats = pennywise_store::views::categories(&v.v.main).unwrap();
    let g = cats.iter().find(|c| c.id == gig).unwrap();
    assert!(g.archived && g.icon.is_none() && g.name == "Side gigs & tips" && g.flow == "income");
    v.run("undo", json!({ "target": c })).unwrap();
    assert!(
        !pennywise_store::views::categories(&v.v.main)
            .unwrap()
            .iter()
            .find(|c| c.id == gig)
            .unwrap()
            .archived
    );
    v.healthy();
}

#[test]
fn demo_data_fills_every_screen() {
    let mut v = vault();
    let today = pennywise_core::calendar::Date::parse("2026-12-11").unwrap();
    pennywise_store::demo::fill(&mut v.v, today).unwrap();
    let n: i64 =
        v.v.main
            .query_row("SELECT count(*) FROM txn", [], |r| r.get(0))
            .unwrap();
    assert!(n > 100, "{n}");
    assert!(
        pennywise_store::check::ledger(&v.v.main)
            .unwrap()
            .is_empty()
    );
    // Friends first; a shop with a person's name only at the end; no plain shop.
    let c = pennywise_store::views::contacts(&v.v.main).unwrap();
    let at = |n: &str| c.iter().position(|c| c.name == n);
    assert!(at("Rohan M").unwrap() < at("Chai Point").unwrap());
    assert!(at("Swiggy").is_none() && at("Self").is_none());
    let people = pennywise_store::split::people(&v.v.main).unwrap();
    assert_eq!(people.len(), 3);
    let n = |sql: &str| -> i64 { v.v.main.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(
        n("SELECT count(*) FROM bill WHERE deleted_at IS NULL AND state = 'read'"),
        21
    );
    assert_eq!(
        n("SELECT count(*) FROM bill WHERE deleted_at IS NULL AND filed_as = 'cash'"),
        1
    );
    assert_eq!(n("SELECT count(*) FROM trip WHERE deleted_at IS NULL"), 2);
    assert!(n("SELECT count(*) FROM payee") > 10);
    let goods = pennywise_store::goods::list(&v.v.main).unwrap();
    assert!(goods.len() > 20, "{}", goods.len());
    assert!(
        goods.iter().any(|g| g.prices.len() > 1),
        "an item bought twice"
    );
    assert_eq!(
        n("SELECT count(*) FROM bill WHERE deleted_at IS NULL AND state = 'failed'"),
        1
    );
    assert!(n("SELECT count(*) FROM transfer_link WHERE deleted_at IS NULL AND kind = 'own'") >= 3);
    assert!(
        n("SELECT count(*) FROM transfer_link WHERE deleted_at IS NULL AND kind = 'card_bill'")
            >= 2
    );
    assert_eq!(
        n("SELECT count(*) FROM refund_link WHERE deleted_at IS NULL"),
        2
    );
    assert_eq!(
        n("SELECT count(*) FROM account_lock WHERE deleted_at IS NULL"),
        1
    );
    assert_eq!(
        n("SELECT count(*) FROM split_share WHERE settled_at IS NOT NULL"),
        4
    );
    // Only Pennywise 1's categories: no category of the demo's own.
    assert_eq!(
        n("SELECT count(*) FROM category WHERE key IS NULL AND deleted_at IS NULL"),
        0
    );
    assert_eq!(
        n(
            "SELECT count(*) FROM category WHERE parent_id IS NULL AND archived_at IS NULL AND deleted_at IS NULL"
        ),
        26
    );
}

#[test]
fn demo_recurring_payments_are_seen() {
    let mut v = vault();
    let today = pennywise_core::calendar::Date::parse("2026-12-11").unwrap();
    pennywise_store::demo::fill(&mut v.v, today).unwrap();
    let s = pennywise_store::recurring::series(&v.v.main, today).unwrap();
    let rent = s.iter().find(|x| x.name == "Rent").unwrap();
    assert!(rent.amount_minor < 0);
    assert_eq!(rent.state, "paid", "{}", rent.state);
}

#[test]
fn plan_numbers_from_demo() {
    let mut v = vault();
    let today = pennywise_core::calendar::Date::parse("2026-12-11").unwrap();
    pennywise_store::demo::fill(&mut v.v, today).unwrap();
    let p = pennywise_store::plan::plan(&v.v.main, today).unwrap();
    eprintln!("{p:#?}");
    assert_eq!(p.days_left, 21);
    assert_eq!(p.income_minor, 7_200_000);
    assert!(p.spent_minor > 0 && p.safe_minor > 0);
    // Claude Pro and Jio are due on the 12th; rent and Netflix are paid.
    assert_eq!(p.bills_due_minor, 195_000 + 29_900);
    assert_eq!(
        p.safe_minor,
        p.income_minor - p.spent_minor - p.bills_due_minor
    );
    assert!(p.forecast_minor > p.spent_minor);
    assert!(!p.savings.is_empty());
    assert!(p.emergency_months_x10.unwrap() > 0);
    assert!(!p.fy.is_empty());
    assert!(
        p.leaks.iter().any(|l| l.name.contains("Chai Point")),
        "{:?}",
        p.leaks
    );
}

#[test]
fn goals_track_an_account_or_a_number() {
    let mut v = vault();
    let today = pennywise_core::calendar::Date::parse("2026-12-11").unwrap();
    pennywise_store::demo::fill(&mut v.v, today).unwrap();
    let p = pennywise_store::plan::plan(&v.v.main, today).unwrap();
    let trip = p.goals.iter().find(|g| g.name == "Goa trip").unwrap();
    assert_eq!(trip.saved_minor, 1_200_000);
    assert_eq!(trip.months_left, Some(6));
    assert_eq!(trip.monthly_minor, Some((3_000_000 - 1_200_000) / 6));
    let rainy = p.goals.iter().find(|g| g.account_name.is_some()).unwrap();
    assert!(rainy.saved_minor > 12_000_000);
}

#[test]
fn guesses_are_checked_and_go_when_taken() {
    let mut v = vault();
    let today = pennywise_core::calendar::Date::parse("2026-12-11").unwrap();
    pennywise_store::demo::fill(&mut v.v, today).unwrap();
    use pennywise_store::guess;
    let demo = guess::list(&v.v.main).unwrap();
    assert!(!demo.is_empty(), "the demo shows guesses");
    // Ask about the rest: candidates never include transfers or split payments.
    let rows = guess::candidates(&v.v.main, 500).unwrap();
    assert!(!rows.is_empty());
    for r in &rows {
        let t = r["text"].as_str().unwrap();
        assert!(!t.contains("Self/"), "{t}");
        assert!(!t.contains("Toit"), "{t}");
    }
    let out_row = rows
        .iter()
        .find(|r| r["amount_minor"].as_i64().unwrap() < 0 && r["over"].is_null())
        .unwrap();
    let id = out_row["id"].as_str().unwrap().to_string();
    let cats = guess::categories(&v.v.main).unwrap();
    let income = cats
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["type"] == "income")
        .unwrap()["name"]
        .as_str()
        .unwrap()
        .to_string();
    let expense = cats
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["type"] == "expense")
        .unwrap()["name"]
        .as_str()
        .unwrap()
        .to_string();
    // A made-up name and a money-in category for money out are both dropped.
    for bad in ["Made up", income.as_str()] {
        let kept =
            guess::save(&v.v.main, "m", &rows, &[json!({"id": id, "category": bad})]).unwrap();
        assert_eq!(kept, 0, "{bad}");
    }
    assert!(guess::of_txn(&v.v.main, &id).unwrap().is_none());
    let kept = guess::save(
        &v.v.main,
        "m",
        &rows,
        &[json!({"id": id, "category": expense.to_uppercase(), "subcategory": "nope"})],
    )
    .unwrap();
    assert_eq!(kept, 1);
    let g = guess::of_txn(&v.v.main, &id).unwrap().expect("kept");
    // A kept guess counts at once, marked as the model's.
    let src = |v: &Vault| -> (Option<String>, String) {
        v.main
            .query_row(
                "SELECT category_id, cat_source FROM d_txn WHERE txn_id = ?1 AND line_no = 0",
                [&id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    };
    assert_eq!(src(&v.v), (g.category_id.clone(), "guess".into()));
    // Switched off, it is only a suggestion again.
    v.run("setting.set", json!({"key": "guess.auto", "value": false}))
        .unwrap();
    assert_eq!(src(&v.v).1, "none");
    v.run("setting.set", json!({"key": "guess.auto", "value": true}))
        .unwrap();
    assert_eq!(src(&v.v).1, "guess");
    // Taking it the normal way makes the guess go.
    v.run(
        "txn.categorise",
        json!({"id": id, "category_id": g.category_id}),
    )
    .unwrap();
    assert!(guess::of_txn(&v.v.main, &id).unwrap().is_none());
    assert_eq!(src(&v.v).1, "txn");
    // A dismissed guess is not asked about again.
    let other = demo[0].txn_id.clone();
    guess::dismiss(&v.v.main, std::slice::from_ref(&other)).unwrap();
    assert!(guess::of_txn(&v.v.main, &other).unwrap().is_none());
    assert!(
        !guess::candidates(&v.v.main, 500)
            .unwrap()
            .iter()
            .any(|r| r["id"] == other.as_str())
    );
}

/// Category and where it came from.
fn cat_of(v: &Vault, id: &str) -> (Option<String>, String) {
    v.main
        .query_row(
            "SELECT category_id, cat_source FROM d_txn WHERE txn_id = ?1 AND line_no = 0",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

fn main_category(v: &Vault, not: &str) -> (String, String) {
    v.main
        .query_row(
            "SELECT id, name FROM category WHERE parent_id IS NULL AND flow_default = 'expense' \
             AND archived_at IS NULL AND deleted_at IS NULL AND id <> ?1 ORDER BY sort DESC LIMIT 1",
            [not],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

#[test]
fn a_payment_with_a_note_gets_a_waiting_guess() {
    use pennywise_store::guess;
    let mut v = vault();
    // Today, so "the last 90 days" of the real clock holds these payments.
    let today: String =
        v.v.main
            .query_row("SELECT date('now')", [], |r| r.get(0))
            .unwrap();
    let today = pennywise_core::calendar::Date::parse(&today).unwrap();
    pennywise_store::demo::fill(&mut v.v, today).unwrap();
    let asked = |v: &Vault, id: &str| {
        guess::candidates(&v.main, 10_000)
            .unwrap()
            .into_iter()
            .find(|r| r["id"] == id)
    };
    // One with a category from a rule and no note is left alone.
    let id: String = v
        .v
        .main
        .query_row(
            "SELECT d.txn_id FROM d_txn d LEFT JOIN txn_user u ON u.txn_id = d.txn_id \
             WHERE d.line_no = 0 AND d.cat_source = 'rule' AND d.flow = 'expense' AND d.amount_minor < 0 \
             AND u.note IS NULL AND NOT EXISTS (SELECT 1 FROM category_guess g WHERE g.txn_id = d.txn_id) \
             AND d.booked_on >= date('now', '-60 days') ORDER BY d.txn_id LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    if let Some(r) = asked(&v.v, &id) {
        assert!(
            r["remark"].is_string(),
            "only a remark is a reason to ask: {r}"
        );
    }
    let before = cat_of(&v.v, &id);
    v.run("txn.note", json!({"id": id, "note": "gift for Asha"}))
        .unwrap();
    let row = asked(&v.v, &id).expect("a note is a reason to ask");
    assert_eq!(row["note_now"], "gift for Asha");
    assert!(row["now"].is_string(), "the model sees today's category");
    let (other, name) = main_category(&v.v, before.0.as_deref().unwrap());
    let answer = [json!({"id": id, "category": name, "reason": "It is a gift."})];
    assert_eq!(
        guess::save(&v.v.main, "m", std::slice::from_ref(&row), &answer).unwrap(),
        1
    );
    // The rule's category stays; the answer waits.
    assert_eq!(cat_of(&v.v, &id), before);
    let g = guess::of_txn(&v.v.main, &id).unwrap().unwrap();
    assert!(g.change);
    assert_eq!(
        (g.category_id.as_deref().unwrap_or(""), g.reason.as_str()),
        (other.as_str(), "It is a gift.")
    );
    // The note was read: not asked again until it changes.
    assert!(asked(&v.v, &id).is_none());

    // No, then undo of the no.
    let ids = std::slice::from_ref(&id);
    guess::dismiss(&v.v.main, ids).unwrap();
    assert!(guess::of_txn(&v.v.main, &id).unwrap().is_none());
    assert!(asked(&v.v, &id).is_none());
    // By hand it can be asked, and the model hears what was refused.
    let again = guess::asked(&v.v.main, ids).unwrap();
    assert_eq!(again[0]["not"], json!([name]));
    assert_eq!(guess::save(&v.v.main, "m", &again, &answer).unwrap(), 0);
    assert!(guess::of_txn(&v.v.main, &id).unwrap().is_none());
    guess::restore(&v.v.main, ids).unwrap();
    assert_eq!(
        guess::of_txn(&v.v.main, &id).unwrap().unwrap().category_id,
        Some(other.clone())
    );

    // Yes: the user's own pick, reviewed, and one undo takes it all back.
    let (_, r) = v.run("guess.accept", json!({"ids": [id]})).unwrap();
    assert_eq!(r["n"], 1);
    assert_eq!(cat_of(&v.v, &id), (Some(other.clone()), "txn".into()));
    assert!(guess::of_txn(&v.v.main, &id).unwrap().is_none());
    assert!(v.run("guess.accept", json!({"ids": [id]})).is_err());

    // An answer that repeats the category does not wait.
    v.run("txn.note", json!({"id": id, "note": "gift for Rohan"}))
        .unwrap();
    let row = asked(&v.v, &id).expect("a changed note is asked about");
    assert_eq!(
        guess::save(&v.v.main, "m", std::slice::from_ref(&row), &answer).unwrap(),
        0
    );
    assert!(guess::of_txn(&v.v.main, &id).unwrap().is_none());

    // A pick made while the model was thinking wins: the answer is dropped.
    v.run("txn.note", json!({"id": id, "note": "third note"}))
        .unwrap();
    let row = asked(&v.v, &id).unwrap();
    let first = before.0.clone().unwrap();
    v.run("txn.categorise", json!({"id": id, "category_id": first}))
        .unwrap();
    assert_eq!(
        guess::save(&v.v.main, "m", std::slice::from_ref(&row), &answer).unwrap(),
        0
    );
    assert_eq!(cat_of(&v.v, &id), (Some(first), "txn".into()));
    assert!(guess::of_txn(&v.v.main, &id).unwrap().is_none());
}

#[test]
fn approving_a_guess_can_be_undone() {
    use pennywise_store::guess;
    let mut v = vault();
    let today = pennywise_core::calendar::Date::parse("2026-12-11").unwrap();
    pennywise_store::demo::fill(&mut v.v, today).unwrap();
    let wait = guess::list(&v.v.main).unwrap();
    assert!(wait.iter().any(|g| g.change) && wait.iter().any(|g| !g.change));
    assert!(wait.iter().all(|g| !g.reason.is_empty()));
    let ids: Vec<String> = wait.iter().map(|g| g.txn_id.clone()).collect();
    let was: Vec<_> = ids.iter().map(|i| cat_of(&v.v, i)).collect();
    let (cmd, _) = v.run("guess.accept", json!({"ids": ids})).unwrap();
    assert!(guess::list(&v.v.main).unwrap().is_empty());
    assert!(ids.iter().all(|i| cat_of(&v.v, i).1 == "txn"));
    v.run("undo", json!({"target": cmd})).unwrap();
    assert_eq!(guess::list(&v.v.main).unwrap().len(), ids.len());
    assert_eq!(was, ids.iter().map(|i| cat_of(&v.v, i)).collect::<Vec<_>>());
}

#[test]
fn wealth_tax_and_tips_from_demo() {
    let mut v = vault();
    let today = pennywise_core::calendar::Date::parse("2026-12-11").unwrap();
    pennywise_store::demo::fill(&mut v.v, today).unwrap();
    let w = pennywise_store::wealth::wealth(&v.v.main, today).unwrap();
    let nw = &w.net_worth;
    assert!(
        nw.lines
            .iter()
            .any(|l| l.source == "holding" && l.value_minor < 0),
        "a loan is owed"
    );
    assert_eq!(nw.net_minor, nw.has_minor - nw.owes_minor);
    assert!(nw.projection[3].value_minor > nw.net_minor);
    assert_eq!(w.tax.fy, 2026);
    assert!(
        (8..=9).contains(&w.tax.months_seen),
        "{}",
        w.tax.months_seen
    );
    assert!(
        w.tax.old.tax_minor > w.tax.new.tax_minor,
        "the new regime is lower for the demo"
    );
    assert_eq!(w.tax.better, "new");
    assert!(w.tax.income_year_minor > 0);
    assert!(w.tax.old.deductions_minor > 0);
    assert!(!w.tips.is_empty());
    assert!(
        w.tips.iter().any(|t| t.title.contains("Personal loan")),
        "the 14.5% loan is called out"
    );
    // A holding can be changed and removed, with undo.
    let id = nw
        .lines
        .iter()
        .find(|l| l.name == "Gold coins")
        .unwrap()
        .id
        .clone();
    v.run("holding.update", json!({"id": id, "name": "Gold", "kind": "gold", "value_minor": 7_000_000, "as_of": "2026-12-11"}))
        .unwrap();
    v.run("holding.remove", json!({"id": id})).unwrap();
    assert!(
        v.run(
            "holding.add",
            json!({"name": "x", "kind": "spaceship", "value_minor": 1, "as_of": "2026-12-11"})
        )
        .is_err()
    );
}

/// Activity: what can be taken back, by whom it was done, and no empty changes.
#[test]
fn activity_says_what_can_be_taken_back() {
    use pennywise_store::activity::{Entry, list};
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let l = line(
        "2026-12-01",
        -100_00,
        "UPI/DR/1/TEA STALL/YESB/t@ybl/a",
        900_00,
        0,
    );
    let (fetch, _) = v
        .import(&conn, &read(vec![l], 900_00, "2026-12-01"))
        .unwrap();
    let id = pennywise_store::views::txns(&v.v.main, &Default::default()).unwrap()[0]
        .id
        .clone();
    let entry = |v: &V, cmd: &str| -> Entry {
        list(&v.v.main, None, 50, None, "all", None)
            .unwrap()
            .into_iter()
            .find(|e| e.cmd_id == cmd)
            .unwrap()
    };
    let f = entry(&v, &fetch);
    assert!(!f.can_undo);
    assert!(v.run("undo", json!({ "target": fetch })).is_err());
    assert_eq!(
        v.v.main
            .query_row("SELECT count(*) FROM d_txn", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );

    let (n1, _) = v
        .run("txn.note", json!({ "id": id, "note": "one" }))
        .unwrap();
    let e = entry(&v, &n1);
    assert!(e.can_undo && !e.changed_later);
    // A new row has many empty fields; only the note is a change.
    let labels: Vec<_> = e.items[0]
        .changes
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    assert_eq!(labels, ["Note"]);

    let found = |f: &str| {
        list(&v.v.main, None, 50, None, "all", Some(f))
            .unwrap()
            .len()
    };
    assert!(found("tea") >= 2 && found("zebra") == 0);

    // A later change comes first.
    let (n2, _) = v
        .run("txn.note", json!({ "id": id, "note": "two" }))
        .unwrap();
    assert!(entry(&v, &n1).changed_later);
    assert!(matches!(
        v.run("undo", json!({ "target": n1 })),
        Err(CmdError::Conflict(_))
    ));
    let c = &entry(&v, &n2).items[0].changes[0];
    assert_eq!(c.from.as_deref(), Some("“one”"));

    // Take it back, bring it back, take it back again: the note follows, and so do the marks.
    let note = |v: &V| -> String {
        v.v.main
            .query_row("SELECT note FROM txn_user WHERE txn_id = ?1", [&id], |r| {
                r.get(0)
            })
            .unwrap()
    };
    let (u1, _) = v.run("undo", json!({ "target": n2 })).unwrap();
    assert_eq!(note(&v), "one");
    assert!(entry(&v, &n2).undone && entry(&v, &n2).undone_at.is_some());
    assert_eq!(entry(&v, &u1).title, "Took back: Edited a note");
    let (u2, _) = v.run("undo", json!({ "target": u1 })).unwrap();
    assert_eq!(note(&v), "two");
    assert!(!entry(&v, &n2).undone, "brought back");
    assert!(entry(&v, &u1).undone && !entry(&v, &u1).can_undo);
    assert_eq!(entry(&v, &u2).title, "Put again: Edited a note");
    v.run("undo", json!({ "target": u2 })).unwrap();
    assert_eq!(note(&v), "one");
    assert!(entry(&v, &n2).undone);
    v.healthy();
}

#[test]
fn a_plan_with_no_payee_is_found_by_its_name_words_a_few_days_late() {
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
                    "2026-11-19",
                    -1_000_00,
                    "ACH D- CANARA ROBECO MF-1234",
                    50_000_00,
                    0,
                ),
                line(
                    "2026-11-23",
                    -1_000_00,
                    "ACH D- NIPPON INDIA MF-5678",
                    49_000_00,
                    1,
                ),
            ],
            49_000_00,
            "2026-11-23",
        ),
    )
    .unwrap();
    let add = |v: &mut V, name: &str, day: &str| {
        v.run(
            "recurring.add",
            json!({ "name": name, "kind": "subscription", "amount_minor": -1_000_00, "cadence": "monthly", "start_on": day }),
        )
        .unwrap();
    };
    add(
        &mut v,
        "Canara Robeco Emerging Equities Fund Direct Growth",
        "2026-10-17",
    );
    add(
        &mut v,
        "Motilal Oswal Midcap Fund Direct Growth",
        "2026-10-21",
    );
    let d = |s: &str| pennywise_core::calendar::Date::parse(s).unwrap();
    let all = pennywise_store::recurring::series(&v.v.main, d("2026-11-25")).unwrap();
    let of = |n: &str| all.iter().find(|s| s.name.starts_with(n)).unwrap();
    assert_eq!(
        of("Canara").state,
        "paid",
        "two days late still counts: {:?}",
        of("Canara")
    );
    assert_ne!(
        of("Motilal").state,
        "paid",
        "the Nippon payment is not Motilal's"
    );
}

#[test]
fn the_calendar_finds_a_plan_on_its_account_and_asks_when_two_fit() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    v.import(
        &conn,
        &read(
            vec![
                line("2026-10-20", -1_500_00, "NACH DR ICCL 1001", 60_000_00, 0),
                line("2026-11-22", -1_500_00, "NACH DR ICCL 1002", 58_500_00, 1),
                line("2026-12-18", -1_500_00, "NACH DR ICCL 1003", 57_000_00, 2),
                line("2026-12-19", -1_500_00, "UPI TO A FRIEND", 55_500_00, 3),
            ],
            55_500_00,
            "2026-12-19",
        ),
    )
    .unwrap();
    let account: String =
        v.v.main
            .query_row("SELECT id FROM account LIMIT 1", [], |r| r.get(0))
            .unwrap();
    v.run(
        "recurring.add",
        json!({ "name": "Some Fund Direct Growth", "kind": "subscription", "account_id": account,
                "amount_minor": -1_500_00, "cadence": "monthly", "start_on": "2026-10-18" }),
    )
    .unwrap();
    let d = |s: &str| pennywise_core::calendar::Date::parse(s).unwrap();
    let all = pennywise_store::recurring::series(&v.v.main, d("2026-12-25")).unwrap();
    let s = &all[0];
    // Two days late, four days late: found by the day alone. December has two that fit: a question.
    assert_eq!(s.hits.len(), 2, "{s:?}");
    assert_eq!(s.asks.len(), 1, "{s:?}");
    assert_eq!(s.asks[0].due_on, "2026-12-18");
    assert_eq!(s.asks[0].txn_ids.len(), 2);
    // The user says which: it counts, and the question is gone.
    let id = |v: &V, t: &str| -> String {
        v.v.main
            .query_row("SELECT id FROM txn WHERE text = ?1", [t], |r| r.get(0))
            .unwrap()
    };
    let yes = id(&v, "NACH DR ICCL 1003");
    let no = id(&v, "UPI TO A FRIEND");
    v.run(
        "setting.set",
        json!({ "key": "recurring.picks", "value": { s.id.clone(): { "yes": [yes], "no": [no] } } }),
    )
    .unwrap();
    let all = pennywise_store::recurring::series(&v.v.main, d("2026-12-25")).unwrap();
    assert_eq!(all[0].hits.len(), 3, "{:?}", all[0]);
    assert!(all[0].asks.is_empty());
    assert_eq!(all[0].state, "paid");
}

#[test]
fn two_plans_with_one_payee_and_amount_take_one_payment_each_per_month() {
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
                    "2026-11-03",
                    -1_000_00,
                    "NACH DR CLEARING CORP",
                    60_000_00,
                    0,
                ),
                line(
                    "2026-11-09",
                    -1_000_00,
                    "NACH DR CLEARING CORP",
                    59_000_00,
                    1,
                ),
                line(
                    "2026-12-03",
                    -1_000_00,
                    "NACH DR CLEARING CORP",
                    58_000_00,
                    2,
                ),
                line(
                    "2026-12-09",
                    -1_000_00,
                    "NACH DR CLEARING CORP",
                    57_000_00,
                    3,
                ),
            ],
            57_000_00,
            "2026-12-09",
        ),
    )
    .unwrap();
    let payee: String =
        v.v.main
            .query_row(
                "SELECT payee_id FROM d_txn WHERE payee_id IS NOT NULL LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
    for (name, day) in [("First Fund", "2026-11-03"), ("Second Fund", "2026-11-09")] {
        v.run(
            "recurring.add",
            json!({ "name": name, "kind": "subscription", "payee_id": payee, "amount_minor": -1_000_00, "cadence": "monthly", "start_on": day }),
        )
        .unwrap();
    }
    let d = |s: &str| pennywise_core::calendar::Date::parse(s).unwrap();
    let all = pennywise_store::recurring::series(&v.v.main, d("2026-12-12")).unwrap();
    for s in &all {
        let days: Vec<&str> = s.hits.iter().map(|h| h.booked_on.as_str()).collect();
        let want = if s.name == "First Fund" {
            ["2026-12-03", "2026-11-03"]
        } else {
            ["2026-12-09", "2026-11-09"]
        };
        assert_eq!(days, want, "{} from {}", s.name, s.start_on);
    }
}

#[test]
fn many_payments_of_one_payee_give_each_plan_one_a_month() {
    for starts in [["2026-10-03", "2026-10-09"], ["2026-12-03", "2026-12-09"]] {
        one_a_month(starts);
    }
}

fn one_a_month(starts: [&str; 2]) {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let mut lines = vec![];
    let mut bal = 90_000_00;
    let mut n = 0;
    for m in ["2026-10", "2026-11", "2026-12"] {
        for d in ["03", "08", "13", "17", "23"] {
            bal -= 1_000_00;
            lines.push(line(
                &format!("{m}-{d}"),
                -1_000_00,
                "NACH DR CLEARING CORP",
                bal,
                n,
            ));
            n += 1;
        }
    }
    v.import(&conn, &read(lines, bal, "2026-12-23")).unwrap();
    let payee: String =
        v.v.main
            .query_row(
                "SELECT payee_id FROM d_txn WHERE payee_id IS NOT NULL LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
    for (name, day) in [("First Fund", starts[0]), ("Second Fund", starts[1])] {
        v.run(
            "recurring.add",
            json!({ "name": name, "kind": "subscription", "payee_id": payee, "amount_minor": -1_000_00, "cadence": "monthly", "start_on": day }),
        )
        .unwrap();
    }
    let d = |s: &str| pennywise_core::calendar::Date::parse(s).unwrap();
    let all = pennywise_store::recurring::series(&v.v.main, d("2026-12-28")).unwrap();
    for s in &all {
        let days: Vec<&str> = s.hits.iter().map(|h| h.booked_on.as_str()).collect();
        let want: &[&str] = if s.name == "First Fund" {
            &["2026-12-03", "2026-11-03", "2026-10-03"]
        } else {
            &["2026-12-08", "2026-11-08", "2026-10-08"]
        };
        assert_eq!(days, want, "{} from {}", s.name, s.start_on);
    }
}

#[test]
fn a_deleted_category_moves_its_payments_and_undo_brings_all_back() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    v.import(
        &conn,
        &read(
            vec![line("2026-12-02", -500_00, "PET SHOP", 9_500_00, 0)],
            9_500_00,
            "2026-12-05",
        ),
    )
    .unwrap();
    let txn: String =
        v.v.main
            .query_row("SELECT id FROM txn WHERE text = 'PET SHOP'", [], |r| {
                r.get(0)
            })
            .unwrap();
    let (_, r) = v
        .run(
            "category.create",
            json!({ "name": "Pets", "direction": "expense" }),
        )
        .unwrap();
    let pets = r["id"].as_str().unwrap().to_string();
    let (_, r) = v
        .run(
            "category.create",
            json!({ "name": "Food", "parent_id": pets }),
        )
        .unwrap();
    let pet_food = r["id"].as_str().unwrap().to_string();
    v.run(
        "txn.categorise",
        json!({ "id": txn, "category_id": pet_food }),
    )
    .unwrap();
    let food: String =
        v.v.main
            .query_row("SELECT id FROM category WHERE key = 'food_out'", [], |r| {
                r.get(0)
            })
            .unwrap();
    let listed = |v: &V, id: &str| {
        pennywise_store::views::categories(&v.v.main)
            .unwrap()
            .iter()
            .any(|c| c.id == id)
    };

    let (cmd, r) = v
        .run("category.remove", json!({ "id": pets, "move_to": food }))
        .unwrap();
    assert_eq!(r["moved"], 1, "{r}");
    assert_eq!(cat_of(&v.v, &txn).0.as_deref(), Some(food.as_str()));
    assert!(
        !listed(&v, &pets) && !listed(&v, &pet_food),
        "both levels go"
    );
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(cat_of(&v.v, &txn).0.as_deref(), Some(pet_food.as_str()));
    assert!(listed(&v, &pets) && listed(&v, &pet_food));

    // With nowhere to go, the payment has no category.
    v.run("category.remove", json!({ "id": pets })).unwrap();
    assert_eq!(cat_of(&v.v, &txn).0, None);
    // Not into itself, and not the kinds the app files by itself.
    let own: String =
        v.v.main
            .query_row(
                "SELECT id FROM category WHERE key = 'transfer.own'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert!(v.run("category.remove", json!({ "id": own })).is_err());
    assert!(
        v.run("category.remove", json!({ "id": food, "move_to": food }))
            .is_err()
    );
    v.healthy();
}

/// The user's case: a plan added on its latest due day, paid every month for long before,
/// with a month missing. The calendar goes back to the oldest payment, past the gap.
#[test]
fn a_late_plan_finds_every_earlier_month_past_a_gap() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let mut lines = vec![];
    let mut bal = 90_000_00;
    for (n, day) in [
        "2026-06-03",
        "2026-07-04",
        "2026-09-03",
        "2026-10-02",
        "2026-11-03",
        "2026-12-03",
    ]
    .iter()
    .enumerate()
    {
        bal -= 1_000_00;
        lines.push(line(
            day,
            -1_000_00,
            &format!("ACH D- FUND SIP {n}"),
            bal,
            n as i64,
        ));
    }
    v.import(&conn, &read(lines, bal, "2026-12-20")).unwrap();
    let account: String =
        v.v.main
            .query_row("SELECT account_id FROM d_txn LIMIT 1", [], |r| r.get(0))
            .unwrap();
    v.run(
        "recurring.add",
        json!({ "name": "Mid Cap Fund", "kind": "sip", "account_id": account, "amount_minor": -1_000_00, "cadence": "monthly", "start_on": "2026-12-03" }),
    )
    .unwrap();
    let d = |s: &str| pennywise_core::calendar::Date::parse(s).unwrap();
    let all = pennywise_store::recurring::series(&v.v.main, d("2026-12-28")).unwrap();
    let s = all.iter().find(|s| s.name == "Mid Cap Fund").unwrap();
    let days: Vec<&str> = s.hits.iter().map(|h| h.booked_on.as_str()).collect();
    assert_eq!(
        days,
        [
            "2026-12-03",
            "2026-11-03",
            "2026-10-02",
            "2026-09-03",
            "2026-07-04",
            "2026-06-03"
        ]
    );
}
