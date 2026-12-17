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
/// Then 10,000 goes out and 9,990 comes in (a fee transfer, a guess).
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
    assert_eq!(v.link_of("NEFT OUT").unwrap().1, "fee_only");
    assert_eq!(v.link_of("NEFT OUT").unwrap().2, "suggested");
    assert!(v.link_of("TEA").is_none());
    // Spending: tea, plus the two guesses until the user confirms them.
    assert_eq!(v.month().expense_minor, 10_00 + 1_000_00 + 10_000_00);
    assert_eq!(v.month().income_minor, 0);
    let o = views::overview(&v.v.main, views::parse_month("2026-12").unwrap()).unwrap();
    assert_eq!(o.transfers_suggested, 2);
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
    let (fee_id, _, _) = v.link_of("NEFT OUT").unwrap();
    let (c, _) = v.run("transfer.confirm", json!({ "id": fee_id })).unwrap();
    // Only the 10 rupee fee is spending now.
    assert_eq!(v.month().expense_minor, 10_00 + 1_000_00 + 10_00);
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
    let (fee_id, _, _) = v.link_of("NEFT OUT").unwrap();
    v.run(
        "transfer.set_kind",
        json!({ "id": fee_id, "kind": "fee_only" }),
    )
    .unwrap();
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
    let neft = v.txn_id("NEFT OUT");
    v.run("txn.categorise", json!({ "id": neft, "category_id": own }))
        .unwrap();
    assert_eq!(v.link_of("NEFT OUT").unwrap().2, "linked");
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
