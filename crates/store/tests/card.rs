//! What a card owes: the bank's own figure is shown, whatever the payments add
//! up to, and a difference is told. All data is made up.

#![allow(clippy::inconsistent_digit_grouping)] // amounts are written as rupees_paise

use pennywise_core::calendar::Date;
use pennywise_core::card::BankFigures;
use pennywise_crypto::Dek;
use pennywise_store::bank::{self, Read, ReadAccount, ReadBalance, ReadLine};
use pennywise_store::card::{self, CardView, ReadCard};
use pennywise_store::cmd::{self, Command};
use pennywise_store::command::{CmdError, CmdMeta};
use pennywise_store::vault::Vault;
use pennywise_store::{check, ledger, views, wealth};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

static N: AtomicU64 = AtomicU64::new(0);

const ONE: &str = "hdfc:card:9001";
const TWO: &str = "hdfc:card:9002";

struct V {
    _dir: tempfile::TempDir,
    v: Vault,
    conn: String,
}

type Lines<'a> = &'a [(&'a str, i64, &'a str)];

/// One card in a read: its lines and its page.
struct Card<'a> {
    ext_ref: &'a str,
    lines: Lines<'a>,
    /// What the page says is owed.
    owed: i64,
    page: Option<ReadCard>,
}

/// A page like HDFC's, closing on the 12th.
fn page(ext_ref: &str, owed: i64, unsettled: i64, purchases: i64, bill: i64) -> Option<ReadCard> {
    Some(ReadCard {
        ext_ref: ext_ref.into(),
        figures: BankFigures {
            outstanding: Some(owed),
            unsettled: Some(unsettled),
            purchases: Some(purchases),
            credits: None,
            statement: Some(bill),
            limit: Some(1_00_000_00),
            available: Some(60_000_00),
            ..Default::default()
        },
        statement_day: Some(12),
        closes_on: Some("2026-12-12".into()),
        due_on: Some("2027-01-01".into()),
        ..Default::default()
    })
}

fn one(lines: Lines<'_>, owed: i64, unsettled: i64) -> Card<'_> {
    Card {
        ext_ref: ONE,
        lines,
        owed,
        page: page(ONE, owed, unsettled, 0, 0),
    }
}

/// The same read as an older version saved it: no page figures.
fn old(lines: Lines<'_>, owed: i64) -> Card<'_> {
    Card {
        ext_ref: ONE,
        lines,
        owed,
        page: None,
    }
}

fn vault(bank: &str) -> V {
    let dir = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::now_v7().to_string();
    let mut v = Vault::create(dir.path(), &id, &Dek::generate().unwrap()).unwrap();
    ledger::seed(&mut v.main).unwrap();
    let mut v = V {
        _dir: dir,
        v,
        conn: String::new(),
    };
    v.conn = v.run("bank.add", json!({ "bank": bank })).unwrap().1["id"]
        .as_str()
        .unwrap()
        .to_string();
    v
}

impl V {
    fn run(&mut self, name: &str, args: Value) -> Result<(String, Value), CmdError> {
        let id = format!("k{}", N.fetch_add(1, Ordering::SeqCst));
        let c = Command::parse(name, &args).map_err(CmdError::Rejected)?;
        let meta = CmdMeta {
            cmd_id: &id,
            name,
            args: &args,
            client: "test",
        };
        cmd::run(&mut self.v.main, &meta, c).map(|o| (id, o.result))
    }

    /// One fetch on `day`.
    fn fetch(&mut self, day: &str, cards: &[Card]) -> (String, Value) {
        let read = Read {
            accounts: cards
                .iter()
                .map(|c| ReadAccount {
                    ext_ref: c.ext_ref.into(),
                    kind: "credit_card".into(),
                    last4: Some(c.ext_ref[c.ext_ref.len() - 4..].into()),
                    name: format!("Card {}", c.ext_ref),
                    network: None,
                    quiet: true,
                })
                .collect(),
            lines: cards
                .iter()
                .flat_map(|c| {
                    c.lines.iter().enumerate().map(|(i, (d, a, t))| ReadLine {
                        ext_ref: c.ext_ref.into(),
                        posted_on: (*d).into(),
                        text: (*t).into(),
                        amount_minor: *a,
                        balance_minor: None,
                        ordinal: i as i64,
                    })
                })
                .collect(),
            balances: cards
                .iter()
                .map(|c| ReadBalance {
                    ext_ref: c.ext_ref.into(),
                    as_of: day.into(),
                    amount_minor: -c.owed,
                })
                .collect(),
            cards: cards.iter().filter_map(|c| c.page.clone()).collect(),
            notes: vec![],
        };
        let id = format!("k{}", N.fetch_add(1, Ordering::SeqCst));
        let conn = self.conn.clone();
        let meta = CmdMeta {
            cmd_id: &id,
            name: "import.commit",
            args: &json!({ "connector_id": conn }),
            client: "fetcher",
        };
        let at = format!("{day}T10:00:00Z");
        let o = bank::commit(&mut self.v.main, &meta, &conn, &at, &read).unwrap();
        assert_eq!(check::ledger(&self.v.main).unwrap(), Vec::<String>::new());
        assert_eq!(
            check::derived(&mut self.v.main).unwrap(),
            Vec::<String>::new()
        );
        (id, o.result)
    }

    fn cards(&self, today: &str) -> Vec<CardView> {
        card::cards(&self.v.main, Date::parse(today).unwrap()).unwrap()
    }

    /// (owed as the card view, the accounts view and net worth say it, the difference).
    fn first(&self, today: &str) -> (i64, Option<i64>) {
        let c = self.cards(today).remove(0);
        let a = views::accounts(&self.v.main).unwrap();
        let a = a.iter().find(|a| a.id == c.account_id).unwrap();
        let w = wealth::net_worth(&self.v.main, 0).unwrap();
        let w = w.lines.iter().find(|l| l.id == c.account_id).unwrap();
        assert_eq!(-a.balance_minor, c.parts.owed_minor, "accounts");
        assert_eq!(-w.value_minor, c.parts.owed_minor, "net worth");
        (c.parts.owed_minor, c.difference.map(|d| d.more_minor))
    }
}

/// The case that was wrong: spends the bank had not settled at the first fetch
/// were in the opening balance, and came again as payments when they settled.
#[test]
fn a_spend_that_settles_after_the_first_fetch_is_counted_once() {
    let mut v = vault("hdfc");
    let first: Lines = &[
        ("2026-12-01", -500_00, "BOOKS"),
        ("2026-12-03", -200_00, "TEA"),
    ];
    v.fetch("2026-12-05", &[one(first, 1000_00, 300_00)]);
    assert_eq!(
        v.first("2026-12-05"),
        (1000_00, None),
        "300 is not settled: no difference"
    );
    // The 300 settles under its own older day; 80 more is not settled yet.
    let second: Lines = &[
        ("2026-12-01", -500_00, "BOOKS"),
        ("2026-12-03", -200_00, "TEA"),
        ("2026-12-04", -300_00, "SHOES"),
    ];
    let (_, r) = v.fetch("2026-12-08", &[one(second, 1080_00, 80_00)]);
    assert_eq!(
        (r["added"].as_i64(), r["matched"].as_i64()),
        (Some(1), Some(2))
    );
    assert_eq!(v.first("2026-12-08"), (1080_00, None));
    // The same read again changes nothing.
    let (_, r) = v.fetch("2026-12-08", &[one(second, 1080_00, 80_00)]);
    assert_eq!(r["added"], 0);
    assert_eq!(v.first("2026-12-08"), (1080_00, None));
}

/// A vault an older version filled: right at once, and its opening is put
/// right by the next fetch.
#[test]
fn a_card_saved_wrong_by_an_older_version_becomes_right() {
    let mut v = vault("hdfc");
    v.fetch(
        "2026-12-05",
        &[old(&[("2026-12-01", -700_00, "BOOKS")], 1000_00)],
    );
    let late: Lines = &[
        ("2026-12-01", -700_00, "BOOKS"),
        ("2026-12-04", -300_00, "SHOES"),
    ];
    v.fetch("2026-12-08", &[old(late, 1080_00)]);
    let a = &views::accounts(&v.v.main).unwrap()[0];
    let ledger = a.opening_minor - 1000_00;
    assert_eq!(
        ledger, -1300_00,
        "the old figure: 300 twice, and 80 not there"
    );
    assert_eq!(
        v.first("2026-12-08"),
        (1080_00, None),
        "right with no new fetch"
    );

    v.fetch("2026-12-09", &[one(late, 1080_00, 80_00)]);
    assert_eq!(v.first("2026-12-09"), (1080_00, None));
    assert_eq!(
        views::accounts(&v.v.main).unwrap()[0].opening_minor,
        0,
        "the 300 left the opening"
    );
    // It happens once: a payment lost later stays visible.
    v.fetch("2026-12-10", &[one(late, 1130_00, 0)]);
    assert_eq!(v.first("2026-12-10"), (1130_00, Some(130_00)));
}

#[test]
fn a_late_payment_and_a_refund() {
    let mut v = vault("hdfc");
    let spend = ("2026-12-01", -900_00, "FRIDGE PART");
    v.fetch("2026-12-05", &[one(&[spend], 900_00, 0)]);
    // A payment to the card in process: off the total already, no line yet.
    v.fetch("2026-12-06", &[one(&[spend], 400_00, -500_00)]);
    assert_eq!(v.first("2026-12-06"), (400_00, None));
    let paid = ("2026-12-06", 500_00, "CREDIT CARD PAYMENT");
    let back = ("2026-12-07", 100_00, "REFUND FRIDGE PART");
    v.fetch("2026-12-08", &[one(&[spend, paid, back], 300_00, 0)]);
    assert_eq!(v.first("2026-12-08"), (300_00, None));
    // More paid than owed: the card holds money.
    let more = ("2026-12-09", 350_00, "CREDIT CARD PAYMENT");
    v.fetch("2026-12-10", &[one(&[spend, paid, back, more], -50_00, 0)]);
    assert_eq!(v.first("2026-12-10"), (-50_00, None));
}

#[test]
fn an_older_fetch_never_replaces_a_newer_one() {
    let mut v = vault("hdfc");
    let spend = ("2026-12-01", -900_00, "LAMP");
    v.fetch("2026-12-05", &[one(&[spend], 900_00, 0)]);
    v.fetch(
        "2026-12-09",
        &[one(&[spend, ("2026-12-08", -50_00, "BULB")], 950_00, 0)],
    );
    v.fetch("2026-12-07", &[one(&[spend], 900_00, 0)]);
    assert_eq!(v.first("2026-12-09"), (950_00, None));
    assert_eq!(
        v.cards("2026-12-09")[0].bank.as_ref().unwrap().as_of,
        "2026-12-09"
    );
}

#[test]
fn a_difference_is_told_with_its_first_day_and_can_be_accepted() {
    let mut v = vault("hdfc");
    let spend = ("2026-12-01", -900_00, "LAMP");
    v.fetch("2026-12-05", &[one(&[spend], 900_00, 0)]);
    v.fetch("2026-12-07", &[one(&[spend], 1000_00, 40_00)]);
    v.fetch("2026-12-09", &[one(&[spend], 1000_00, 0)]);
    assert_eq!(
        v.first("2026-12-09"),
        (1000_00, Some(100_00)),
        "the bank's figure is shown"
    );
    let d = v.cards("2026-12-09").remove(0).difference.unwrap();
    assert_eq!(
        (d.since.as_str(), d.can_be_unsettled),
        ("2026-12-07", false)
    );
    // The user takes the bank's figure; undo brings the difference back.
    let id = views::accounts(&v.v.main).unwrap()[0].id.clone();
    let (cmd_id, _) = v
        .run("card.accept_bank", json!({ "account_id": id }))
        .unwrap();
    assert_eq!(v.first("2026-12-09"), (1000_00, None));
    assert!(
        v.run("card.accept_bank", json!({ "account_id": id }))
            .is_err()
    );
    v.run("undo", json!({ "target": cmd_id })).unwrap();
    assert_eq!(v.first("2026-12-09"), (1000_00, Some(100_00)));
    // The missing payment comes: they agree again, and the day is forgotten.
    let found = ("2026-12-06", -100_00, "PLUG");
    v.fetch("2026-12-10", &[one(&[spend, found], 1000_00, 0)]);
    assert_eq!(v.first("2026-12-10"), (1000_00, None));
    v.fetch("2026-12-11", &[one(&[spend, found], 1010_00, 0)]);
    let d = v.cards("2026-12-11").remove(0).difference.unwrap();
    assert_eq!((d.more_minor, d.since.as_str()), (10_00, "2026-12-11"));
}

#[test]
fn two_cards_on_one_limit_keep_their_own_figures() {
    let mut v = vault("hdfc");
    let two = Card {
        ext_ref: TWO,
        lines: &[("2026-12-02", -250_00, "RICE")],
        owed: 270_00,
        page: page(TWO, 270_00, 20_00, 0, 0),
    };
    v.fetch(
        "2026-12-05",
        &[one(&[("2026-12-01", -900_00, "LAMP")], 900_00, 0), two],
    );
    let c = v.cards("2026-12-05");
    let owed: Vec<_> = c.iter().map(|c| c.parts.owed_minor).collect();
    assert_eq!(owed, [900_00, 270_00]);
    assert!(
        c.iter()
            .all(|c| c.difference.is_none() && c.limit_minor == Some(1_00_000_00))
    );
    // Undo of a fetch takes its figures away with its payments.
    let (id, _) = v.fetch("2026-12-06", &[one(&[], 999_00, 0)]);
    v.run("undo", json!({ "target": id })).unwrap();
    assert_eq!(v.first("2026-12-06"), (900_00, None));
}

#[test]
fn the_bill_comes_from_the_page_and_marking_it_paid_moves_no_money() {
    let mut v = vault("hdfc");
    let lines: Lines = &[
        ("2026-12-01", -1200_00, "FLIGHT"),
        ("2026-12-15", -300_00, "TAXI"),
    ];
    let mut c = one(lines, 1500_00, 0);
    c.page = page(ONE, 1500_00, 0, 300_00, 1200_00);
    v.fetch("2026-12-20", &[c]);
    let got = v.cards("2026-12-23").remove(0);
    let bill = got.bill.unwrap();
    assert_eq!(
        (got.parts.left_minor, got.parts.cycle_minor),
        (1200_00, 300_00)
    );
    assert_eq!(
        (bill.from.as_deref(), bill.closes_on.as_deref()),
        (Some("2026-11-13"), Some("2026-12-12"))
    );
    assert_eq!(
        (bill.due_on.as_deref(), bill.days_left, bill.amount_minor),
        (Some("2027-01-01"), Some(9), Some(1200_00))
    );
    assert_eq!(
        (got.cycle_from.as_deref(), got.cycle_to.as_deref()),
        (Some("2026-12-13"), Some("2027-01-12"))
    );
    assert_eq!((got.statement_day, got.unread_bill_on), (Some(12), None));
    // Marked paid by hand: the figures stay, only the mark is set.
    v.run(
        "card.mark_paid",
        json!({ "id": bill.statement_id.unwrap(), "paid": true }),
    )
    .unwrap();
    let got = v.cards("2026-12-23").remove(0);
    assert_eq!(
        (got.parts.left_minor, got.parts.cycle_minor),
        (1200_00, 300_00)
    );
    assert!(got.bill.unwrap().paid_marked);
    // After the next bill day the old page is not taken for the new bill.
    assert_eq!(
        v.cards("2027-01-14")[0].unread_bill_on.as_deref(),
        Some("2027-01-12")
    );
    // The next read of the same bill keeps the mark.
    let mut c = one(lines, 1500_00, 0);
    c.page = page(ONE, 1500_00, 0, 300_00, 1200_00);
    v.fetch("2026-12-24", &[c]);
    assert!(v.cards("2026-12-24")[0].bill.as_ref().unwrap().paid_marked);
}

/// Axis and SBI print a total and no unsettled part: the figures stay as they
/// were while the payments agree, and the bill is worked out from the payments.
#[test]
fn axis_and_sbi_cards_stay_the_same() {
    for (bank, ext_ref) in [("axis", "axis:card:9001"), ("sbi", "sbi:card:9001")] {
        let mut v = vault(bank);
        let card = |lines, owed| Card {
            ext_ref,
            lines,
            owed,
            page: Some(ReadCard {
                ext_ref: ext_ref.into(),
                figures: BankFigures {
                    outstanding: Some(owed),
                    ..Default::default()
                },
                ..Default::default()
            }),
        };
        v.fetch(
            "2026-12-05",
            &[card(&[("2026-12-01", -900_00, "LAMP")], 1900_00)],
        );
        let more: Lines = &[
            ("2026-12-01", -900_00, "LAMP"),
            ("2026-12-07", 1000_00, "PAYMENT RECEIVED"),
        ];
        v.fetch("2026-12-08", &[card(more, 900_00)]);
        assert_eq!(v.first("2026-12-08"), (900_00, None), "{bank}");
        let a = &views::accounts(&v.v.main).unwrap()[0];
        assert_eq!(
            (a.opening_minor, a.gap_minor),
            (-1000_00, Some(0)),
            "{bank}: opening and ledger as before"
        );
        v.run("card.statement_set", json!({ "account_id": a.id, "closes_on": "2026-12-02", "due_on": "2026-12-22", "amount_minor": 1900_00 })).unwrap();
        let c = v.cards("2026-12-08").remove(0);
        assert_eq!(
            (c.parts.left_minor, c.parts.cycle_minor),
            (900_00, 0),
            "{bank}"
        );
        assert_eq!(c.bill.unwrap().paid_minor, 1000_00);
    }
}

#[test]
fn a_hidden_line_stays_hidden_when_a_read_brings_it_again() {
    let mut v = vault("hdfc");
    let lines: Lines = &[
        ("2026-12-01", -900_00, "LAMP"),
        ("2026-12-02", -40_00, "NOT MINE"),
    ];
    v.fetch("2026-12-05", &[one(lines, 940_00, 0)]);
    let id: String =
        v.v.main
            .query_row("SELECT id FROM txn WHERE text = 'NOT MINE'", [], |r| {
                r.get(0)
            })
            .unwrap();
    v.run("txn.void", json!({ "id": id })).unwrap();
    let (_, r) = v.fetch("2026-12-06", &[one(lines, 940_00, 0)]);
    assert_eq!(r["added"], 0);
    assert_eq!(
        v.first("2026-12-06"),
        (940_00, Some(40_00)),
        "and the bank's figure is still shown"
    );
}

/// The fault of 2026-12-21: history the bank's site had left out was copied in
/// after the first fetch. The bank's total already held it, so it counted twice.
#[test]
fn old_payments_that_turn_up_later_do_not_change_the_balance() {
    let mut v = vault("hdfc");
    let recent: Lines = &[
        ("2026-09-01", -500_00, "LAMP"),
        ("2026-12-01", -900_00, "CHAIR"),
    ];
    v.fetch("2026-12-11", &[one(recent, 1500_00, 0)]);
    assert_eq!(v.first("2026-12-11"), (1500_00, None));
    let all: Lines = &[
        ("2026-09-01", -500_00, "LAMP"),
        ("2026-10-14", 1009_00, "REFUND OF OCTOBER"),
        ("2026-10-15", -40_00, "TEA"),
        ("2026-12-01", -900_00, "CHAIR"),
    ];
    let (_, r) = v.fetch("2026-12-21", &[one(all, 1500_00, 0)]);
    assert_eq!(r["added"], 2);
    assert_eq!(v.first("2026-12-21"), (1500_00, None));
    let a = &views::accounts(&v.v.main).unwrap()[0];
    assert_eq!(a.gap_minor, Some(0), "the payments still add up themselves");
    // A spend dated close to the first fetch can have been unsettled then.
    let late: Lines = &[("2026-12-10", -70_00, "LATE")];
    v.fetch("2026-12-22", &[one(late, 1570_00, 0)]);
    assert_eq!(v.first("2026-12-22"), (1570_00, None));
}

/// ICICI prints no total. A figure that is worked out from "amount due" and
/// "spent this cycle" is never shown; the limit less what is left of it is.
#[test]
fn an_icici_card_shows_its_payments_until_the_page_gives_a_total() {
    let mut v = vault("icici");
    let card = |lines, owed, page: Option<bool>| Card {
        ext_ref: "icici:card:9001",
        lines,
        owed,
        page: page.map(|estimated| ReadCard {
            ext_ref: "icici:card:9001".into(),
            figures: BankFigures {
                outstanding: Some(owed),
                ..Default::default()
            },
            estimated,
            ..Default::default()
        }),
    };
    let a: Lines = &[("2026-12-10", -100_00, "LAMP")];
    let b: Lines = &[
        ("2026-12-10", -100_00, "LAMP"),
        ("2026-12-14", -50_00, "TEA"),
    ];
    v.fetch("2026-12-12", &[card(a, 100_00, None)]);
    for page in [None, Some(true)] {
        v.fetch("2026-12-16", &[card(b, 900_00, page)]); // the guess is far off
        assert_eq!(v.first("2026-12-16"), (150_00, None), "{page:?}");
    }
    // The first real total sets the opening, with no difference to explain...
    v.fetch("2026-12-18", &[card(b, 162_00, Some(false))]);
    assert_eq!(v.first("2026-12-18"), (162_00, None));
    // ...and from then on a difference is told.
    v.fetch("2026-12-20", &[card(b, 192_00, Some(false))]);
    assert_eq!(v.first("2026-12-20"), (192_00, Some(30_00)));
}
