//! Refunds (suggested, confirmed, partial, waiting) and duplicate flags
//! (build step 6).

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

fn refund_of(v: &V, text: &str) -> Option<(String, String)> {
    v.v.main
        .query_row(
            "SELECT f.id, f.state FROM refund_link f JOIN txn t ON t.id = f.refund_txn_id \
             WHERE f.deleted_at IS NULL AND t.text = ?1",
            [text],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok()
}

/// A 1,899 Amazon order and a 1,000 Myntra order; later a full Amazon refund
/// and two 600 Myntra refunds (only one fits).
fn refund_vault() -> (V, String) {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    v.import(
        &conn,
        &read(
            vec![
                line("2026-12-01", -1_899_00, "UPI/AMAZON PAY/x", 98_101_00, 0),
                line("2026-12-02", -1_000_00, "MYNTRA ORDER", 97_101_00, 1),
                line(
                    "2026-12-05",
                    1_899_00,
                    "UPI REFUND AMAZON PAY",
                    99_000_00,
                    2,
                ),
                line("2026-12-06", 600_00, "MYNTRA REFUND", 99_600_00, 3),
                line("2026-12-07", 600_00, "MYNTRA REFUND 2", 100_200_00, 4),
            ],
            100_200_00,
            "2026-12-07",
        ),
    )
    .unwrap();
    (v, conn)
}

#[test]
fn refunds_are_suggested_then_reduce_the_purchase() {
    let (mut v, _) = refund_vault();
    assert_eq!(
        refund_of(&v, "UPI REFUND AMAZON PAY").unwrap().1,
        "suggested"
    );
    assert_eq!(refund_of(&v, "MYNTRA REFUND").unwrap().1, "suggested");
    // The second 600 would refund more than the 1,000 purchase: not suggested.
    assert!(refund_of(&v, "MYNTRA REFUND 2").is_none());
    let o = views::overview(&v.v.main, views::parse_month("2026-12").unwrap()).unwrap();
    assert_eq!(o.refunds_suggested, 2);

    // Categorise the purchase, confirm the refund: it is a refund of shopping, not income.
    let shopping = cat(&v, "shopping");
    let amazon = v.txn_id("UPI/AMAZON PAY/x");
    v.run(
        "txn.categorise",
        json!({ "id": amazon, "category_id": shopping }),
    )
    .unwrap();
    let (id, _) = refund_of(&v, "UPI REFUND AMAZON PAY").unwrap();
    let (c, _) = v.run("refund.confirm", json!({ "id": id })).unwrap();
    let m = v.month();
    assert_eq!(m.income_minor, 0);
    assert_eq!(m.expense_minor, 1_000_00); // Myntra only: Amazon was refunded in full
    let d = views::txn(&v.v.main, &amazon).unwrap().unwrap();
    assert_eq!(d.refund.refunded, "full");
    let r = views::txn(&v.v.main, &v.txn_id("UPI REFUND AMAZON PAY"))
        .unwrap()
        .unwrap();
    assert_eq!(r.lines[0].category_id.as_deref(), Some(shopping.as_str()));
    v.healthy();

    // The purchase's category moves the refund with it.
    let groceries = cat(&v, "groceries");
    v.run(
        "txn.categorise",
        json!({ "id": amazon, "category_id": groceries }),
    )
    .unwrap();
    let r = views::txn(&v.v.main, &v.txn_id("UPI REFUND AMAZON PAY"))
        .unwrap()
        .unwrap();
    assert_eq!(r.lines[0].category_id.as_deref(), Some(groceries.as_str()));
    v.healthy();

    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(
        refund_of(&v, "UPI REFUND AMAZON PAY").unwrap().1,
        "suggested"
    );
    v.healthy();
}

#[test]
fn partial_refund_limit_and_waiting_mark() {
    let (mut v, _) = refund_vault();
    let myntra = v.txn_id("MYNTRA ORDER");
    // Waiting for a refund, then the refund comes and closes the mark.
    v.run("refund.expect", json!({ "purchase_txn_id": myntra }))
        .unwrap();
    assert!(matches!(
        v.run("refund.expect", json!({ "purchase_txn_id": myntra })),
        Err(CmdError::Rejected(_))
    ));
    let (id, _) = refund_of(&v, "MYNTRA REFUND").unwrap();
    v.run("refund.confirm", json!({ "id": id })).unwrap();
    let d = views::txn(&v.v.main, &myntra).unwrap().unwrap();
    assert_eq!(d.refund.refunded, "partial");
    assert_eq!(d.refund.refunded_minor, 600_00);
    assert!(d.refund.refunds.iter().all(|r| r.state != "pending"));
    // 600 + 600 is more than the 1,000 purchase.
    let second = v.txn_id("MYNTRA REFUND 2");
    assert!(matches!(
        v.run(
            "refund.link",
            json!({ "refund_txn_id": second, "purchase_txn_id": myntra })
        ),
        Err(CmdError::Rejected(_))
    ));
    // Rejecting a suggestion keeps it from coming back.
    let (amz, _) = refund_of(&v, "UPI REFUND AMAZON PAY").unwrap();
    v.run("refund.reject", json!({ "id": amz })).unwrap();
    v.run("refund.scan", json!({})).unwrap();
    assert_eq!(
        refund_of(&v, "UPI REFUND AMAZON PAY").unwrap().1,
        "rejected"
    );
    let amz_in = v.txn_id("UPI REFUND AMAZON PAY");
    let row = views::txns(&v.v.main, &Default::default())
        .unwrap()
        .into_iter()
        .find(|t| t.id == amz_in)
        .unwrap();
    assert_eq!(row.refund.as_deref(), Some("rejected"));
    // "Find it by itself again": the mark goes and the next scan suggests it.
    v.run("refund.restore", json!({ "id": amz_in })).unwrap();
    assert!(matches!(
        v.run("refund.restore", json!({ "id": amz_in })),
        Err(CmdError::Rejected(_))
    ));
    v.run("refund.scan", json!({})).unwrap();
    assert_eq!(
        refund_of(&v, "UPI REFUND AMAZON PAY").unwrap().1,
        "suggested"
    );
    v.healthy();
}

/// The same tea line saved twice with the same balance after it: a copy.
fn dup_vault() -> (V, String, String, String) {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    v.import(
        &conn,
        &read(
            vec![line("2026-12-02", -10_00, "TEA", 990_00, 0)],
            990_00,
            "2026-12-02",
        ),
    )
    .unwrap();
    let first = v.txn_id("TEA");
    // A copy of the same bank line, as an older reader could have saved it.
    v.v.main
        .execute_batch(&format!(
            "INSERT INTO txn (id, account_id, booked_on, amount_minor, status, text, origin, created_at, updated_at) \
             SELECT 'copy', account_id, '2026-12-03', amount_minor, 'settled', text, 'import', created_at, updated_at \
             FROM txn WHERE id = '{first}'; \
             INSERT INTO observation (id, run_id, account_id, posted_on, amount_minor, text, balance_minor, ordinal, \
             txn_id, created_at, updated_at) SELECT 'obs-copy', run_id, account_id, '2026-12-03', amount_minor, text, \
             balance_minor, 9, 'copy', created_at, updated_at FROM observation WHERE txn_id = '{first}';"
        ))
        .unwrap();
    let tx = v.v.main.transaction().unwrap();
    pennywise_store::derive::rebuild_all(&tx).unwrap();
    tx.commit().unwrap();
    (v, conn, first, "copy".to_string())
}

#[test]
fn duplicates_flag_and_not_duplicate() {
    let (mut v, _, first, copy) = dup_vault();
    assert_eq!(
        views::txn(&v.v.main, &first)
            .unwrap()
            .unwrap()
            .refund
            .copies,
        vec![copy.clone()]
    );
    let o = views::overview(&v.v.main, views::parse_month("2026-12").unwrap()).unwrap();
    assert_eq!(o.duplicates, 2);
    let (c, _) = v.run("txn.not_duplicate", json!({ "id": first })).unwrap();
    let o = views::overview(&v.v.main, views::parse_month("2026-12").unwrap()).unwrap();
    assert_eq!(o.duplicates, 0);
    v.run("undo", json!({ "target": c })).unwrap();
    let o = views::overview(&v.v.main, views::parse_month("2026-12").unwrap()).unwrap();
    assert_eq!(o.duplicates, 2);
}

#[test]
fn hiding_a_copy_survives_a_new_read() {
    let (mut v, conn, first, copy) = dup_vault();
    v.run("txn.hide_duplicate", json!({ "id": copy })).unwrap();
    // A payment with no look-alike cannot be hidden.
    assert!(matches!(
        v.run("txn.hide_duplicate", json!({ "id": first })),
        Err(CmdError::Rejected(_))
    ));
    let n = |v: &V| -> i64 {
        v.v.main
            .query_row("SELECT count(*) FROM txn WHERE status <> 'void'", [], |r| {
                r.get(0)
            })
            .unwrap()
    };
    assert_eq!(n(&v), 1);
    // The bank shows the tea again: it matches the payment that is left.
    let (_, r) = v
        .import(
            &conn,
            &read(
                vec![line("2026-12-02", -10_00, "TEA", 990_00, 0)],
                990_00,
                "2026-12-02",
            ),
        )
        .unwrap();
    assert_eq!(
        (r["added"].as_i64(), r["held"].as_i64()),
        (Some(0), Some(0))
    );
    assert_eq!(n(&v), 1);
    assert_eq!(v.month().expense_minor, 10_00);
}

/// The user brings a hidden copy back: it is a payment of its own from then on, also for the next read.
#[test]
fn a_copy_brought_back_is_not_hidden_again() {
    let (mut v, conn, _, copy) = dup_vault();
    v.run("txn.hide_duplicate", json!({ "id": copy })).unwrap();
    v.run("txn.restore", json!({ "id": copy })).unwrap();
    v.import(
        &conn,
        &read(
            vec![line("2026-12-02", -10_00, "TEA", 990_00, 0)],
            990_00,
            "2026-12-02",
        ),
    )
    .unwrap();
    let status: String =
        v.v.main
            .query_row("SELECT status FROM txn WHERE id = ?1", [&copy], |r| {
                r.get(0)
            })
            .unwrap();
    assert_eq!(status, "settled");
}

/// Money back goes to the category that the user's rule gave the purchase, not to one of its own.
#[test]
fn money_back_follows_the_rule_of_its_purchase() {
    let (mut v, _) = refund_vault();
    let (groceries, shopping) = (cat(&v, "groceries"), cat(&v, "shopping"));
    for (name, way, c) in [("out", "out", &groceries), ("in", "in", &shopping)] {
        v.run(
            "rule.add",
            json!({ "name": name, "cond": { "direction": way }, "act": { "category_id": c } }),
        )
        .unwrap();
    }
    let (id, _) = refund_of(&v, "UPI REFUND AMAZON PAY").unwrap();
    v.run("refund.confirm", json!({ "id": id })).unwrap();
    for t in ["UPI/AMAZON PAY/x", "UPI REFUND AMAZON PAY"] {
        let r = views::txn(&v.v.main, &v.txn_id(t)).unwrap().unwrap();
        assert_eq!(
            r.lines[0].category_id.as_deref(),
            Some(groceries.as_str()),
            "{t}"
        );
    }
    v.healthy();
}

fn petrol_vault(lines: Vec<ReadLine>) -> (V, String) {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let end = lines.last().unwrap().balance_minor.unwrap();
    v.import(&conn, &read(lines, end, "2026-12-20")).unwrap();
    (v, conn)
}

/// The card's 1% on petrol comes back as a line of its own. The import puts it in the
/// petrol payment: no income, and the petrol counts what it cost in the end.
#[test]
fn a_petrol_return_goes_into_its_payment() {
    let lines = || {
        vec![
            line("2026-12-01", -505_90, "HP PETROL PUMP", 99_494_10, 0),
            line("2026-12-02", -40_00, "TEA STALL", 99_454_10, 1),
            line("2026-12-09", 5_00, "PETRO SURCHARGE WAIVER", 99_459_10, 2),
        ]
    };
    let (mut v, conn) = petrol_vault(lines());
    let (id, state) = refund_of(&v, "PETRO SURCHARGE WAIVER").unwrap();
    assert_eq!(state, "linked");
    let m = v.month();
    assert_eq!((m.income_minor, m.expense_minor), (0, 540_90));
    let row = views::txns(&v.v.main, &views::TxnFilter::default())
        .unwrap()
        .into_iter()
        .find(|r| r.text == "PETRO SURCHARGE WAIVER")
        .unwrap();
    assert_eq!(row.refund_of, Some(v.txn_id("HP PETROL PUMP")));
    v.healthy();
    // "Not for this payment" stays, also after the next fetch.
    v.run("refund.reject", json!({ "id": id })).unwrap();
    v.import(&conn, &read(lines(), 99_459_10, "2026-12-20"))
        .unwrap();
    v.run("refund.scan", json!({})).unwrap();
    assert_eq!(
        refund_of(&v, "PETRO SURCHARGE WAIVER").unwrap().1,
        "rejected"
    );
    assert!(v.run("refund.fuel", json!({})).is_err());
    v.healthy();
}

/// "Use it for all from this payee" on money back whose purchase has no category yet: the
/// pick must stay on the row, or it waits for review again.
#[test]
fn a_category_picked_for_money_back_stays() {
    let back = "PETRO SURCHARGE WAIVER";
    let lines = || {
        vec![
            line("2026-12-01", -505_90, "HP PETROL PUMP", 99_494_10, 0),
            line("2026-12-09", 5_00, back, 99_499_10, 1),
        ]
    };
    let (mut v, conn) = petrol_vault(lines());
    assert_eq!(refund_of(&v, back).unwrap().1, "linked");
    // The purchase has no category of its own.
    let pump = v.txn_id("HP PETROL PUMP");
    v.run("txn.categorise", json!({ "id": pump, "category_id": null }))
        .unwrap();
    let id = v.txn_id(back);
    let shown = |v: &V| -> Option<String> {
        v.v.main
            .query_row(
                "SELECT category_id FROM d_txn WHERE txn_id = ?1 AND line_no = 0",
                [&id],
                |r| r.get(0),
            )
            .unwrap()
    };
    let c: String =
        v.v.main
            .query_row(
                "SELECT id FROM category WHERE flow_default IN ('refund', 'reimbursement') LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
    v.run("payee.teach", json!({ "txn_id": id, "category_id": c }))
        .unwrap();
    assert_eq!(shown(&v).as_ref(), Some(&c));
    v.import(&conn, &read(lines(), 99_499_10, "2026-12-20"))
        .unwrap();
    v.run("refund.scan", json!({})).unwrap();
    assert_eq!(shown(&v).as_ref(), Some(&c), "also after a fetch");
    assert_eq!(refund_of(&v, back).unwrap().1, "linked", "still money back");
    v.healthy();
}

/// A return that the user gave a category waits for the button. One undo takes the
/// match back, and no later scan does it again.
#[test]
fn old_petrol_returns_wait_for_the_user() {
    let back = "Fuel Cashback Rebates";
    let open = |v: &V| {
        pennywise_store::refund::fuel_returns(&v.v.main, "", true)
            .unwrap()
            .len()
    };
    for sorted in [true, false] {
        // The return is here first: its payment comes with a later fetch.
        let (mut v, conn) = petrol_vault(vec![line("2026-12-09", 5_00, back, 100_005_00, 0)]);
        assert!(refund_of(&v, back).is_none());
        let id = v.txn_id(back);
        if sorted {
            let c = cat(&v, "shopping");
            v.run("txn.categorise", json!({ "id": id, "category_id": c }))
                .unwrap();
        }
        let pump = vec![line("2026-12-01", -505_00, "HP PETROL PUMP", 99_500_00, 0)];
        v.import(&conn, &read(pump, 99_500_00, "2026-12-20"))
            .unwrap();
        let mine = |v: &V| -> Option<String> {
            v.v.main
                .query_row(
                    "SELECT category_id FROM txn_user WHERE txn_id = ?1",
                    [&id],
                    |r| r.get(0),
                )
                .unwrap_or(None)
        };
        assert_eq!(refund_of(&v, back).is_none(), sorted);
        if !sorted {
            continue;
        }
        assert_eq!(open(&v), 1);
        let (c, r) = v.run("refund.fuel", json!({})).unwrap();
        assert_eq!(r["linked"], json!(1));
        assert_eq!(refund_of(&v, back).unwrap().1, "linked");
        assert_eq!((mine(&v), open(&v)), (None, 0));
        v.healthy();
        v.run("undo", json!({ "target": c })).unwrap();
        assert!(mine(&v).is_some() && refund_of(&v, back).is_none());
        // Even with no category of its own again.
        v.run("txn.categorise", json!({ "id": id, "category_id": null }))
            .unwrap();
        v.run("refund.scan", json!({})).unwrap();
        assert!(refund_of(&v, back).is_none());
        assert_eq!(open(&v), 1);
        v.healthy();
    }
}

#[test]
fn one_payment_gets_two_returns() {
    let mut lines = vec![
        line("2026-12-01", -505_00, "HP PETROL PUMP", 99_495_00, 0),
        line("2026-12-02", -505_90, "HP PETROL PUMP", 98_989_10, 1),
        line("2026-12-09", 5_00, "PETRO SURCHARGE WAIVER", 98_994_10, 2),
    ];
    let (mut v, conn) = petrol_vault(lines.clone());
    lines.push(line(
        "2026-12-10",
        5_00,
        "FUEL SURCHARGE WAIVER",
        98_999_10,
        3,
    ));
    v.import(&conn, &read(lines, 98_999_10, "2026-12-20"))
        .unwrap();
    for t in ["PETRO SURCHARGE WAIVER", "FUEL SURCHARGE WAIVER"] {
        let (id, state) = refund_of(&v, t).unwrap();
        if state == "suggested" {
            v.run("refund.confirm", json!({ "id": id })).unwrap();
        }
    }
    let n: i64 = v.v.main.query_row("SELECT max(n) FROM (SELECT count(*) n FROM refund_link WHERE deleted_at IS NULL AND state = 'linked' GROUP BY purchase_txn_id)", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "one petrol payment has two returns");
}
