//! Transfers: sure ones link on import, guesses wait for the user, and a
//! linked transfer is never spending (build step 5).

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

    fn link_of(&self, text: &str) -> Option<(String, String, String)> {
        self.v
            .main
            .query_row(
                "SELECT l.id, l.kind, l.state FROM transfer_link l JOIN txn t ON t.id = l.out_txn_id \
                 WHERE l.deleted_at IS NULL AND t.text = ?1",
                [text],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok()
    }

    fn txn_id(&self, text: &str) -> String {
        self.v
            .main
            .query_row("SELECT id FROM txn WHERE text = ?1", [text], |r| r.get(0))
            .unwrap()
    }
}

/// SBI sends 5,000 to the second account (sure), pays an SBI card bill (sure),
/// tops up UPI Lite (sure), pays CRED (a guess), and buys tea (spending).
/// Then 10,000 goes out and 9,990 comes in (amounts alone: nothing).
fn transfer_vault() -> (V, String) {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let r = read(
        vec![
            line("2026-12-01", -5_000_00, "IMPS TO SELF", 95_000_00, 0),
            on(HDFC, "2026-12-02", 5_000_00, "IMPS FROM SELF", 5_000_00, 0),
            line(
                "2026-12-03",
                -8_240_00,
                "SBI CARD PAYMENT 7001",
                86_760_00,
                1,
            ),
            line("2026-12-04", -2_000_00, "UPI LITE TOPUP", 84_760_00, 2),
            line("2026-12-05", -1_000_00, "UPI/CRED CLUB/x", 83_760_00, 3),
            line("2026-12-06", -10_00, "TEA", 83_750_00, 4),
            line("2026-12-07", -10_000_00, "NEFT OUT", 73_750_00, 5),
            on(HDFC, "2026-12-07", 9_990_00, "NEFT IN", 14_990_00, 1),
        ],
        73_750_00,
        "2026-12-07",
    );
    v.import(&conn, &r).unwrap();
    (v, conn)
}

#[test]
fn sure_transfers_are_linked_and_not_spending() {
    let (mut v, _) = transfer_vault();
    assert_eq!(v.link_of("IMPS TO SELF").unwrap().1, "own");
    assert_eq!(v.link_of("IMPS TO SELF").unwrap().2, "linked");
    assert_eq!(v.link_of("SBI CARD PAYMENT 7001").unwrap().1, "card_bill");
    assert_eq!(v.link_of("UPI LITE TOPUP").unwrap().1, "upi_lite");
    assert_eq!(v.link_of("UPI/CRED CLUB/x").unwrap().2, "suggested");
    assert!(v.link_of("NEFT OUT").is_none());
    assert!(v.link_of("TEA").is_none());
    // Spending: tea, the guess until the user confirms it, and the NEFT.
    assert_eq!(v.month().expense_minor, 10_00 + 1_000_00 + 10_000_00);
    let o = views::overview(&v.v.main, views::parse_month("2026-12").unwrap()).unwrap();
    assert_eq!(o.transfers_suggested, 1);
    // A linked payment gets the transfer category, so it needs no review.
    let row = views::txn(&v.v.main, &v.txn_id("IMPS FROM SELF"))
        .unwrap()
        .unwrap();
    assert!(!row.transfer.as_ref().unwrap().is_out);
    assert_eq!(row.transfer.unwrap().other.unwrap().amount_minor, -5_000_00);
    v.healthy();
}

#[test]
fn confirm_reject_and_undo() {
    let (mut v, _) = transfer_vault();
    let (cred, _, _) = v.link_of("UPI/CRED CLUB/x").unwrap();
    let (c, _) = v.run("transfer.confirm", json!({ "id": cred })).unwrap();
    assert_eq!(v.month().expense_minor, 10_00 + 10_000_00);
    v.healthy();
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(v.month().expense_minor, 10_00 + 1_000_00 + 10_000_00);

    let (cred, _, _) = v.link_of("UPI/CRED CLUB/x").unwrap();
    v.run("transfer.reject", json!({ "id": cred })).unwrap();
    assert_eq!(v.link_of("UPI/CRED CLUB/x").unwrap().2, "rejected");
    // A new scan does not bring a rejected one back.
    let (_, r) = v.run("transfer.scan", json!({})).unwrap();
    assert_eq!(r["linked"], 0);
    assert_eq!(v.link_of("UPI/CRED CLUB/x").unwrap().2, "rejected");
    v.healthy();
}

#[test]
fn user_links_and_kind_rules() {
    let (mut v, _) = transfer_vault();
    let tea = v.txn_id("TEA");
    // Tea paid to a person is not a card bill by amount rules: one-sided kinds are fine.
    let (c, _) = v
        .run(
            "transfer.link",
            json!({ "out_txn_id": tea, "kind": "card_bill" }),
        )
        .unwrap();
    assert_eq!(v.month().expense_minor, 1_000_00 + 10_000_00);
    v.run("undo", json!({ "target": c })).unwrap();
    assert!(v.link_of("TEA").is_none());

    // Money in cannot be the money out; a pair must be the same amount unless it has a fee.
    let neft_in = v.txn_id("NEFT IN");
    assert!(matches!(
        v.run(
            "transfer.link",
            json!({ "out_txn_id": neft_in, "kind": "own" })
        ),
        Err(CmdError::Rejected(_))
    ));
    let neft_out = v.txn_id("NEFT OUT");
    assert!(matches!(
        v.run(
            "transfer.link",
            json!({ "out_txn_id": neft_out, "in_txn_id": neft_in, "kind": "own" })
        ),
        Err(CmdError::Rejected(_))
    ));
    v.run(
        "transfer.link",
        json!({ "out_txn_id": neft_out, "in_txn_id": neft_in, "kind": "fee_only" }),
    )
    .unwrap();
    // Only the 10 rupee fee is spending now, and a scan keeps the user's link.
    assert_eq!(v.month().expense_minor, 10_00 + 1_000_00 + 10_00);
    let (_, r) = v.run("transfer.scan", json!({ "all": true })).unwrap();
    assert_eq!((&r["linked"], &r["removed"]), (&json!(0), &json!(0)), "{r}");
    assert_eq!(v.link_of("NEFT OUT").unwrap().2, "linked");
    v.healthy();
}

#[test]
fn the_users_category_wins_over_a_transfer() {
    let (mut v, _) = transfer_vault();
    let shopping: String =
        v.v.main
            .query_row("SELECT id FROM category WHERE key = 'shopping'", [], |r| {
                r.get(0)
            })
            .unwrap();
    let card = v.txn_id("SBI CARD PAYMENT 7001");
    let before = v.month().expense_minor;
    let (c, _) = v
        .run(
            "txn.categorise",
            json!({ "id": card, "category_id": shopping }),
        )
        .unwrap();
    assert_eq!(v.link_of("SBI CARD PAYMENT 7001").unwrap().2, "rejected");
    assert_eq!(v.month().expense_minor, before + 8_240_00);
    v.healthy();
    // One undo brings back the category and the link.
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(v.link_of("SBI CARD PAYMENT 7001").unwrap().2, "linked");
    assert_eq!(v.month().expense_minor, before);

    // A category that moves money (here Investments; the Transfers list is
    // archived, as Pennywise 1 has none) confirms a suggestion.
    let own: String =
        v.v.main
            .query_row("SELECT id FROM category WHERE key = 'invest'", [], |r| {
                r.get(0)
            })
            .unwrap();
    let cred = v.txn_id("UPI/CRED CLUB/x");
    v.run("txn.categorise", json!({ "id": cred, "category_id": own }))
        .unwrap();
    assert_eq!(v.link_of("UPI/CRED CLUB/x").unwrap().2, "linked");
    v.healthy();
}

#[test]
fn card_bill_paid_from_the_bank_lines() {
    let (mut v, _) = transfer_vault();
    let (_, r) = v
        .run(
            "account.create",
            json!({ "name": "SBI Card", "kind": "credit_card", "last4": "7001", "opening_date": "2026-11-01",
                    "card": { "statement_day": 28, "due_day": 18 } }),
        )
        .unwrap();
    let card = r["id"].as_str().unwrap().to_string();
    let d = |s: &str| pennywise_core::calendar::Date::parse(s).unwrap();
    let view = |v: &V, day: &str| {
        pennywise_store::card::cards(&v.v.main, d(day))
            .unwrap()
            .remove(0)
    };
    let c = view(&v, "2026-12-11");
    assert_eq!(
        (c.next_closes_on.as_deref(), c.next_due_on.as_deref()),
        (Some("2026-11-28"), Some("2026-12-18"))
    );
    // The bill is ₹10,000; the bank paid ₹8,240 (SBI CARD PAYMENT 7001 on the 3rd).
    v.run(
        "card.statement_set",
        json!({ "account_id": card, "closes_on": "2026-11-28", "due_on": "2026-12-18", "amount_minor": 10_000_00, "min_due_minor": 500_00 }),
    )
    .unwrap();
    let s = view(&v, "2026-12-11").statements.remove(0);
    assert_eq!(
        (s.state.as_str(), s.paid_minor, s.left_minor, s.days_left),
        ("part_paid", 8_240_00, 1_760_00, 7)
    );
    assert_eq!(view(&v, "2026-12-20").statements[0].state, "overdue");
    let (c2, _) = v
        .run("card.mark_paid", json!({ "id": s.id, "paid": true }))
        .unwrap();
    assert_eq!(view(&v, "2026-12-20").statements[0].state, "paid");
    v.run("undo", json!({ "target": c2 })).unwrap();
    assert_eq!(view(&v, "2026-12-20").statements[0].state, "overdue");
    // Not a card: refused.
    let savings: String =
        v.v.main
            .query_row(
                "SELECT id FROM account WHERE kind = 'savings' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert!(v
        .run("card.statement_set", json!({ "account_id": savings, "closes_on": "2026-11-28", "due_on": "2026-12-18", "amount_minor": 1 }))
        .is_err());
}

/// Move a payment's line to a read of its own, as an older version saved it.
fn own_read(v: &V, text: &str) {
    let m = &v.v.main;
    m.execute(
        "INSERT INTO import_run (id, connector_id, started_at, lines, added, matched, held, created_at, updated_at) \
         SELECT 'r-' || ?1, connector_id, started_at, 0, 0, 0, 0, created_at, updated_at FROM import_run LIMIT 1",
        [text],
    )
    .unwrap();
    m.execute(
        "UPDATE observation SET run_id = 'r-' || ?1 WHERE text = ?1",
        [text],
    )
    .unwrap();
}

fn state(v: &V, id: &str) -> String {
    v.v.main
        .query_row("SELECT status FROM txn WHERE id = ?1", [id], |r| r.get(0))
        .unwrap()
}

/// One bank line saved twice: one copy is the transfer, the other sits under
/// "Electricity". The balance proves it; the transfer stays.
#[test]
fn a_copy_of_a_transfer_is_hidden_and_undo_brings_it_back() {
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
                    "2026-11-30",
                    -7_500_00,
                    "WDL TFR UPI/DR/111122223333/SELF",
                    900_00,
                    0,
                ),
                line("2026-11-30", -7_500_00, "CARD BILL ONLINE", 900_00, 1),
                // A real repeat in one read: paid, returned, paid again.
                line("2026-12-01", -100_00, "SHOP A", 800_00, 2),
                line("2026-12-01", 100_00, "SHOP A REV", 900_00, 3),
                line("2026-12-01", -100_00, "SHOP A AGAIN", 800_00, 4),
                on(
                    HDFC,
                    "2026-11-30",
                    7_500_00,
                    "UPI-SELF-111122223333",
                    9_000_00,
                    0,
                ),
            ],
            800_00,
            "2026-12-01",
        ),
    )
    .unwrap();
    own_read(&v, "CARD BILL ONLINE");
    let (good, copy) = (
        v.txn_id("WDL TFR UPI/DR/111122223333/SELF"),
        v.txn_id("CARD BILL ONLINE"),
    );
    let cat: String =
        v.v.main
            .query_row(
                "SELECT id FROM category WHERE name = 'Electricity' AND deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    v.run("txn.categorise", json!({ "id": copy, "category_id": cat }))
        .unwrap();
    let (cmd, r) = v.run("transfer.scan", json!({ "all": true })).unwrap();
    assert_eq!(r["copies"], 1, "{r}");
    assert_eq!(state(&v, &copy), "void");
    assert_ne!(state(&v, &good), "void");
    assert_ne!(state(&v, &v.txn_id("SHOP A")), "void");
    assert_ne!(state(&v, &v.txn_id("SHOP A AGAIN")), "void");
    v.healthy();
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_ne!(state(&v, &copy), "void");
    // With a note on it, the user picks.
    v.run("txn.note", json!({ "id": copy, "note": "mine" }))
        .unwrap();
    let (_, r) = v.run("txn.merge_copies", json!({})).unwrap();
    assert_eq!(
        (r["hidden"].as_i64(), state(&v, &copy) == "void"),
        (Some(1), false)
    );
    v.healthy();
}

/// "Between my accounts" set by hand (or by an import) is not the end of it:
/// the other side is found, also when its bank is read later or long ago.
#[test]
fn a_payment_in_a_transfer_category_finds_its_other_side() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    v.import(
        &conn,
        &read(
            vec![
                line("2026-03-02", 35_000_00, "OLD DEP TFR", 35_000_00, 0),
                line("2026-11-29", 7_298_81, "DEP TFR", 42_298_81, 1),
                line("2026-11-30", 12_00, "OTHER", 42_310_81, 2),
                line("2026-12-05", -10_00, "TEA", 42_300_81, 3),
            ],
            42_300_81,
            "2026-12-05",
        ),
    )
    .unwrap();
    let food: String = v
        .v
        .main
        .query_row(
            "SELECT id FROM category WHERE flow_default = 'expense' AND deleted_at IS NULL LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let own: String =
        v.v.main
            .query_row(
                "SELECT id FROM category WHERE key = 'transfer.own'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    v.v.main
        .execute(
            "UPDATE category SET archived_at = NULL WHERE id = ?1",
            [&own],
        )
        .unwrap();
    for (t, c) in [
        ("OLD DEP TFR", own.as_str()),
        ("DEP TFR", own.as_str()),
        ("OTHER", food.as_str()),
    ] {
        let id = v.txn_id(t);
        v.run("txn.categorise", json!({ "id": id, "category_id": c }))
            .unwrap();
    }
    // Alone: a transfer with one side, made by the pick itself. Once only.
    for t in ["OLD DEP TFR", "DEP TFR"] {
        assert_eq!(v.link_of(t).map(|l| l.2).as_deref(), Some("linked"), "{t}");
    }
    let (_, r) = v.run("transfer.scan", json!({ "all": true })).unwrap();
    assert_eq!(r["linked"], 0, "{r}");
    // The other bank is read: its old payment is far more than 120 days back.
    let (_, r) = v
        .import(
            &conn,
            &read(
                vec![
                    on(HDFC, "2026-03-01", -35_000_00, "IMPS P2A 55", 1_00, 0),
                    on(HDFC, "2026-11-30", -7_298_81, "IMPS P2A 66", 2_00, 1),
                    on(HDFC, "2026-11-30", -12_00, "SNACK", 3_00, 2),
                    line("2026-12-05", -10_00, "TEA", 42_300_81, 0),
                ],
                42_300_81,
                "2026-12-05",
            ),
        )
        .unwrap();
    assert_eq!(r["transfers"]["linked"], 2, "{r}");
    for t in ["IMPS P2A 55", "IMPS P2A 66"] {
        assert_eq!(v.link_of(t).unwrap().2, "linked");
    }
    assert!(v.link_of("SNACK").is_none(), "the user's category wins");
    let links: i64 =
        v.v.main
            .query_row(
                "SELECT count(*) FROM transfer_link WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(links, 2, "the one-sided links were replaced");
    v.healthy();
}

/// The user's real case: one card bill paid twice on one day (two references),
/// the bank side already under "Electricity". Both are transfers, neither is
/// spending, nothing hides one as a "copy", and "not a transfer" holds.
#[test]
fn a_bill_paid_twice_is_two_transfers_whatever_its_category() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let pay = |r: &str| format!("UPI- TRANSFER TO 1 UPI/DR/{r}/Axis Bank/UTIB/billpay.ax/NO R");
    let (p1, p2) = (pay("111111111111"), pay("222222222222"));
    let mut bank = read(
        vec![
            line("2026-12-01", -6_591_00, &p1, 23_000_00, 0),
            line("2026-12-01", -6_591_00, &p2, 16_409_00, 1),
            line("2026-12-02", -10_00, "TEA", 16_399_00, 2),
        ],
        16_399_00,
        "2026-12-02",
    );
    v.import(&conn, &bank).unwrap();
    let elec: String =
        v.v.main
            .query_row(
                "SELECT id FROM category WHERE name = 'Electricity' AND deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    for p in [&p1, &p2] {
        let id = v.txn_id(p);
        v.run("txn.categorise", json!({ "id": id, "category_id": elec }))
            .unwrap();
    }
    assert_eq!(v.month().expense_minor, 2 * 6_591_00 + 10_00);
    // The card is read later.
    let card = |text: &str, ord: i64| ReadLine {
        ext_ref: "icici:card:4999".into(),
        posted_on: "2026-12-01".into(),
        text: text.into(),
        amount_minor: 6_591_00,
        balance_minor: None,
        ordinal: ord,
    };
    bank.accounts.push(ReadAccount {
        ext_ref: "icici:card:4999".into(),
        kind: "credit_card".into(),
        last4: Some("4999".into()),
        name: "ICICI card ••4999".into(),
        network: None,
        quiet: false,
    });
    bank.lines.push(card("BBPS Payment received", 0));
    bank.lines.push(card("BBPS Payment received", 1));
    let (_, r) = v.import(&conn, &bank).unwrap();
    assert_eq!(r["copies"], 0, "{r}");
    assert_eq!(r["transfers"]["linked"], 2, "{r}");
    for p in [&p1, &p2] {
        let (_, kind, st) = v.link_of(p).unwrap();
        assert_eq!((kind.as_str(), st.as_str()), ("card_bill", "linked"));
    }
    assert_eq!(v.month().expense_minor, 10_00, "only the tea");
    let (_, r) = v.run("txn.merge_copies", json!({})).unwrap();
    assert_eq!(r["hidden"], 0, "{r}");
    v.healthy();
    // A scan with nothing new changes nothing.
    let (_, r) = v.run("transfer.scan", json!({ "all": true })).unwrap();
    assert_eq!(
        (&r["linked"], &r["removed"], &r["copies"]),
        (&json!(0), &json!(0), &json!(0))
    );
    // "Not a transfer": the category counts again, also after a new fetch.
    let (link, _, _) = v.link_of(&p1).unwrap();
    v.run("transfer.reject", json!({ "id": link })).unwrap();
    v.import(&conn, &bank).unwrap();
    assert_eq!(v.link_of(&p1).unwrap().2, "rejected");
    assert_eq!(v.month().expense_minor, 6_591_00 + 10_00);
    v.healthy();
}

/// Guesses of an older version go, a reversal nets to zero, and undo works.
#[test]
fn old_guesses_go_and_undo_brings_them_back() {
    let (mut v, conn) = transfer_vault();
    let (out, inn) = (v.txn_id("NEFT OUT"), v.txn_id("NEFT IN"));
    v.v.main
        .execute(
            "INSERT INTO transfer_link (id, out_txn_id, in_txn_id, kind, fee_minor, certainty, state, source, created_at, updated_at) \
             VALUES ('old', ?1, ?2, 'fee_only', 1000, 1, 'suggested', 'auto', '2026-12-08T00:00:00Z', '2026-12-08T00:00:00Z')",
            [&out, &inn],
        )
        .unwrap();
    let (c, r) = v.run("transfer.scan", json!({})).unwrap();
    assert_eq!(r["removed"], 1, "{r}");
    assert!(v.link_of("NEFT OUT").is_none());
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(v.link_of("NEFT OUT").unwrap().0, "old");

    let before = v.month();
    let failed = "UPI-RAVI-R@OK-HDFC0000001-100000000011-X";
    let back = "REV-UPI-501-R@OK-100000000011-X";
    let mut more = read(
        vec![
            on(HDFC, "2026-12-08", -100_00, failed, 14_890_00, 0),
            on(HDFC, "2026-12-08", 100_00, back, 14_990_00, 1),
        ],
        73_750_00,
        "2026-12-08",
    );
    more.balances.clear();
    v.import(&conn, &more).unwrap();
    assert_eq!(v.link_of(failed).unwrap().2, "linked");
    let now = v.month();
    assert_eq!(
        (now.expense_minor, now.income_minor),
        (before.expense_minor, before.income_minor)
    );
    v.healthy();
}

/// A card bill paid through a shopping app, with the card not fetched since.
#[test]
fn a_bill_paid_in_an_app_is_a_card_bill_and_names_the_card() {
    let mut v = vault();
    let (_, c) = v
        .run(
            "account.create",
            json!({ "name": "HDFC Demo Card", "kind": "credit_card", "last4": "2222", "opening_date": "2026-11-01" }),
        )
        .unwrap();
    let card = c["id"].as_str().unwrap().to_string();
    v.run(
        "card.statement_set",
        json!({ "account_id": card, "closes_on": "2026-12-01", "due_on": "2026-12-20", "amount_minor": 4_320_40 }),
    )
    .unwrap();
    let pay = "UPI/DR/123456789012/AMAZON PAY/YESB/demo/a";
    let shop = "UPI/DR/123456789013/AMAZON PAY/YESB/demo/b";
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    v.import(
        &conn,
        &read(
            vec![
                line("2026-12-10", -4_321_00, pay, 50_000_00, 0),
                line("2026-12-11", -650_00, shop, 49_350_00, 0),
            ],
            49_350_00,
            "2026-12-11",
        ),
    )
    .unwrap();
    let l = v.link_of(pay).unwrap();
    assert_eq!((l.1.as_str(), l.2.as_str()), ("card_bill", "linked"));
    assert!(v.link_of(shop).is_none(), "shopping stays shopping");
    let id = v.txn_id(pay);
    let w = pennywise_store::transfer::went(&v.v.main).unwrap();
    assert_eq!(
        (w[&id].bank.as_deref(), w[&id].last4.as_deref()),
        (Some("hdfc"), Some("2222"))
    );
    let today = pennywise_core::calendar::Date::parse("2026-12-12").unwrap();
    let bill = &pennywise_store::card::cards(&v.v.main, today).unwrap()[0].statements[0];
    assert_eq!((bill.state.as_str(), bill.payments.len()), ("paid", 1));
    // The card has not shown it: it is off what the card owes, and does not come back as the next bill.
    let owes = |v: &mut V, opening: i64| {
        let m = &v.v.main;
        m.execute(
            "UPDATE account SET opening_minor = ?1 WHERE kind = 'credit_card'",
            [opening],
        )
        .unwrap();
        m.execute("DELETE FROM d_balance WHERE account_id IN (SELECT id FROM account WHERE kind = 'credit_card')", []).unwrap();
        let c = pennywise_store::card::cards(m, today).unwrap().remove(0);
        (c.parts.owed_minor, c.parts.left_minor, c.parts.cycle_minor)
    };
    assert_eq!(
        owes(&mut v, -4_320_40),
        (0, 0, 0),
        "rounded up: nothing is left"
    );
    assert_eq!(owes(&mut v, -432_132), (32, 0, 32), "only what is new");
    assert_eq!(owes(&mut v, -932_100), (500_000, 0, 500_000));
    owes(&mut v, 0);
    v.v.main
        .execute(
            "UPDATE account SET opening_minor = 0 WHERE kind = 'credit_card'",
            [],
        )
        .unwrap();
    // By hand, with the card; then the card's own side comes and joins it.
    let mark = json!({ "out_txn_id": v.txn_id(shop), "kind": "card_bill", "card_id": card });
    let (cmd, _) = v.run("transfer.link", mark).unwrap();
    let w = pennywise_store::transfer::went(&v.v.main).unwrap();
    assert_eq!(
        w[&v.txn_id(shop)].account_id.as_deref(),
        Some(card.as_str())
    );
    assert_eq!(v.month().expense_minor, 0);
    v.run("transfer.scan", json!({ "all": true })).unwrap();
    assert_eq!(
        v.link_of(shop).unwrap().1,
        "card_bill",
        "the user's word stays"
    );
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert!(v.link_of(shop).is_none());
    // The user's note says it too, and one undo takes both back.
    let (cmd, _) = v
        .run(
            "txn.note",
            json!({ "id": v.txn_id(shop), "note": "HDFC card bill" }),
        )
        .unwrap();
    assert_eq!(v.link_of(shop).unwrap().1, "card_bill");
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert!(v.link_of(shop).is_none());
    v.healthy();
}

/// "It is a transfer" on money that came in, from an account not in the app yet:
/// no income at once, undo gives the income back, and the other side links later.
#[test]
fn money_in_marked_as_a_transfer_waits_for_its_other_side() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    v.import(
        &conn,
        &read(
            vec![line(
                "2026-12-02",
                5_000_00,
                "BY TRANSFER NEFT",
                5_000_00,
                0,
            )],
            5_000_00,
            "2026-12-05",
        ),
    )
    .unwrap();
    let own: String =
        v.v.main
            .query_row(
                "SELECT id FROM category WHERE key = 'transfer.own'",
                [],
                |r| r.get(0),
            )
            .unwrap();
    let id = v.txn_id("BY TRANSFER NEFT");
    let flow = |v: &V| -> Option<String> {
        v.v.main
            .query_row("SELECT flow FROM d_txn WHERE txn_id = ?1", [&id], |r| {
                r.get(0)
            })
            .unwrap()
    };
    let (cmd, _) = v
        .run("txn.categorise", json!({ "id": id, "category_id": own }))
        .unwrap();
    assert_eq!(
        v.link_of("BY TRANSFER NEFT").map(|l| l.2),
        Some("linked".into())
    );
    assert_eq!(flow(&v).as_deref(), Some("transfer"));
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert!(
        v.link_of("BY TRANSFER NEFT").is_none(),
        "undo takes the transfer away"
    );
    assert_ne!(flow(&v).as_deref(), Some("transfer"));
    v.run("txn.categorise", json!({ "id": id, "category_id": own }))
        .unwrap();
    // The other bank comes: one transfer with both sides.
    v.import(
        &conn,
        &read(
            vec![
                on(HDFC, "2026-12-02", -5_000_00, "NEFT TO SELF", 1_00, 0),
                line("2026-12-02", 5_000_00, "BY TRANSFER NEFT", 5_000_00, 0),
            ],
            5_000_00,
            "2026-12-05",
        ),
    )
    .unwrap();
    let pair: (i64, Option<String>) = v
        .v
        .main
        .query_row(
            "SELECT count(*), max(in_txn_id) FROM transfer_link WHERE deleted_at IS NULL AND state = 'linked'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(pair, (1, Some(id.clone())));
    v.healthy();
}
