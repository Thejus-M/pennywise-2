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
    // A fetch cannot be taken back, so its figures stay too.
    let (id, _) = v.fetch("2026-12-06", &[one(&[], 999_00, 0)]);
    assert!(v.run("undo", json!({ "target": id })).is_err());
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

// ---- the opening balance: which payments it already holds (store/src/opening.rs)

impl V {
    /// A savings (or any) read with full control.
    fn raw(
        &mut self,
        day: &str,
        kind: &str,
        ext: &str,
        lines: &[(&str, i64, &str, Option<i64>)],
        bal: Option<(&str, i64)>,
        legacy: bool,
    ) -> (String, Value) {
        let read = Read {
            accounts: vec![ReadAccount {
                ext_ref: ext.into(),
                kind: kind.into(),
                last4: Some("9001".into()),
                name: "A".into(),
                network: None,
                quiet: true,
            }],
            lines: lines
                .iter()
                .enumerate()
                .map(|(i, (d, a, t, b))| ReadLine {
                    ext_ref: ext.into(),
                    posted_on: (*d).into(),
                    text: (*t).into(),
                    amount_minor: *a,
                    balance_minor: *b,
                    ordinal: i as i64,
                })
                .collect(),
            balances: bal
                .iter()
                .map(|(d, b)| ReadBalance {
                    ext_ref: ext.into(),
                    as_of: (*d).into(),
                    amount_minor: *b,
                })
                .collect(),
            cards: vec![],
            notes: vec![],
        };
        let id = format!("k{}", N.fetch_add(1, Ordering::SeqCst));
        let conn = self.conn.clone();
        let args = json!({});
        let meta = CmdMeta {
            cmd_id: &id,
            name: "import.commit",
            args: &args,
            client: "fetcher",
        };
        let at = format!("{day}T10:00:00Z");
        let o = if legacy {
            bank::legacy_commit(&mut self.v.main, &meta, &conn, &at, &read)
        } else {
            bank::commit(&mut self.v.main, &meta, &conn, &at, &read)
        }
        .unwrap();
        (id, o.result)
    }
    /// (balance shown, gap)
    fn acc(&self) -> (i64, Option<i64>) {
        let a = &views::accounts(&self.v.main).unwrap()[0];
        (a.balance_minor, a.gap_minor)
    }
    fn id(&self, sql: &str) -> String {
        self.v.main.query_row(sql, [], |r| r.get(0)).unwrap()
    }
}
const SAV: &str = "hdfc:savings:9001";

// Axis: listed first, lines later.
#[test]
fn axis_listed_then_lines() {
    let mut v = vault("axis");
    let card = |lines, owed| Card {
        ext_ref: "axis:card:9001",
        lines,
        owed,
        page: Some(ReadCard {
            ext_ref: "axis:card:9001".into(),
            figures: BankFigures {
                outstanding: Some(owed),
                ..Default::default()
            },
            ..Default::default()
        }),
    };
    v.fetch("2026-12-01", &[card(&[], 1000_00)]);
    let l: Lines = &[
        ("2026-11-05", -700_00, "LAMP"),
        ("2026-12-05", -300_00, "TEA"),
    ];
    v.fetch("2026-12-20", &[card(l, 1000_00)]);
    assert_eq!(v.first("2026-12-20"), (1000_00, None));
}
// First fetch with no settled line, only unsettled.
#[test]
fn new_card_unsettled_only() {
    let mut v = vault("hdfc");
    v.fetch("2026-12-05", &[one(&[], 300_00, 300_00)]);
    assert_eq!(v.first("2026-12-05"), (300_00, None));
    v.fetch(
        "2026-12-08",
        &[one(&[("2026-12-04", -300_00, "SHOES")], 300_00, 0)],
    );
    assert_eq!(v.first("2026-12-08"), (300_00, None));
}
#[test]
fn late_line_older_than_oldest() {
    let mut v = vault("hdfc");
    let a = ("2026-12-04", -100_00, "TEA");
    v.fetch("2026-12-05", &[one(&[a], 400_00, 300_00)]);
    v.fetch(
        "2026-12-08",
        &[one(&[("2026-12-03", -300_00, "SHOES"), a], 400_00, 0)],
    );
    assert_eq!(v.first("2026-12-08"), (400_00, None));
}
// Legacy first (opening 0), then a fetch, then missing old line: savings.
#[test]
fn legacy_then_fetch_then_old_line() {
    let mut v = vault("hdfc");
    v.raw(
        "2026-12-01",
        "savings",
        SAV,
        &[
            ("2026-10-01", 500_00, "PAY", None),
            ("2026-12-01", -100_00, "TEA", None),
        ],
        None,
        true,
    );
    v.raw(
        "2026-12-10",
        "savings",
        SAV,
        &[("2026-12-09", -50_00, "BUS", None)],
        Some(("2026-12-09", 1350_00)),
        false,
    );
    assert_eq!(v.acc(), (350_00, Some(-1000_00)), "1000 is missing");
    v.raw(
        "2026-12-12",
        "savings",
        SAV,
        &[
            ("2026-11-01", 1000_00, "SALARY", None),
            ("2026-12-01", -100_00, "TEA", None),
            ("2026-12-09", -50_00, "BUS", None),
        ],
        Some(("2026-12-09", 1350_00)),
        false,
    );
    assert_eq!(v.acc(), (1350_00, Some(0)));
}
#[test]
fn hiding_a_copy_of_the_first_read_keeps_the_balance() {
    let mut v = vault("hdfc");
    v.raw(
        "2026-12-10",
        "savings",
        SAV,
        &[
            ("2026-11-01", -100_00, "TEA", Some(900_00)),
            ("2026-11-02", -100_00, "TEA", Some(900_00)),
            ("2026-12-09", -50_00, "BUS", Some(850_00)),
        ],
        Some(("2026-12-09", 850_00)),
        false,
    );
    assert_eq!(v.acc(), (850_00, Some(0)));
    let id = v.id("SELECT id FROM txn WHERE booked_on = '2026-11-02'");
    v.run("txn.hide_duplicate", json!({"id": id})).unwrap();
    assert_eq!(v.acc(), (850_00, Some(0)), "hidden");
}
// held line resolved as new, old.
#[test]
fn held_resolved_new_old() {
    let mut v = vault("hdfc");
    let a = ("2026-10-01", -100_00, "TEA", None);
    let b = ("2026-10-05", -100_00, "TEA", None);
    let z = ("2026-12-09", -50_00, "BUS", None);
    v.raw(
        "2026-12-10",
        "savings",
        SAV,
        &[("2026-09-01", 10_00, "X", None), a, b, z],
        Some(("2026-12-09", 850_00)),
        false,
    );
    let (_, r) = v.raw(
        "2026-12-11",
        "savings",
        SAV,
        &[
            ("2026-09-01", 10_00, "X", None),
            ("2026-10-03", -100_00, "TEA", None),
            z,
        ],
        Some(("2026-12-09", 850_00)),
        false,
    );
    assert_eq!(r["held"], 1);
    let o = v.id("SELECT id FROM observation WHERE txn_id IS NULL");
    v.run("import.resolve_new", json!({"observation_id": o}))
        .unwrap();
    assert_eq!(v.acc(), (850_00, Some(0)));
}
// held line on the reading's own day resolved as new.
#[test]
fn held_same_day() {
    for card in [true, false] {
        let mut v = vault("hdfc");
        let a = ("2026-12-08", -100_00, "TEA", None);
        let b = ("2026-12-07", -100_00, "TEA", None);
        let (k, e) = if card {
            ("credit_card", ONE)
        } else {
            ("savings", SAV)
        };
        v.raw(
            "2026-12-08",
            k,
            e,
            &[("2026-12-07", -1_00, "Z", None), b, a],
            Some(("2026-12-08", -201_00)),
            false,
        );
        // both saved ones are read again with one more on the 10th
        let (_, r) = v.raw(
            "2026-12-10",
            k,
            e,
            &[
                ("2026-12-07", -1_00, "Z", None),
                ("2026-12-10", -100_00, "TEA", None),
            ],
            Some(("2026-12-10", -301_00)),
            false,
        );
        assert_eq!(r["held"], 1, "{r}");
        let o = v.id("SELECT id FROM observation WHERE txn_id IS NULL");
        v.run("import.resolve_new", json!({"observation_id": o}))
            .unwrap();
        assert_eq!(v.acc(), (-301_00, Some(0)), "card {card}");
    }
}
// page shows zero for money it holds, the payments know it.
#[test]
fn credit_balance_page_zero() {
    let mut v = vault("hdfc");
    let a = ("2026-12-01", -100_00, "TEA");
    v.fetch("2026-12-05", &[one(&[a], 100_00, 0)]);
    let l = [a, ("2026-12-06", 140_00, "PAYMENT")];
    let mut c = one(&l, 0, 0);
    let p = c.page.as_mut().unwrap();
    p.figures.available = Some(1_00_000_00 + 40_00);
    v.fetch("2026-12-08", &[c]);
    assert_eq!(v.first("2026-12-08"), (-40_00, None));
}
// icici: estimated again, then real: hides a difference.
#[test]
fn icici_estimated_blip() {
    let mut v = vault("icici");
    let card = |lines, owed, estimated| Card {
        ext_ref: "icici:card:9001",
        lines,
        owed,
        page: Some(ReadCard {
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
    v.fetch("2026-12-12", &[card(a, 100_00, false)]);
    v.fetch("2026-12-14", &[card(a, 130_00, false)]);
    assert_eq!(v.first("2026-12-14"), (130_00, Some(30_00)));
    v.fetch("2026-12-15", &[card(a, 130_00, true)]);
    v.fetch("2026-12-16", &[card(a, 130_00, false)]);
    assert_eq!(v.first("2026-12-16"), (130_00, Some(30_00)));
}
// icici: unsettled in the first total.
#[test]
fn icici_unsettled_first() {
    let mut v = vault("icici");
    let card = |lines, owed| Card {
        ext_ref: "icici:card:9001",
        lines,
        owed,
        page: Some(ReadCard {
            ext_ref: "icici:card:9001".into(),
            figures: BankFigures {
                outstanding: Some(owed),
                ..Default::default()
            },
            ..Default::default()
        }),
    };
    v.fetch(
        "2026-12-12",
        &[card(&[("2026-12-08", -100_00, "LAMP")], 150_00)],
    );
    v.fetch(
        "2026-12-16",
        &[card(
            &[
                ("2026-12-08", -100_00, "LAMP"),
                ("2026-12-11", -50_00, "TEA"),
            ],
            150_00,
        )],
    );
    assert_eq!(v.first("2026-12-16"), (150_00, None));
}
// unread bill when the page was read on the bill day itself.
#[test]
fn unread_on_bill_day() {
    let mut v = vault("hdfc");
    let mut c = one(&[("2026-12-01", -1200_00, "F")], 1200_00, 0);
    c.page = page(ONE, 1200_00, 0, 0, 1200_00);
    v.fetch("2027-01-12", &[c]);
    assert_eq!(
        v.cards("2027-01-14")[0].unread_bill_on.as_deref(),
        Some("2027-01-12")
    );
}
// SBI: as_of is the last payment's day.
#[test]
fn sbi_unread_false() {
    let mut v = vault("sbi");
    let e = "sbi:card:9001";
    let c = Card {
        ext_ref: e,
        lines: &[("2026-12-08", -100_00, "TEA")],
        owed: 100_00,
        page: Some(ReadCard {
            ext_ref: e.into(),
            figures: BankFigures {
                outstanding: Some(100_00),
                ..Default::default()
            },
            ..Default::default()
        }),
    };
    v.fetch("2026-12-08", &[c]); // as run.py: as_of = the last row's day, the fetch ran on the 23rd
    let id = views::accounts(&v.v.main).unwrap()[0].id.clone();
    v.run(
        "account.update",
        json!({"id": id, "card": {"statement_day": 12}}),
    )
    .unwrap();
    v.v.main.execute_batch("UPDATE setting SET value = replace(value, '2026-12-08T10:00:00Z', '2026-12-23T10:00:00Z')").unwrap();
    assert_eq!(v.cards("2026-12-23")[0].unread_bill_on, None);
}
// the calendar feed against the bill.
#[test]
fn feed_paid_bill() {
    let mut v = vault("hdfc");
    let mut c = one(&[("2026-12-01", -1200_00, "F")], 0, -1200_00);
    c.page = page(ONE, 0, -1200_00, 0, 1200_00);
    c.page.as_mut().unwrap().status = "PAID".into();
    v.fetch("2026-12-20", &[c]);
    let c = v.cards("2026-12-23").remove(0);
    assert_eq!(c.parts.left_minor, 0);
    let f = pennywise_store::feed::ics(&[c], true, "20261223T000000Z");
    assert!(!f.contains("card bill due"), "{f}");
}
// a payment in process and new spends.
#[test]
fn payment_in_process_split() {
    let mut v = vault("hdfc");
    let mut c = one(
        &[("2026-12-01", -1000_00, "F"), ("2026-12-15", -500_00, "G")],
        500_00,
        -1000_00,
    );
    c.page = page(ONE, 500_00, -1000_00, 500_00, 1000_00);
    c.page.as_mut().unwrap().status = "UNPAID".into();
    v.fetch("2026-12-20", &[c]);
    let p = v.cards("2026-12-23").remove(0).parts;
    assert_eq!((p.left_minor, p.cycle_minor), (0, 500_00));
}
// a copy on the first reading's day (savings), in the first read.
#[test]
fn hide_copy_on_reading_day() {
    let mut v = vault("hdfc");
    v.raw(
        "2026-12-10",
        "savings",
        SAV,
        &[
            ("2026-12-01", -10_00, "A", Some(900_00)),
            ("2026-12-09", -50_00, "BUS", Some(850_00)),
            ("2026-12-09", -50_00, "BUS", Some(850_00)),
        ],
        Some(("2026-12-09", 850_00)),
        false,
    );
    let b = v.id("SELECT max(id) FROM txn WHERE text = 'BUS'");
    v.run("txn.hide_duplicate", json!({"id": b})).unwrap();
    assert_eq!(v.acc(), (850_00, Some(0)));
}
// a copy an older version added (no hold), hidden now.
#[test]
fn old_version_copy_hidden() {
    let mut v = vault("hdfc");
    v.raw(
        "2026-12-10",
        "savings",
        SAV,
        &[
            ("2026-10-01", -10_00, "A", Some(900_00)),
            ("2026-12-09", -50_00, "BUS", Some(850_00)),
        ],
        Some(("2026-12-09", 850_00)),
        false,
    );
    v.raw(
        "2026-12-11",
        "savings",
        SAV,
        &[
            ("2026-10-02", -5_00, "Q", None),
            ("2026-10-03", -10_00, "A", Some(900_01)),
            ("2026-12-09", -50_00, "BUS", Some(850_00)),
        ],
        None,
        false,
    );
    // what the version before did: the line came in and the opening stayed
    v.v.main.execute_batch("UPDATE account SET opening_minor = opening_minor - 1500; UPDATE observation SET balance_minor = 90000 WHERE balance_minor = 90001").unwrap();
    let o0: i64 =
        v.v.main
            .query_row("SELECT opening_minor FROM account", [], |r| r.get(0))
            .unwrap();
    let b = v.id("SELECT id FROM txn WHERE booked_on = '2026-10-03'");
    v.run("txn.hide_duplicate", json!({"id": b})).unwrap();
    let o1: i64 =
        v.v.main
            .query_row("SELECT opening_minor FROM account", [], |r| r.get(0))
            .unwrap();
    assert_eq!(o1, o0, "the opening never held this copy");
}
// legacy across the opening day, twice, out of order, with undo.
#[test]
fn two_old_copies_keep_the_balance() {
    let mut v = vault("hdfc");
    let r: &[(&str, i64, &str, Option<i64>)] = &[
        ("2026-10-10", -10_00, "A", None),
        ("2026-12-09", -50_00, "BUS", None),
    ];
    v.raw(
        "2026-12-10",
        "savings",
        SAV,
        r,
        Some(("2026-12-09", 850_00)),
        false,
    );
    let l: &[(&str, i64, &str, Option<i64>)] = &[
        ("2026-08-01", 70_00, "P", None),
        ("2026-10-09", 5_00, "Q", None),
        ("2026-11-01", -30_00, "R", None),
    ];
    v.raw("2026-12-11", "savings", SAV, l, None, true);
    assert_eq!(v.acc(), (850_00, Some(0)));
    v.raw(
        "2026-12-13",
        "savings",
        SAV,
        &[
            ("2026-07-01", 9_00, "S", None),
            ("2026-09-01", 4_00, "T", None),
        ],
        None,
        true,
    );
    assert_eq!(v.acc(), (850_00, Some(0)));
}
// a normal later fetch with a line on or before the opening day.
#[test]
fn line_before_opening_normal_fetch() {
    let mut v = vault("hdfc");
    v.fetch(
        "2026-12-11",
        &[one(&[("2026-10-01", -900_00, "C")], 900_00, 0)],
    );
    v.fetch(
        "2026-12-12",
        &[one(
            &[("2026-08-01", -40_00, "O"), ("2026-10-01", -900_00, "C")],
            900_00,
            0,
        )],
    );
    assert_eq!(v.first("2026-12-12"), (900_00, None));
}
// a copy inside a card's 10 days, both in the first read, the user's pick.
#[test]
fn card_copy_in_margin() {
    let mut v = vault("hdfc");
    v.fetch(
        "2026-12-05",
        &[one(
            &[
                ("2026-12-01", -100_00, "SHOP ONE"),
                ("2026-12-01", -100_00, "SHOP ONE BLR"),
            ],
            100_00,
            0,
        )],
    );
    let (k, d) = (
        v.id("SELECT min(id) FROM txn"),
        v.id("SELECT max(id) FROM txn"),
    );
    v.run("txn.merge_copies", json!({"keep": k, "drop": d}))
        .unwrap();
    assert_eq!(v.first("2026-12-05"), (100_00, None));
}

#[test]
fn the_same_old_copy_twice() {
    let mut v = vault("hdfc");
    v.raw(
        "2026-12-10",
        "savings",
        SAV,
        &[
            ("2026-10-10", -10_00, "A", None),
            ("2026-12-09", -50_00, "BUS", None),
        ],
        Some(("2026-12-09", 850_00)),
        false,
    );
    let l: &[(&str, i64, &str, Option<i64>)] = &[
        ("2026-08-01", 70_00, "P", None),
        ("2026-10-09", 5_00, "Q", None),
        ("2026-11-01", -30_00, "R", None),
    ];
    for n in [3, 0] {
        let (_, r) = v.raw("2026-12-11", "savings", SAV, l, None, true);
        assert_eq!(r["added"], n);
        assert_eq!(v.acc(), (850_00, Some(0)));
    }
}

/// Whatever part of the old history a fetch leaves out, and in whatever order it
/// turns up later (a fetch or an old copy, one line or many), the account agrees with
/// the bank in the end, and at every step on the way.
#[test]
fn late_history_in_any_order_keeps_the_balance() {
    let mut seed = 0x9e37_79b9_u64;
    let mut rnd = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for round in 0..12 {
        for (kind, ext) in [("savings", SAV), ("credit_card", ONE)] {
            let mut v = vault("hdfc");
            // Old payments (some fetch may miss them) and new ones (always there).
            let old: Vec<(String, i64, String)> = (0..12)
                .map(|i| {
                    let day = format!("2026-{:02}-{:02}", 9 + rnd(2), 1 + rnd(28));
                    let amount = (1 + rnd(900) as i64) * if rnd(4) == 0 { 100 } else { -100 };
                    (day, amount, format!("SHOP NUMBER {i} {round}"))
                })
                .collect();
            let new = [
                ("2026-12-08", -70_00, "NEW ONE"),
                ("2026-12-09", -5_00, "NEW TWO"),
            ];
            let bank = -7_500_00;
            let mut waiting: Vec<usize> = (0..old.len()).filter(|_| rnd(2) == 0).collect();
            let send = |v: &mut V, picks: &[usize], legacy: bool| {
                let mut l: Vec<(&str, i64, &str, Option<i64>)> = picks
                    .iter()
                    .map(|i| (old[*i].0.as_str(), old[*i].1, old[*i].2.as_str(), None))
                    .collect();
                l.sort();
                if !legacy {
                    l.extend(new.iter().map(|n| (n.0, n.1, n.2, None)));
                }
                let bal = (!legacy).then_some(("2026-12-09", bank));
                v.raw("2026-12-10", kind, ext, &l, bal, legacy);
                assert_eq!(v.acc(), (bank, Some(0)), "round {round}, {kind}");
            };
            let first: Vec<usize> = (0..old.len()).filter(|i| !waiting.contains(i)).collect();
            send(&mut v, &first, false);
            while !waiting.is_empty() {
                let n = 1 + rnd(waiting.len() as u64) as usize;
                let part: Vec<usize> = waiting.drain(..n).collect();
                send(&mut v, &part, rnd(2) == 0);
            }
        }
    }
}

// ----- found by the second bug hunt -----
fn pg(ext: &str, owed: i64, unsettled: Option<i64>) -> Option<ReadCard> {
    Some(ReadCard {
        ext_ref: ext.into(),
        figures: BankFigures {
            outstanding: Some(owed),
            unsettled,
            ..Default::default()
        },
        ..Default::default()
    })
}
fn cd<'a>(ext: &'a str, lines: Lines<'a>, owed: i64) -> Card<'a> {
    Card {
        ext_ref: ext,
        lines,
        owed,
        page: pg(ext, owed, None),
    }
}
const IC: &str = "icici:card:9001";

// savings: missing history comes in two parts of opposite sign
#[test]
fn parts_of_opposite_sign() {
    for (a, b) in [
        ((-100_00, "RENT PART"), (1100_00, "SALARY")),
        ((1100_00, "SALARY"), (-100_00, "RENT PART")),
    ] {
        let mut v = vault("hdfc");
        v.raw(
            "2026-12-01",
            "savings",
            SAV,
            &[
                ("2026-10-01", 500_00, "PAY", None),
                ("2026-12-01", -100_00, "TEA", None),
            ],
            None,
            true,
        );
        let bus = ("2026-12-09", -50_00, "BUS", None);
        v.raw(
            "2026-12-10",
            "savings",
            SAV,
            &[bus],
            Some(("2026-12-09", 1350_00)),
            false,
        );
        v.raw(
            "2026-12-11",
            "savings",
            SAV,
            &[("2026-11-01", a.0, a.1, None)],
            None,
            false,
        );
        v.raw(
            "2026-12-12",
            "savings",
            SAV,
            &[("2026-11-05", b.0, b.1, None)],
            None,
            false,
        );
        assert_eq!(v.acc(), (1350_00, Some(0)), "{} first", a.1);
    }
}
// card: a real missing payment, then an old one of the same amount (a subscription)
#[test]
fn old_subscription_hides_a_missing_one() {
    let mut v = vault("hdfc");
    let c: Lines = &[("2026-09-01", -900_00, "CHAIR")];
    v.fetch("2026-12-11", &[one(c, 900_00, 0)]);
    v.fetch("2026-12-20", &[one(c, 1099_00, 0)]); // the December subscription has no line
    assert_eq!(v.first("2026-12-20"), (1099_00, Some(199_00)));
    v.raw(
        "2026-12-20",
        "credit_card",
        ONE,
        &[("2026-10-05", -199_00, "NETFLIX", None)],
        None,
        true,
    );
    assert_eq!(
        v.first("2026-12-20"),
        (1099_00, Some(199_00)),
        "October was in the first figure already"
    );
}
// card: a copy within ten days before the first figure
#[test]
fn copy_near_the_first_figure() {
    let mut v = vault("hdfc");
    let a = ("2026-12-01", -900_00, "CHAIR");
    v.fetch("2026-12-05", &[one(&[a], 950_00, 50_00)]);
    v.fetch(
        "2026-12-08",
        &[one(&[a, ("2026-12-04", -50_00, "TEA")], 950_00, 0)],
    );
    assert_eq!(v.first("2026-12-08"), (950_00, None));
    v.fetch(
        "2026-12-10",
        &[one(
            &[
                a,
                ("2026-12-04", -50_00, "TEA"),
                ("2026-12-04", -50_00, "CHAAYOS KORAMANGALA"),
            ],
            950_00,
            0,
        )],
    );
    assert_eq!(
        v.first("2026-12-10"),
        (950_00, Some(-50_00)),
        "counted twice"
    );
}
// icici: the unsettled spend settles together with a spend made after the first fetch that day
#[test]
fn icici_two_lines_one_in() {
    let mut v = vault("icici");
    let l = ("2026-12-08", -100_00, "LAMP");
    v.fetch("2026-12-12", &[cd(IC, &[l], 150_00)]);
    v.fetch(
        "2026-12-16",
        &[cd(
            IC,
            &[
                l,
                ("2026-12-11", -50_00, "TEA"),
                ("2026-12-12", -30_00, "BUS"),
            ],
            180_00,
        )],
    );
    assert_eq!(v.first("2026-12-16"), (180_00, None));
}
// icici: another spend is pending at the time the first one settles
#[test]
fn icici_always_something_pending() {
    let mut v = vault("icici");
    let l = ("2026-12-08", -100_00, "LAMP");
    let t = ("2026-12-11", -50_00, "TEA");
    v.fetch("2026-12-12", &[cd(IC, &[l], 150_00)]);
    v.fetch("2026-12-16", &[cd(IC, &[l, t], 220_00)]); // 70 is pending
    v.fetch(
        "2026-12-20",
        &[cd(IC, &[l, t, ("2026-12-15", -70_00, "SHOES")], 220_00)],
    );
    assert_eq!(v.first("2026-12-20"), (220_00, None));
}
// old vault: the opening is repaired and held in the same import
#[test]
fn repair_and_hold_together() {
    let mut v = vault("hdfc");
    v.fetch(
        "2026-12-05",
        &[old(
            &[
                ("2026-11-01", -100_00, "Z"),
                ("2026-12-01", -700_00, "BOOKS"),
            ],
            1300_00,
        )],
    );
    let l: Lines = &[
        ("2026-11-01", -100_00, "Z"),
        ("2026-11-22", -200_00, "OLD"),
        ("2026-12-01", -700_00, "BOOKS"),
        ("2026-12-04", -300_00, "SHOES"),
    ];
    v.fetch("2026-12-09", &[one(l, 1410_00, 80_00)]); // 30 is really missing
    assert_eq!(v.first("2026-12-09"), (1410_00, Some(30_00)));
}
// axis: rewind and hold in the same import
#[test]
fn axis_rewind_and_hold() {
    let e = "axis:card:9001";
    let mut v = vault("axis");
    let a = ("2026-12-01", -300_00, "TEA");
    v.fetch("2026-12-05", &[cd(e, &[a], 300_00)]);
    v.fetch(
        "2026-12-20",
        &[cd(e, &[("2026-10-01", -200_00, "OLD"), a], 350_00)],
    );
    assert_eq!(v.first("2026-12-20"), (350_00, Some(50_00)));
}
// bill paid from the savings account, card not fetched since
#[test]
fn feed_after_a_payment_from_savings() {
    let mut v = vault("hdfc");
    let mut c = one(&[("2026-12-01", -1200_00, "F")], 1200_00, 0);
    c.page = page(ONE, 1200_00, 0, 0, 1200_00);
    v.fetch("2026-12-20", &[c]);
    v.raw(
        "2026-12-22",
        "savings",
        SAV,
        &[("2026-12-22", -1200_00, "CREDIT CARD BILL 9001", None)],
        Some(("2026-12-22", 100_00)),
        false,
    );
    let id = v.id("SELECT id FROM txn WHERE booked_on = '2026-12-22'");
    v.v.main
        .execute_batch(&format!(
            "UPDATE transfer_link SET deleted_at = '2026-12-22T00:00:00Z' WHERE out_txn_id = '{id}'"
        ))
        .unwrap();
    v.run(
        "transfer.link",
        json!({"out_txn_id": id, "kind": "card_bill"}),
    )
    .unwrap();
    let c = v.cards("2026-12-23").remove(0);
    assert_eq!(c.statements[0].paid_minor, 1200_00, "the payment is found");
    let f = pennywise_store::feed::ics(&[c], true, "20261223T000000Z");
    assert!(!f.contains("card bill due"), "state must be paid");
}
// legacy copy of a payment of the reading's own day
#[test]
fn legacy_line_on_the_reading_day() {
    let mut v = vault("hdfc");
    let c: Lines = &[("2026-12-01", -900_00, "CHAIR")];
    v.fetch("2026-12-11", &[one(c, 900_00, 0)]);
    v.fetch("2026-12-20", &[one(c, 950_00, 0)]);
    assert_eq!(v.first("2026-12-20"), (950_00, Some(50_00)));
    v.raw(
        "2026-12-21",
        "credit_card",
        ONE,
        &[("2026-12-20", -50_00, "TEA", None)],
        None,
        true,
    );
    assert_eq!(v.first("2026-12-20"), (950_00, None));
}

use pennywise_store::activity::list;
fn entry(v: &V, id: &str) -> pennywise_store::activity::Entry {
    list(&v.v.main, None, 200, None, "all", None)
        .unwrap()
        .into_iter()
        .find(|e| e.cmd_id == id)
        .unwrap()
}
fn two_txns() -> (V, String, String) {
    let mut v = vault("hdfc");
    v.raw(
        "2026-12-10",
        "savings",
        SAV,
        &[
            ("2026-12-01", -100_00, "SHOP A", None),
            ("2026-12-02", -200_00, "SHOP B", None),
            ("2026-12-03", 100_00, "SHOP A REFUND", None),
        ],
        Some(("2026-12-03", 0)),
        false,
    );
    let (a, b) = (
        v.id("SELECT id FROM txn WHERE text = 'SHOP A'"),
        v.id("SELECT id FROM txn WHERE text = 'SHOP B'"),
    );
    (v, a, b)
}
#[test]
fn split_with_a_new_person() {
    let (mut v, a, b) = two_txns();
    let s = |t: &str| json!({"txn_id": t, "shares": [{"name": "Asha", "amount_minor": 5000}]});
    let (c1, _) = v.run("split.set", s(&a)).unwrap();
    v.run("split.set", s(&b)).unwrap();
    let e = entry(&v, &c1);
    let r = v.run("undo", json!({"target": c1}));
    assert_eq!(e.can_undo && !e.changed_later, r.is_ok(), "{r:?}");
}
#[test]
fn words_of_a_taken_back_refund() {
    let (mut v, a, _) = two_txns();
    let r = v.id("SELECT id FROM txn WHERE amount_minor > 0");
    v.v.main
        .execute_batch("UPDATE refund_link SET deleted_at = '2026-12-10T00:00:00Z'")
        .unwrap();
    let (c, _) = v
        .run(
            "refund.link",
            json!({"purchase_txn_id": a, "refund_txn_id": r}),
        )
        .unwrap();
    let (u, _) = v.run("undo", json!({"target": c})).unwrap();
    let e = entry(&v, &u);
    let said: Vec<String> = e
        .items
        .iter()
        .flat_map(|i| i.changes.iter())
        .filter_map(|c| c.text.clone())
        .collect();
    assert!(
        !said.iter().any(|s| s.starts_with("Matched with")),
        "{}: {said:?}",
        e.title
    );
}
#[test]
fn words_of_a_split_put_again() {
    let (mut v, a, _) = two_txns();
    let (c, _) = v
        .run(
            "split.set",
            json!({"txn_id": a, "shares": [{"name": "Asha", "amount_minor": 5000}]}),
        )
        .unwrap();
    let (u, _) = v.run("undo", json!({"target": c})).unwrap();
    let (u2, _) = v.run("undo", json!({"target": u})).unwrap();
    let e = entry(&v, &u2);
    assert!(!e.items[0].changes.is_empty(), "{}: no words", e.title);
}

#[test]
fn bill_days_by_hand_and_from_the_page() {
    let mut v = vault("icici");
    let e = "icici:card:9001";
    // A page with the total only, as Axis and ICICI print it.
    let bare = || ReadCard {
        ext_ref: e.into(),
        figures: BankFigures {
            outstanding: Some(900_00),
            ..Default::default()
        },
        ..Default::default()
    };
    let read = |p| Card {
        ext_ref: e,
        lines: &[("2026-12-01", -900_00, "LAMP")],
        owed: 900_00,
        page: Some(p),
    };
    v.fetch("2026-12-05", &[read(bare())]);
    let c = v.cards("2026-12-05").remove(0);
    assert_eq!((c.statement_day, c.cycle_to), (None, None));
    let id = c.account_id;
    // By hand: this cycle, and the day its bill is due.
    let set = json!({ "account_id": id, "statement_day": 12, "due_day": 1 });
    let (cmd, _) = v.run("card.set_days", set).unwrap();
    let c = v.cards("2026-12-05").remove(0);
    assert_eq!(
        (
            c.cycle_from.as_deref(),
            c.cycle_to.as_deref(),
            c.cycle_due_on.as_deref()
        ),
        (Some("2026-11-13"), Some("2026-12-12"), Some("2027-01-01"))
    );
    // Undo takes them back; wrong days are refused.
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(v.cards("2026-12-05")[0].statement_day, None);
    for bad in [
        json!({ "account_id": id, "statement_day": 32 }),
        json!({ "account_id": id, "due_day": 3 }),
    ] {
        assert!(v.run("card.set_days", bad).is_err());
    }
    // A page that prints only its last bill's dates tells the days too.
    let mut p = bare();
    p.closes_on = Some("2026-12-02".into());
    p.due_on = Some("2026-12-20".into());
    v.fetch("2026-12-06", &[read(p)]);
    let c = v.cards("2026-12-06").remove(0);
    assert_eq!((c.statement_day, c.due_day), (Some(2), Some(20)));
    // A day that was wrong by hand is put right by the page; the end of a short month is not.
    let set = |day| json!({ "account_id": id, "statement_day": day, "due_day": 20 });
    for (by_hand, closes, want) in [(5, "2027-02-02", 2), (31, "2027-02-28", 31)] {
        v.run("card.set_days", set(by_hand)).unwrap();
        let mut p = bare();
        p.closes_on = Some(closes.into());
        v.fetch("2027-03-01", &[read(p)]);
        assert_eq!(v.cards("2027-03-01")[0].statement_day, Some(want));
    }
}

/// A bank that prints no limit (SBI): the user types it, a fetch without one keeps it, undo takes it back.
#[test]
fn a_limit_that_the_user_typed_stays() {
    let mut v = vault("icici");
    let bare = || ReadCard {
        ext_ref: IC.into(),
        ..Default::default()
    };
    let page = |p: ReadCard| ic(&[LAMP], 1000_00, Some(p));
    v.fetch("2026-12-05", &[page(bare())]);
    let id = v.cards("2026-12-05")[0].account_id.clone();
    let set = |l: Option<i64>| json!({ "account_id": id, "limit_minor": l });
    assert!(v.run("card.set_limit", set(Some(5))).is_err());
    let (cmd, _) = v.run("card.set_limit", set(Some(50_000_00))).unwrap();
    // The next page tells the days, and no limit.
    let mut p = bare();
    p.closes_on = Some("2026-12-02".into());
    p.due_on = Some("2026-12-20".into());
    p.figures.available = Some(40_000_00);
    p.figures.outstanding = Some(1000_00);
    v.fetch("2026-12-06", &[page(p)]);
    let c = v.cards("2026-12-06").remove(0);
    assert_eq!((c.limit_minor, c.statement_day), (Some(50_000_00), Some(2)));
    // A page that did not show the rest does not take away what the one before said.
    v.fetch("2026-12-07", &[page(bare())]);
    let bank = v.cards("2026-12-07").remove(0).bank.unwrap();
    assert_eq!(
        (bank.available_minor, bank.rest, bank.prints_limit),
        (None, Some((40_000_00, 1000_00)), false)
    );
    v.run("undo", json!({ "target": cmd })).unwrap();
    let c = v.cards("2026-12-07").remove(0);
    assert_eq!((c.limit_minor, c.statement_day), (None, Some(2)));
}

/// A page like ICICI's.
fn icp(owed: i64, bill: i64, closes: Option<&str>, due: Option<&str>) -> Option<ReadCard> {
    Some(ReadCard {
        ext_ref: IC.into(),
        figures: BankFigures {
            outstanding: Some(owed),
            statement: Some(bill),
            limit: Some(1_00_000_00),
            available: Some(1_00_000_00 - owed),
            ..Default::default()
        },
        closes_on: closes.map(Into::into),
        due_on: due.map(Into::into),
        ..Default::default()
    })
}

const LAMP: (&str, i64, &str) = ("2026-10-20", -1000_00, "LAMP");
const PAID: (&str, i64, &str) = ("2026-11-15", 1000_00, "PAYMENT");
const SHOES: (&str, i64, &str) = ("2026-11-20", -700_00, "SHOES");

fn ic<'a>(lines: Lines<'a>, owed: i64, page: Option<ReadCard>) -> Card<'a> {
    Card {
        ext_ref: IC,
        lines,
        owed,
        page,
    }
}

/// The first read gives the closing day, a normal one does not; or it gives the one of the bill before.
#[test]
fn a_new_bill_is_due_when_the_page_does_not_say_when_it_closed() {
    for (first, then) in [
        (Some("2026-11-02"), None),
        (Some("2026-11-02"), Some("2026-11-02")),
        (None, None),
    ] {
        let mut v = vault("icici");
        let p = icp(1000_00, 1000_00, first, Some("2026-11-20"));
        v.fetch("2026-11-05", &[ic(&[LAMP], 1000_00, p)]);
        let p = icp(700_00, 700_00, then, Some("2026-12-20"));
        v.fetch("2026-12-05", &[ic(&[LAMP, PAID, SHOES], 700_00, p)]);
        let c = v.cards("2026-12-05").remove(0);
        assert_eq!(c.parts.left_minor, 700_00, "{first:?} {then:?}");
        assert_eq!(c.bill.unwrap().due_on.as_deref(), Some("2026-12-20"));
        let saved: Vec<_> = c
            .statements
            .iter()
            .map(|s| (s.closes_on.as_str(), s.due_on.as_str(), s.amount_minor))
            .collect();
        if first.is_some() {
            let want = [
                ("2026-12-02", "2026-12-20", 700_00),
                ("2026-11-02", "2026-11-20", 1000_00),
            ];
            assert_eq!(saved, want, "each bill keeps its own days");
        }
    }
}

/// ICICI's "Total spent" holds the bill too. The bill said "paid" while all of it was to pay.
#[test]
fn a_bill_is_not_paid_because_the_page_says_it_was_spent() {
    let mut v = vault("icici");
    let mut p = icp(700_00, 700_00, None, Some("2026-12-20")).unwrap();
    p.figures.unbilled = Some(700_00);
    v.fetch("2026-12-05", &[ic(&[SHOES], 700_00, Some(p))]);
    let c = v.cards("2026-12-05").remove(0);
    assert_eq!((c.parts.left_minor, c.parts.cycle_minor), (700_00, 0));
    let bill = c.bill.unwrap();
    assert_eq!(bill.amount_minor, Some(700_00));
    assert_eq!(bill.due_on.as_deref(), Some("2026-12-20"));
    // New spends after the bill stay with the next one.
    let mut p = icp(900_00, 700_00, None, Some("2026-12-20")).unwrap();
    p.figures.unbilled = Some(900_00);
    let more = ("2026-12-08", -200_00, "MAT");
    v.fetch("2026-12-09", &[ic(&[SHOES, more], 900_00, Some(p))]);
    let c = v.cards("2026-12-09").remove(0);
    assert_eq!((c.parts.left_minor, c.parts.cycle_minor), (700_00, 200_00));
}

#[test]
fn bill_days_set_by_hand_can_be_undone_and_survive_february() {
    let mut v = vault("icici");
    let l = ("2026-12-01", -900_00, "LAMP");
    let bare = |limit: bool| {
        let mut p = icp(900_00, 0, None, None).unwrap();
        if !limit {
            p.figures.limit = None;
        }
        Some(p)
    };
    let days = |v: &V| {
        let c = v.cards("2027-03-01").remove(0);
        (c.statement_day, c.due_day)
    };
    for limit_before in [true, false] {
        let mut v = vault("icici");
        v.fetch("2026-12-05", &[ic(&[l], 900_00, bare(limit_before))]);
        let id = v.cards("2026-12-05")[0].account_id.clone();
        let set = json!({"account_id": id, "statement_day": 10, "due_day": 30});
        let (cmd, _) = v.run("card.set_days", set).unwrap();
        if limit_before {
            // A fetch that says nothing new does not stand in the way of the undo.
            v.fetch("2026-12-06", &[ic(&[l], 900_00, bare(true))]);
        }
        v.run("undo", json!({ "target": cmd })).unwrap();
        v.fetch("2026-12-07", &[ic(&[l], 900_00, bare(true))]);
        assert_eq!(days(&v), (None, None), "days taken back stay away");
    }
    v.fetch("2026-12-05", &[ic(&[l], 900_00, bare(true))]);
    let id = v.cards("2026-12-05")[0].account_id.clone();
    let set = json!({"account_id": id, "statement_day": 10, "due_day": 30});
    v.run("card.set_days", set).unwrap();
    let p = icp(900_00, 900_00, None, Some("2027-02-28"));
    v.fetch("2027-02-12", &[ic(&[l], 900_00, p)]);
    assert_eq!(days(&v), (Some(10), Some(30)));
}

type Listed = (String, String, i64, i64, String, bool);
fn listed(v: &V, today: &str) -> Vec<Listed> {
    let all = v.cards(today).remove(0).statements;
    let one = |s: pennywise_store::card::StatementView| {
        (
            s.closes_on,
            s.due_on,
            s.amount_minor,
            s.left_minor,
            s.state,
            s.paid_marked,
        )
    };
    all.into_iter().map(one).collect()
}
fn set_days(v: &mut V, day: i64) -> String {
    let id = v.cards("2026-12-05")[0].account_id.clone();
    let args = json!({"account_id": id, "statement_day": day, "due_day": 20});
    v.run("card.set_days", args).unwrap().0
}
fn row(closes: &str, due: &str, amount: i64, left: i64, state: &str, marked: bool) -> Listed {
    (
        closes.into(),
        due.into(),
        amount,
        left,
        state.into(),
        marked,
    )
}

/// The real closing day comes after one that was worked out: still one bill, with its mark.
#[test]
fn the_real_closing_day_moves_the_bill_and_makes_no_second_one() {
    let lines: Lines = &[LAMP, PAID, SHOES];
    for by_hand in [5, 1] {
        let mut v = vault("icici");
        let p = icp(700_00, 0, None, None);
        v.fetch("2026-11-25", &[ic(lines, 700_00, p)]);
        set_days(&mut v, by_hand);
        let p = icp(700_00, 700_00, None, Some("2026-12-20"));
        v.fetch("2026-12-06", &[ic(lines, 700_00, p)]);
        let id = v.cards("2026-12-06")[0].statements[0].id.clone();
        v.run("card.mark_paid", json!({"id": id, "paid": true}))
            .unwrap();
        let p = icp(700_00, 700_00, Some("2026-12-02"), Some("2026-12-20"));
        v.fetch("2026-12-07", &[ic(lines, 700_00, p)]);
        let all = listed(&v, "2026-12-22");
        assert_eq!(all.len(), 1, "{by_hand}: {all:?}");
        assert_eq!((all[0].0.as_str(), all[0].5), ("2026-12-02", true));
        assert_eq!(v.cards("2026-12-22")[0].statements[0].id, id);
    }
    // A bill day learned in February.
    let mut v = vault("icici");
    let l = ("2027-02-10", -700_00, "LAMP");
    let p = icp(700_00, 700_00, Some("2027-02-28"), Some("2027-03-18"));
    v.fetch("2027-03-01", &[ic(&[l], 700_00, p)]);
    let all = [
        l,
        ("2027-03-10", 700_00, "PAYMENT"),
        ("2027-03-12", -300_00, "MAT"),
    ];
    for closes in [None, Some("2027-03-31"), None] {
        let p = icp(300_00, 300_00, closes, Some("2027-04-18"));
        v.fetch("2027-04-02", &[ic(&all, 300_00, p)]);
    }
    let days: Vec<_> = listed(&v, "2027-04-02").into_iter().map(|s| s.0).collect();
    assert_eq!(days, ["2027-03-31", "2027-02-28"]);
}

/// A version of one afternoon saved the bill twice: the next read makes one of them.
#[test]
fn a_bill_that_was_saved_twice_becomes_one() {
    let mut v = vault("icici");
    let p = || icp(700_00, 700_00, Some("2026-12-02"), Some("2026-12-20"));
    v.fetch("2026-12-05", &[ic(&[SHOES], 700_00, p())]);
    let account = v.cards("2026-12-05")[0].account_id.clone();
    let twin = json!({"account_id": account, "closes_on": "2026-12-05", "due_on": "2026-12-20", "amount_minor": 700_00});
    let (_, made) = v.run("card.statement_set", twin).unwrap();
    v.run("card.mark_paid", json!({"id": made["id"], "paid": true}))
        .unwrap();
    v.fetch("2026-12-07", &[ic(&[SHOES], 700_00, p())]);
    let all = listed(&v, "2026-12-07");
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].0.as_str(), all[0].5), ("2026-12-02", true));
}

#[test]
fn a_corrected_bill_day_corrects_the_bill() {
    let mut v = vault("icici");
    let p = |bill| icp(700_00, bill, None, (bill > 0).then_some("2026-12-20"));
    v.fetch("2026-11-25", &[ic(&[SHOES], 700_00, p(0))]);
    for (day, on, closes) in [
        (5, "2026-12-06", "2026-12-05"),
        (2, "2026-12-07", "2026-12-02"),
        (3, "2026-12-08", "2026-12-03"),
    ] {
        set_days(&mut v, day);
        v.fetch(on, &[ic(&[SHOES], 700_00, p(700_00))]);
        let all = listed(&v, on);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].0, closes);
    }
}

/// A page without a closing day asks for the rest of the bill, not for the bill.
#[test]
fn a_part_payment_does_not_make_the_bill_smaller() {
    let mut v = vault("icici");
    let part = ("2026-12-08", 400_00, "PAYMENT");
    let p = icp(700_00, 700_00, Some("2026-12-02"), Some("2026-12-20"));
    v.fetch("2026-12-05", &[ic(&[SHOES], 700_00, p)]);
    for on in ["2026-12-09", "2026-12-10"] {
        let p = icp(300_00, 300_00, None, Some("2026-12-20"));
        v.fetch(on, &[ic(&[SHOES, part], 300_00, p)]);
        let want = row(
            "2026-12-02",
            "2026-12-20",
            700_00,
            300_00,
            "part_paid",
            false,
        );
        assert_eq!(listed(&v, on), [want]);
        let c = v.cards(on).remove(0);
        assert_eq!(c.parts.left_minor, 300_00);
        let b = c.bill.unwrap();
        assert_eq!((b.amount_minor, b.paid_minor), (Some(700_00), 400_00));
    }
}

/// SBI dates its figure by the last payment, which can be older than the bill.
#[test]
fn a_bill_newer_than_the_last_payment_is_kept() {
    for closes in [None, Some("2026-11-02")] {
        let mut v = vault("icici");
        let p = icp(1000_00, 1000_00, Some("2026-11-02"), Some("2026-11-20"));
        v.fetch("2026-11-05", &[ic(&[LAMP], 1000_00, p)]);
        let c = ic(
            &[LAMP, PAID, SHOES],
            700_00,
            icp(700_00, 700_00, closes, Some("2026-12-20")),
        );
        let read = Read {
            accounts: vec![ReadAccount {
                ext_ref: IC.into(),
                kind: "credit_card".into(),
                last4: Some("9001".into()),
                name: "Card".into(),
                network: None,
                quiet: true,
            }],
            lines: vec![],
            balances: vec![ReadBalance {
                ext_ref: IC.into(),
                as_of: "2026-11-20".into(),
                amount_minor: -c.owed,
            }],
            cards: c.page.into_iter().collect(),
            notes: vec![],
        };
        let conn = v.conn.clone();
        let args = json!({ "connector_id": conn });
        let meta = CmdMeta {
            cmd_id: "late",
            name: "import.commit",
            args: &args,
            client: "fetcher",
        };
        bank::commit(&mut v.v.main, &meta, &conn, "2026-12-05T10:00:00Z", &read).unwrap();
        let all = listed(&v, "2026-12-05");
        assert_eq!(all[0].0, "2026-12-02", "{all:?}");
        assert!(
            v.cards("2026-12-05")[0]
                .bill
                .as_ref()
                .unwrap()
                .statement_id
                .is_some()
        );
    }
}

#[test]
fn bill_days_go_back_also_after_a_new_limit() {
    for (first, then) in [(None, 1_00_000_00), (Some(1_00_000_00), 2_00_000_00)] {
        let bare = |l| {
            let mut p = icp(700_00, 0, None, None).unwrap();
            p.figures.limit = l;
            Some(p)
        };
        let mut v = vault("icici");
        v.fetch("2026-12-05", &[ic(&[SHOES], 700_00, bare(first))]);
        let cmd = set_days(&mut v, 10);
        v.fetch("2026-12-06", &[ic(&[SHOES], 700_00, bare(Some(then)))]);
        v.run("undo", json!({ "target": cmd })).unwrap();
        let c = v.cards("2026-12-06").remove(0);
        assert_eq!((c.statement_day, c.due_day), (None, None));
        assert_eq!(c.limit_minor, Some(then), "the limit of the bank stays");
    }
}

#[test]
fn undo_of_the_days_does_not_bring_back_days_that_were_undone() {
    let mut v = vault("icici");
    let bare = |l| {
        let mut p = icp(700_00, 0, None, None).unwrap();
        p.figures.limit = l;
        Some(p)
    };
    v.fetch("2026-12-05", &[ic(&[SHOES], 700_00, bare(None))]);
    let first = set_days(&mut v, 10);
    v.run("undo", json!({ "target": first })).unwrap();
    let days = |v: &V| {
        let c = v.cards("2026-12-06").remove(0);
        (c.statement_day, c.due_day)
    };
    assert_eq!(days(&v), (None, None), "set-up");
    let second = set_days(&mut v, 15);
    v.fetch(
        "2026-12-06",
        &[ic(&[SHOES], 700_00, bare(Some(1_00_000_00)))],
    );
    v.run("undo", json!({ "target": second })).unwrap();
    assert_eq!(days(&v), (None, None));
}

/// The minimum of the bill that goes is kept with the one that stays.
#[test]
fn a_typed_minimum_survives_the_join_of_two_bills() {
    let mut v = vault("icici");
    let p = || icp(700_00, 700_00, Some("2026-12-02"), Some("2026-12-20"));
    v.fetch("2026-12-05", &[ic(&[SHOES], 700_00, p())]);
    let account = v.cards("2026-12-05")[0].account_id.clone();
    let twin = json!({"account_id": account, "closes_on": "2026-12-03", "due_on": "2026-12-20", "amount_minor": 700_00, "min_due_minor": 50_00});
    v.run("card.statement_set", twin).unwrap();
    v.fetch("2026-12-07", &[ic(&[SHOES], 700_00, p())]);
    let s = v.cards("2026-12-07").remove(0).statements;
    assert_eq!((s.len(), s[0].min_due_minor), (1, Some(50_00)));
}

/// Two bills of one due day, the page asks for the rest: the bill keeps the larger amount.
#[test]
fn the_join_of_two_bills_keeps_the_whole_bill() {
    let mut v = vault("icici");
    let part = ("2026-12-08", 400_00, "PAYMENT");
    let p = icp(700_00, 700_00, Some("2026-12-02"), Some("2026-12-20"));
    v.fetch("2026-12-05", &[ic(&[SHOES], 700_00, p)]);
    let account = v.cards("2026-12-05")[0].account_id.clone();
    let twin = json!({"account_id": account, "closes_on": "2026-12-03", "due_on": "2026-12-20", "amount_minor": 300_00});
    v.run("card.statement_set", twin).unwrap();
    let p = icp(300_00, 300_00, None, Some("2026-12-20"));
    v.fetch("2026-12-09", &[ic(&[SHOES, part], 300_00, p)]);
    let s = listed(&v, "2026-12-09");
    assert_eq!((s.len(), s[0].2), (1, 700_00), "{s:?}");
}

/// The bank moves the due day by one day (a holiday) after a part payment.
#[test]
fn a_due_day_that_moves_after_a_part_payment_keeps_the_bill() {
    let mut v = vault("icici");
    let part = ("2026-12-08", 400_00, "PAYMENT");
    let p = icp(700_00, 700_00, Some("2026-12-02"), Some("2026-12-20"));
    v.fetch("2026-12-05", &[ic(&[SHOES], 700_00, p)]);
    let p = icp(300_00, 300_00, None, Some("2026-12-21"));
    v.fetch("2026-12-09", &[ic(&[SHOES, part], 300_00, p)]);
    let s = listed(&v, "2026-12-09");
    assert_eq!((s.len(), s[0].2, s[0].3), (1, 700_00, 300_00), "{s:?}");
}

/// The first fetch goes back; the second one read the bill day too.
#[test]
fn undo_of_a_fetch_keeps_the_bill_day_that_a_later_fetch_read() {
    let mut v = vault("icici");
    let pg = |l| {
        let mut p = icp(700_00, 0, None, None).unwrap();
        p.figures.limit = Some(l);
        p.statement_day = Some(12);
        Some(p)
    };
    v.fetch("2026-12-05", &[ic(&[SHOES], 700_00, pg(1_00_000_00))]);
    let (a, _) = v.fetch("2026-12-06", &[ic(&[SHOES], 700_00, pg(2_00_000_00))]);
    v.fetch("2026-12-07", &[ic(&[SHOES], 700_00, pg(3_00_000_00))]);
    let r = v.run("undo", json!({ "target": a }));
    println!("undo of a fetch: {r:?}");
    assert_eq!(v.cards("2026-12-07")[0].statement_day, Some(12));
}

/// The first read of a bill comes after a part payment: the page asks for the rest.
#[test]
fn a_bill_first_read_after_a_part_payment_is_not_paid() {
    let mut v = vault("icici");
    v.fetch(
        "2026-11-25",
        &[ic(&[SHOES], 700_00, icp(700_00, 0, None, None))],
    );
    set_days(&mut v, 2);
    let part = ("2026-12-08", 400_00, "PAYMENT");
    let p = icp(300_00, 300_00, None, Some("2026-12-20"));
    v.fetch("2026-12-09", &[ic(&[SHOES, part], 300_00, p)]);
    let s = listed(&v, "2026-12-09");
    assert_eq!(s.len(), 1);
    assert_eq!((s[0].3, s[0].4.as_str()), (300_00, "part_paid"), "{s:?}");
    assert_eq!(v.cards("2026-12-09")[0].parts.left_minor, 300_00);
}

const DESK: (&str, i64, &str) = ("2026-12-10", -100_00, "DESK");
const CUPPA: (&str, i64, &str) = ("2026-12-08", -50_00, "CUPPA");

impl V {
    /// The live payments with this text, oldest first.
    fn live(&self, text: &str) -> Vec<String> {
        let mut st = self.v.main.prepare(
            "SELECT id FROM txn WHERE text = ?1 AND status <> 'void' AND deleted_at IS NULL ORDER BY id").unwrap();
        st.query_map([text], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }
}

/// An older reader took one payment from two places on the ICICI page.
fn saved_twice() -> V {
    let mut v = vault("icici");
    let p = || icp(150_00, 0, None, None);
    v.fetch("2026-12-11", &[ic(&[CUPPA, DESK, DESK], 150_00, p())]);
    assert_eq!(v.live("DESK").len(), 2);
    v
}

#[test]
fn a_card_payment_saved_twice_can_be_hidden_or_called_real() {
    let mut v = saved_twice();
    let ids = v.live("DESK");
    assert_eq!(
        pennywise_store::refund::open_counts(&v.v.main).unwrap().1,
        2
    );
    v.run("txn.hide_duplicate", json!({ "id": ids[1] }))
        .unwrap();
    assert_eq!(v.live("DESK"), ids[..1]);
    assert_eq!(
        pennywise_store::refund::open_counts(&v.v.main).unwrap().1,
        0
    );
    // Another bank's two equal lines are two payments, as before.
    let mut h = vault("hdfc");
    h.fetch("2026-12-11", &[one(&[DESK, DESK], 200_00, 0)]);
    assert_eq!(
        pennywise_store::refund::open_counts(&h.v.main).unwrap().1,
        0
    );
}

/// The page worded or dated it another way in its two lists: the user says which one is the copy.
#[test]
fn the_user_pairs_a_copy_that_pennywise_did_not_see() {
    let mut v = vault("icici");
    let moved = ("2026-12-12", -100_00, "The Desk Shop");
    let far = ("2026-12-20", -100_00, "DESK");
    v.fetch(
        "2026-12-21",
        &[ic(
            &[CUPPA, DESK, moved, far],
            350_00,
            icp(350_00, 0, None, None),
        )],
    );
    let (a, b) = (v.live("DESK"), v.live("The Desk Shop"));
    assert!(v.run("txn.hide_duplicate", json!({ "id": b[0] })).is_err());
    assert!(
        v.run("txn.hide_duplicate", json!({ "id": a[1], "of": a[0] }))
            .is_err(),
        "too far apart"
    );
    assert!(
        v.run("txn.hide_duplicate", json!({ "id": b[0], "of": b[0] }))
            .is_err()
    );
    let (cmd, _) = v
        .run("txn.hide_duplicate", json!({ "id": b[0], "of": a[0] }))
        .unwrap();
    assert!(v.live("The Desk Shop").is_empty());
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(v.live("The Desk Shop"), b);
}

#[test]
fn a_fetch_never_hides_an_equal_card_payment_by_itself() {
    let mut v = saved_twice();
    v.fetch(
        "2026-12-12",
        &[ic(&[CUPPA, DESK], 150_00, icp(150_00, 0, None, None))],
    );
    assert_eq!(v.live("DESK").len(), 2, "two real ones look the same");
    let rows = views::txns(&v.v.main, &views::TxnFilter::default()).unwrap();
    let ids = v.live("DESK");
    let of = |id: &str| rows.iter().find(|r| r.id == id).unwrap().dup_of.clone();
    assert_eq!(of(&ids[0]).as_ref(), Some(&ids[1]), "each names the other");
    assert_eq!(of(&ids[1]).as_ref(), Some(&ids[0]));
}

/// Each row of the payment list asks for its copies. Without the day range this
/// read every payment of the account each time: 3 seconds for 2300 payments.
#[test]
fn the_copy_check_reads_only_the_days_near_a_payment() {
    let v = saved_twice();
    let sql = format!(
        "EXPLAIN QUERY PLAN SELECT count(*) FROM txn t WHERE EXISTS ({})",
        pennywise_store::refund::copies_of_t_sql()
    );
    let mut st = v.v.main.prepare(&sql).unwrap();
    let plan: Vec<String> = st
        .query_map([], |r| r.get(3))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(
        plan.iter().any(|p| p.contains(
            "t2 USING INDEX txn_by_account (account_id=? AND booked_on>? AND booked_on<?)"
        )),
        "{plan:#?}"
    );
}

/// A bill of ₹4,320.40 on the first card, read on 10 Dec, and a savings account to pay it from.
fn with_a_bill(cards: &[&str], page_of: impl Fn(&mut ReadCard)) -> (V, String) {
    let mut v = vault("hdfc");
    let reads: Vec<Card> = cards
        .iter()
        .map(|e| {
            let mut p = page(e, 4_320_40, 0, 0, 4_320_40).unwrap();
            p.closes_on = Some("2026-12-01".into());
            p.due_on = Some("2026-12-20".into());
            p.statement_day = Some(1);
            page_of(&mut p);
            Card {
                ext_ref: e,
                lines: &[("2026-11-20", -4_320_40, "SHOES")],
                owed: 4_320_40,
                page: Some(p),
            }
        })
        .collect();
    v.fetch("2026-12-10", &reads);
    let bank = v
        .run(
            "account.create",
            json!({ "name": "Demo savings", "kind": "savings", "opening_date": "2026-11-01" }),
        )
        .unwrap()
        .1["id"]
        .as_str()
        .unwrap()
        .to_string();
    (v, bank)
}

impl V {
    fn pay(&mut self, bank: &str, day: &str, amount: i64, text: &str, note: &str) -> String {
        let id = self
            .run("txn.create", json!({ "account_id": bank, "booked_on": day, "direction": "out", "amount": format!("{}.{:02}", amount / 100, amount % 100), "text": text }))
            .unwrap()
            .1["id"]
            .as_str()
            .unwrap()
            .to_string();
        if !note.is_empty() {
            self.run("txn.note", json!({ "id": id, "note": note }))
                .unwrap();
        }
        self.run("transfer.scan", json!({ "all": true })).unwrap();
        id
    }
}

#[test]
fn a_bill_of_another_card_leaves_this_card_alone() {
    let (mut v, bank) = with_a_bill(&[ONE], |_| ());
    v.pay(
        &bank,
        "2026-12-11",
        3_000_00,
        "UPI/DR/123456789012/AMAZON PAY/YESB/x",
        "ICICI card bill",
    );
    assert_eq!(v.first("2026-12-12").0, 4_320_40);
    // The digits of a reference are not the digits of a card.
    let (mut v, bank) = with_a_bill(&[ONE, TWO], |_| ());
    let id = v.pay(
        &bank,
        "2026-12-11",
        3_000_00,
        "UPI/DR/123456900212/AMAZON PAY/YESB/x",
        "",
    );
    let one = v.cards("2026-12-12")[0].account_id.clone();
    v.run(
        "transfer.link",
        json!({ "out_txn_id": id, "kind": "card_bill", "card_id": one }),
    )
    .unwrap();
    let owed: Vec<i64> = v
        .cards("2026-12-12")
        .iter()
        .map(|c| c.parts.owed_minor)
        .collect();
    assert_eq!(owed, [1_320_40, 4_320_40]);
}

#[test]
fn another_card_means_no_card_of_the_app() {
    let (mut v, bank) = with_a_bill(&[ONE], |_| ());
    let id = v.pay(&bank, "2026-12-11", 4_320_40, "NETBANKING TRANSFER", "");
    v.run(
        "transfer.link",
        json!({ "out_txn_id": id, "kind": "card_bill", "card_id": "" }),
    )
    .unwrap();
    assert_eq!(v.first("2026-12-12").0, 4_320_40);
    assert_eq!(v.cards("2026-12-12")[0].statements[0].state, "not_paid");
}

#[test]
fn a_bill_paid_after_the_page_was_read_that_same_day_is_paid() {
    let pay = "UPI/DR/123456789012/AMAZON PAY/YESB/x";
    for day in ["2026-12-10", "2026-12-11"] {
        let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
        v.pay(&bank, day, 4_321_00, pay, "");
        let c = v.cards("2026-12-12").remove(0);
        assert_eq!((c.parts.left_minor, c.parts.cycle_minor), (0, 0), "{day}");
        assert_eq!(c.statements[0].state, "paid", "{day}");
        assert_eq!(c.bill.unwrap().paid_minor, 4_321_00, "{day}");
        v.first("2026-12-12"); // every page says the same
    }
    // The page has it already: it is counted once.
    let (mut v, bank) = with_a_bill(&[ONE], |p| {
        p.figures.credits = Some(1_000_00);
        p.last_payment = Some(1_000_00);
        p.last_payment_on = Some("2026-12-10".into());
    });
    let id = v.pay(&bank, "2026-12-10", 1_000_00, pay, "HDFC card bill");
    assert!(
        pennywise_store::transfer::went(&v.v.main)
            .unwrap()
            .contains_key(&id)
    );
    assert_eq!(v.first("2026-12-12").0, 4_320_40);
}

/// SBI's total moves first and its payments come later, or the other way: the larger one shows.
#[test]
fn an_sbi_card_shows_the_larger_of_its_total_and_its_payments() {
    let e = "sbi:card:9001";
    let read = |v: &mut V, day: &str, lines: Lines, owed: i64| {
        let mut p = page(e, owed, 0, 0, 0).unwrap();
        p.figures = BankFigures {
            outstanding: Some(owed),
            ..Default::default()
        };
        v.fetch(
            day,
            &[Card {
                ext_ref: e,
                lines,
                owed,
                page: Some(p),
            }],
        );
    };
    let mut v = vault("sbi");
    let tea = ("2026-12-02", -100_00, "TEA");
    read(&mut v, "2026-12-05", &[tea], 100_00);
    assert_eq!(v.first("2026-12-05").0, 100_00);
    // The total has a payment that the list does not have.
    read(&mut v, "2026-12-08", &[tea], 600_00);
    assert_eq!(v.first("2026-12-08").0, 600_00);
    // The list is ahead of the total.
    read(
        &mut v,
        "2026-12-09",
        &[tea, ("2026-12-08", -900_00, "SHOES")],
        600_00,
    );
    assert_eq!(v.first("2026-12-09").0, 1_000_00);
}

const BY_APP: &str = "UPI/DR/123456789012/AMAZON PAY/YESB/x";

fn bill_payments(v: &V) -> Vec<String> {
    let mut l: Vec<String> = pennywise_store::transfer::went(&v.v.main)
        .unwrap()
        .into_iter()
        .filter(|(_, w)| !w.other)
        .map(|(id, _)| id)
        .collect();
    l.sort();
    l
}

/// "Not a transfer" and "another card" leave the bill open for the payment that really paid it.
#[test]
fn a_payment_the_user_ruled_out_does_not_use_up_the_bill() {
    for away in [false, true] {
        let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
        let a = v.pay(&bank, "2026-12-11", 4_321_00, BY_APP, "");
        // The real one is here already: the answer alone must find it.
        let b = v.pay(
            &bank,
            "2026-12-13",
            4_321_00,
            "UPI/DR/123456789013/AMAZON PAY/YESB/x",
            "",
        );
        assert_eq!(bill_payments(&v), [a.as_str()]);
        let done = if away {
            v.run(
                "transfer.link",
                json!({ "out_txn_id": a, "kind": "card_bill", "card_id": "" }),
            )
        } else {
            let link: String =
                v.v.main
                    .query_row(
                        "SELECT id FROM transfer_link WHERE deleted_at IS NULL",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
            v.run("transfer.reject", json!({ "id": link }))
        };
        let (cmd, _) = done.unwrap();
        assert_eq!(bill_payments(&v), [b], "away {away}");
        assert_eq!(v.cards("2026-12-14")[0].statements[0].state, "paid");
        v.run("undo", json!({ "target": cmd })).unwrap();
        assert_eq!(bill_payments(&v), [a]);
    }
}

/// One payment pays the bill of one card, also when another card has a bill of the same amount.
#[test]
fn two_cards_with_the_same_bill_need_two_payments() {
    let (mut v, bank) = with_a_bill(&[ONE, TWO], |p| p.figures.credits = Some(0));
    v.pay(&bank, "2026-12-11", 4_321_00, BY_APP, "HDFC 9001");
    let states = |v: &V| -> Vec<String> {
        v.cards("2026-12-13")
            .iter()
            .map(|c| c.statements[0].state.clone())
            .collect()
    };
    assert_eq!(states(&v), ["paid", "not_paid"]);
    v.pay(
        &bank,
        "2026-12-12",
        4_321_00,
        "UPI/DR/123456789013/AMAZON PAY/YESB/x",
        "HDFC 9002",
    );
    assert_eq!(states(&v), ["paid", "paid"]);
}

#[test]
fn a_masked_number_in_the_text_names_the_card() {
    let (mut v, bank) = with_a_bill(&[ONE, TWO], |p| p.figures.credits = Some(0));
    v.pay(
        &bank,
        "2026-12-11",
        3_000_00,
        "IB BILLPAY DR-HDFCPE-552260XXXXXX9002",
        "HDFC card bill",
    );
    let owed: Vec<i64> = v
        .cards("2026-12-12")
        .iter()
        .map(|c| c.parts.owed_minor)
        .collect();
    assert_eq!(owed, [4_320_40, 1_320_40]);
}

/// The page's last payment is a month old: today's payment of the same amount is another one.
#[test]
fn the_same_amount_as_last_month_still_pays_this_bill() {
    let (mut v, bank) = with_a_bill(&[ONE], |p| {
        p.figures.credits = Some(0);
        p.last_payment = Some(4_321_00);
        p.last_payment_on = Some("2026-11-10".into());
    });
    v.pay(&bank, "2026-12-10", 4_321_00, BY_APP, "");
    let c = v.cards("2026-12-12").remove(0);
    assert_eq!(
        (c.parts.left_minor, c.statements[0].state.as_str()),
        (0, "paid")
    );
}

/// SBI's page as it is read: the total is of the hour of the fetch (`day`), its date is the one of the newest row.
fn sbi_page(v: &mut V, day: &str, as_of: &str, lines: Lines, owed: i64, bill: (i64, &str, &str)) {
    let e = "sbi:card:9001";
    let mut p = page(e, owed, 0, 0, bill.0).unwrap();
    p.figures = BankFigures {
        outstanding: Some(owed),
        statement: Some(bill.0),
        ..Default::default()
    };
    p.closes_on = Some(bill.1.into());
    p.due_on = Some(bill.2.into());
    let read = Read {
        accounts: vec![ReadAccount {
            ext_ref: e.into(),
            kind: "credit_card".into(),
            last4: Some("9001".into()),
            name: "SBI card".into(),
            network: None,
            quiet: true,
        }],
        lines: lines
            .iter()
            .enumerate()
            .map(|(i, (d, a, t))| ReadLine {
                ext_ref: e.into(),
                posted_on: (*d).into(),
                text: (*t).into(),
                amount_minor: *a,
                balance_minor: None,
                ordinal: i as i64,
            })
            .collect(),
        balances: vec![ReadBalance {
            ext_ref: e.into(),
            as_of: as_of.into(),
            amount_minor: -owed,
        }],
        cards: vec![p],
        notes: vec![],
    };
    let id = format!("s{}", N.fetch_add(1, Ordering::SeqCst));
    let conn = v.conn.clone();
    let meta = CmdMeta {
        cmd_id: &id,
        name: "import.commit",
        args: &json!({ "connector_id": conn }),
        client: "fetcher",
    };
    bank::commit(
        &mut v.v.main,
        &meta,
        &conn,
        &format!("{day}T10:00:00Z"),
        &read,
    )
    .unwrap();
}

/// A bill paid from savings never comes back as owed: not when the next bill closes, and not
/// twice off when SBI's total has it already.
#[test]
fn an_sbi_bill_paid_from_savings_counts_once() {
    const NOV: (i64, &str, &str) = (5_000_00, "2026-11-12", "2026-12-10");
    const DEC: (i64, &str, &str) = (1_000_00, "2026-12-12", "2027-01-01");
    let shoes = ("2026-11-05", -5_000_00, "SHOES");
    let tea = ("2026-12-02", -1_000_00, "TEA SET");
    for pay_day in ["2026-12-08", "2026-12-11"] {
        for as_of in ["2026-12-02", "2026-12-12"] {
            let mut v = vault("sbi");
            sbi_page(&mut v, "2026-11-20", "2026-11-05", &[shoes], 5_000_00, NOV);
            let bank = v
                .run(
                    "account.create",
                    json!({ "name": "Demo savings", "kind": "savings", "opening_date": "2026-11-01" }),
                )
                .unwrap()
                .1["id"]
                .as_str()
                .unwrap()
                .to_string();
            v.pay(&bank, pay_day, 5_000_00, "SBI CARD PAYMENT", "");
            // ₹500 more than the list shows.
            sbi_page(&mut v, "2026-12-12", as_of, &[shoes, tea], 1_500_00, NOV);
            assert_eq!(v.first("2026-12-12").0, 1_500_00, "{pay_day} {as_of}");
            sbi_page(&mut v, "2026-12-13", as_of, &[shoes, tea], 1_000_00, DEC);
            assert_eq!(v.first("2026-12-13").0, 1_000_00, "{pay_day} {as_of}");
        }
    }
}

/// The words of a note, and a shop whose address holds the name of an app.
#[test]
fn what_makes_a_payment_a_card_bill() {
    let shop = "UPI-TEA STALL-PAYTM-78234@PTYBL-YESB0PTMUPI-123456789012-UPI";
    for (text, note, amount, is) in [
        (BY_APP, "HDFC card bill", 3_000_00, true),
        (BY_APP, "HDFC business card bill", 3_000_00, true),
        (BY_APP, "HDFC card bill ID 4432", 3_000_00, true),
        (BY_APP, "HDFC card bill, travel", 3_000_00, true),
        (BY_APP, "HDFC gift card bill", 3_000_00, false),
        (BY_APP, "business card bill", 3_000_00, false),
        (shop, "", 4_321_00, false),
    ] {
        let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
        v.pay(&bank, "2026-12-11", amount, text, note);
        assert_eq!(bill_payments(&v).len() == 1, is, "{note} {text}");
    }
}

const AGAIN: &str = "UPI/DR/123456789013/AMAZON PAY/YESB/x";

fn link_of(v: &V, txn: &str) -> String {
    v.v.main
        .query_row(
            "SELECT id FROM transfer_link WHERE deleted_at IS NULL AND out_txn_id = ?1",
            [txn],
            |r| r.get(0),
        )
        .unwrap()
}

fn savings(v: &mut V) -> String {
    let args = json!({ "name": "Demo savings", "kind": "savings", "opening_date": "2026-11-01" });
    v.run("account.create", args).unwrap().1["id"]
        .as_str()
        .unwrap()
        .to_string()
}

/// The user's link for this month does not take last month's bill, of the same amount, from the
/// payment that paid it.
#[test]
fn the_same_bill_two_months_running() {
    let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
    let card = v.cards("2026-12-05")[0].account_id.clone();
    let nov = json!({ "account_id": card, "closes_on": "2026-11-01", "due_on": "2026-11-21", "amount_minor": 4_320_40 });
    v.run("card.statement_set", nov).unwrap();
    let a = v.pay(&bank, "2026-11-10", 4_321_00, BY_APP, "");
    let b = v.pay(&bank, "2026-12-03", 4_321_00, "NETBANKING TRANSFER", "");
    v.run(
        "transfer.link",
        json!({ "out_txn_id": b, "kind": "card_bill", "card_id": card }),
    )
    .unwrap();
    let mut both = vec![a, b];
    both.sort();
    assert_eq!(bill_payments(&v), both);
    let c = v.cards("2026-12-05").remove(0);
    let nov = c.statements.iter().find(|s| s.closes_on == "2026-11-01");
    assert_eq!(nov.unwrap().state, "paid");
}

/// "Not a transfer", then a fetch with the card's own line: the line goes to the payment that is
/// left, and the answer can still be taken back.
#[test]
fn an_answer_can_be_undone_after_the_next_fetch() {
    for away in [false, true] {
        let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
        let a = v.pay(&bank, "2026-12-11", 4_321_00, BY_APP, "");
        let b = v.pay(&bank, "2026-12-13", 4_321_00, AGAIN, "");
        let (cmd, _) = if away {
            let args = json!({ "out_txn_id": a, "kind": "card_bill", "card_id": "" });
            v.run("transfer.link", args).unwrap()
        } else {
            let id = link_of(&v, &a);
            v.run("transfer.reject", json!({ "id": id })).unwrap()
        };
        let lines = &[
            ("2026-11-20", -4_320_40, "SHOES"),
            ("2026-12-13", 4_321_00, "PAYMENT RECEIVED BBPS"),
        ];
        v.fetch(
            "2026-12-14",
            &[Card {
                ext_ref: ONE,
                lines,
                owed: -60,
                page: None,
            }],
        );
        let paired = |v: &V, id: &str| -> bool {
            v.v.main
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM transfer_link WHERE deleted_at IS NULL AND state = 'linked' \
                     AND out_txn_id = ?1 AND in_txn_id IS NOT NULL)",
                    [id],
                    |r| r.get(0),
                )
                .unwrap()
        };
        assert!(paired(&v, &b), "away {away}");
        v.run("undo", json!({ "target": cmd })).unwrap();
        let ruled: i64 = v
            .v
            .main
            .query_row(
                "SELECT count(*) FROM transfer_link WHERE deleted_at IS NULL AND source = 'user'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ruled, 0, "away {away}");
    }
}

/// The first total had the payment off already: the starting balance holds it, for good.
#[test]
fn an_sbi_payment_before_the_first_fetch_is_not_taken_off_again() {
    const NOV: (i64, &str, &str) = (5_000_00, "2026-11-12", "2026-12-02");
    const DEC: (i64, &str, &str) = (100_00, "2026-12-12", "2027-01-01");
    let shoes = ("2026-11-05", -5_000_00, "SHOES");
    let tea = ("2026-12-02", -100_00, "TEA");
    let bag = ("2026-12-14", -900_00, "BAG");
    let mut v = vault("sbi");
    let bank = savings(&mut v);
    sbi_page(&mut v, "2026-11-25", "2026-11-05", &[shoes], 0, NOV);
    v.pay(&bank, "2026-11-20", 5_000_00, "SBI CARD PAYMENT", "");
    let list = &[shoes, tea, bag];
    sbi_page(&mut v, "2026-12-15", "2026-12-14", list, 100_00, DEC);
    // The list is ahead of the total: the larger one shows.
    assert_eq!(v.first("2026-12-15").0, 1_000_00);
}

/// Two part payments of the same amount, and the card shows one of them so far.
#[test]
fn one_line_of_the_card_stands_for_one_payment() {
    const NOV: (i64, &str, &str) = (5_000_00, "2026-11-12", "2026-12-10");
    let shoes = ("2026-11-05", -5_000_00, "SHOES");
    let mut v = vault("sbi");
    let bank = savings(&mut v);
    sbi_page(&mut v, "2026-11-20", "2026-11-05", &[shoes], 5_000_00, NOV);
    v.pay(&bank, "2026-12-08", 2_000_00, "SBI CARD PAYMENT A", "");
    v.pay(&bank, "2026-12-09", 2_000_00, "SBI CARD PAYMENT B", "");
    let list = &[shoes, ("2026-12-08", 2_000_00, "PAYMENT RECEIVED")];
    sbi_page(&mut v, "2026-12-10", "2026-12-08", list, 1_000_00, NOV);
    let c = v.cards("2026-12-10").remove(0);
    assert_eq!(
        (c.parts.owed_minor, c.parts.left_minor),
        (1_000_00, 1_000_00)
    );
}

/// A bill paid in a locked month is paid: the next payment of that amount is not for it.
#[test]
fn a_bill_paid_in_a_locked_month_stays_paid() {
    let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
    let a = v.pay(&bank, "2026-12-05", 4_321_00, BY_APP, "");
    let lock = json!({ "account_id": bank, "up_to": "2026-12-06", "balance_minor": -4_321_00 });
    v.run("account.reconcile", lock).unwrap();
    v.pay(&bank, "2026-12-11", 4_321_00, AGAIN, "");
    assert_eq!(bill_payments(&v), [a]);
}

/// The answer to one payment, and then an answer to another: the first can still be taken back.
#[test]
fn undo_of_a_link_leaves_a_later_answer() {
    let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
    let mut other = |amount: &str, text: &str| {
        let args = json!({ "account_id": bank, "booked_on": "2026-12-09", "direction": "out", "amount": amount, "text": text });
        v.run("txn.create", args).unwrap().1["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let x = other("700.00", "IMPS P2A 88");
    let y = other("800.00", "UPI/DR/123456789013/CRED CLUB/YESB/x");
    let args = json!({ "out_txn_id": x, "kind": "own" });
    let (cmd, _) = v.run("transfer.link", args).unwrap();
    let id = link_of(&v, &y);
    v.run("transfer.confirm", json!({ "id": id })).unwrap();
    v.run("undo", json!({ "target": cmd })).unwrap();
    let (left, state): (String, String) =
        v.v.main
            .query_row(
                "SELECT out_txn_id, state FROM transfer_link WHERE deleted_at IS NULL",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
    assert_eq!((left, state.as_str()), (y, "linked"));
}

const PAGE_NOV: (i64, &str, &str) = (5_000_00, "2026-11-12", "2026-12-10");
const BOOTS: (&str, i64, &str) = ("2026-11-05", -5_000_00, "SHOES");

/// An SBI card with a bill of ₹5,000, and savings to pay it from.
fn sbi_bill(first: &str) -> (V, String) {
    let mut v = vault("sbi");
    let bank = savings(&mut v);
    sbi_page(&mut v, first, "2026-11-05", &[BOOTS], 5_000_00, PAGE_NOV);
    (v, bank)
}

/// Only a sure payment takes the card's line: a guess must not make the bill look paid.
#[test]
fn a_guess_does_not_take_the_line_of_the_card() {
    let (mut v, bank) = sbi_bill("2026-11-20");
    v.pay(
        &bank,
        "2026-12-07",
        2_500_00,
        "NETBANKING TRANSFER",
        "credit card",
    );
    v.pay(&bank, "2026-12-08", 2_500_00, "SBI CARD PAYMENT", "");
    let list = &[BOOTS, ("2026-12-08", 2_500_00, "PAYMENT RECEIVED")];
    sbi_page(&mut v, "2026-12-10", "2026-12-08", list, 2_500_00, PAGE_NOV);
    let c = v.cards("2026-12-12").remove(0);
    let b = &c.statements[0];
    assert_eq!((b.left_minor, b.state.as_str()), (2_500_00, "overdue"));
    assert_eq!(c.parts.owed_minor, 2_500_00);
}

/// One line between two payments, near to both: it stands for one of them.
#[test]
fn a_line_near_two_payments_stands_for_one() {
    let (mut v, bank) = sbi_bill("2026-11-20");
    v.pay(&bank, "2026-12-04", 2_000_00, "SBI CARD PAYMENT", "");
    v.pay(&bank, "2026-12-08", 2_000_00, "SBI CARD PAYMENT", "");
    let list = &[BOOTS, ("2026-12-06", 2_000_00, "PAYMENT RECEIVED")];
    sbi_page(&mut v, "2026-12-10", "2026-12-06", list, 1_000_00, PAGE_NOV);
    let c = v.cards("2026-12-10").remove(0);
    assert_eq!(
        (c.parts.owed_minor, c.parts.left_minor),
        (1_000_00, 1_000_00)
    );
}

/// The card is added and its bill paid on the same day, or a vault from before `first_on`.
#[test]
fn an_sbi_bill_paid_on_the_day_of_the_first_fetch() {
    for old in [false, true] {
        let (mut v, bank) = sbi_bill("2026-11-25");
        if old {
            for q in [
                "UPDATE setting SET deleted_at = '2026-11-25' WHERE key LIKE 'card.state.%'",
                "UPDATE balance_reading SET created_at = '2026-11-25T08:00:00.000Z'",
            ] {
                v.v.main.execute(q, []).unwrap();
            }
        }
        v.pay(&bank, "2026-11-25", 5_000_00, "SBI CARD PAYMENT", "");
        sbi_page(&mut v, "2026-11-28", "2026-11-05", &[BOOTS], 0, PAGE_NOV);
        assert_eq!(v.first("2026-11-28").0, 0, "old {old}");
        const DEC: (i64, &str, &str) = (100_00, "2026-12-12", "2027-01-01");
        let list = &[BOOTS, ("2026-12-14", -900_00, "BAG")];
        sbi_page(&mut v, "2026-12-15", "2026-12-14", list, 900_00, DEC);
        assert_eq!(v.first("2026-12-15").0, 900_00, "old {old}");
    }
}

/// A payment that is taken out pays no bill any more.
#[test]
fn a_bill_of_a_removed_payment_is_open_for_the_next() {
    let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
    let card = v.cards("2026-12-05")[0].account_id.clone();
    let a = v.pay(&bank, "2026-12-11", 4_321_00, BY_APP, "");
    let args = json!({ "out_txn_id": a, "kind": "card_bill", "card_id": card });
    v.run("transfer.link", args).unwrap();
    v.run("txn.void", json!({ "id": a })).unwrap();
    v.pay(&bank, "2026-12-13", 4_321_00, AGAIN, "");
    let c = v.cards("2026-12-14").remove(0);
    assert_eq!(c.statements[0].state, "paid");
}

/// November's bill is paid late and December's in time: each payment has its bill.
#[test]
fn a_late_payment_leaves_the_next_bill_open() {
    let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
    let card = v.cards("2026-12-05")[0].account_id.clone();
    let nov = json!({ "account_id": card, "closes_on": "2026-11-01", "due_on": "2026-11-21", "amount_minor": 4_320_40 });
    v.run("card.statement_set", nov).unwrap();
    let mut both = vec![
        v.pay(&bank, "2026-12-02", 4_321_00, BY_APP, ""),
        v.pay(&bank, "2026-12-18", 4_321_00, AGAIN, ""),
    ];
    both.sort();
    assert_eq!(bill_payments(&v), both);
    // What was left of November went into December's bill, and that one is paid.
    let c = v.cards("2026-12-19").remove(0);
    let states: Vec<&str> = c.statements.iter().map(|s| s.state.as_str()).collect();
    assert_eq!(states, ["paid", "paid"]);
}

/// The second payment was there already when the first one is removed.
#[test]
fn a_removed_payment_leaves_its_bill_to_the_other_at_once() {
    let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
    let a = v.pay(&bank, "2026-12-11", 4_321_00, BY_APP, "");
    let b = v.pay(&bank, "2026-12-13", 4_321_00, AGAIN, "");
    assert_eq!(bill_payments(&v), [a.as_str()]);
    let (cmd, _) = v.run("txn.void", json!({ "id": a })).unwrap();
    let live: Vec<String> = bill_payments(&v).into_iter().filter(|i| *i != a).collect();
    assert_eq!(live, [b]);
    v.run("undo", json!({ "target": cmd })).unwrap();
}

const WITH_LINE: Lines = &[
    ("2026-11-20", -4_320_40, "SHOES"),
    ("2026-12-13", 4_321_00, "PAYMENT RECEIVED BBPS"),
];

fn with_line(v: &mut V) {
    let read = Card {
        ext_ref: ONE,
        lines: WITH_LINE,
        owed: -60,
        page: None,
    };
    v.fetch("2026-12-14", &[read]);
}

/// The answer can be taken back when the app gave the card's line to another payment, and when a
/// fetch put that line to the answer itself.
#[test]
fn undo_of_an_answer_gets_the_line_of_the_card_back() {
    let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
    let a = v.pay(&bank, "2026-12-12", 4_321_00, "NETBANKING TRANSFER", "");
    with_line(&mut v);
    let line: String =
        v.v.main
            .query_row("SELECT id FROM txn WHERE amount_minor = 432100", [], |r| {
                r.get(0)
            })
            .unwrap();
    let pair = json!({ "out_txn_id": a, "in_txn_id": line, "kind": "card_bill" });
    v.run("transfer.link", pair).unwrap();
    let away = json!({ "out_txn_id": a, "kind": "card_bill", "card_id": "" });
    let (cmd, _) = v.run("transfer.link", away).unwrap();
    v.pay(&bank, "2026-12-13", 4_321_00, AGAIN, "");
    v.run("undo", json!({ "target": cmd })).unwrap();
    let out: String =
        v.v.main
            .query_row(
                "SELECT out_txn_id FROM transfer_link WHERE deleted_at IS NULL AND in_txn_id = ?1",
                [&line],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(out, a);

    let (mut v, bank) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
    let card = v.cards("2026-12-05")[0].account_id.clone();
    let a = v.pay(&bank, "2026-12-12", 4_321_00, "NETBANKING TRANSFER", "");
    let args = json!({ "out_txn_id": a, "kind": "card_bill", "card_id": card });
    let (cmd, _) = v.run("transfer.link", args).unwrap();
    with_line(&mut v);
    v.run("undo", json!({ "target": cmd })).unwrap();
}

/// The starting balance holds each payment up to the hour its figure was read, and no later one.
/// SBI's own day of the figure is only the one of its newest row.
#[test]
fn an_sbi_figure_the_user_took_holds_the_payments_before_it() {
    let bag = ("2026-12-10", -900_00, "BAG");
    let mut v = vault("sbi");
    let bank = savings(&mut v);
    v.pay(&bank, "2026-11-15", 2_000_00, "SBI CARD PAYMENT", "");
    sbi_page(
        &mut v,
        "2026-11-20",
        "2026-11-05",
        &[BOOTS],
        3_000_00,
        PAGE_NOV,
    );
    v.pay(&bank, "2026-12-08", 1_000_00, "SBI CARD PAYMENT", "");
    sbi_page(
        &mut v,
        "2026-12-09",
        "2026-11-05",
        &[BOOTS],
        2_100_00,
        PAGE_NOV,
    );
    let id = v.cards("2026-12-09")[0].account_id.clone();
    v.run("card.accept_bank", json!({ "account_id": id }))
        .unwrap();
    let list = &[BOOTS, bag];
    sbi_page(&mut v, "2026-12-11", "2026-12-10", list, 2_100_00, PAGE_NOV);
    assert_eq!(v.first("2026-12-11").0, 3_000_00);
}

/// Paid in the morning, first fetch at noon, and more is owed than that payment.
#[test]
fn an_sbi_payment_of_the_first_day_that_the_total_has() {
    let tv = ("2026-11-20", -8_000_00, "TV");
    let mut v = vault("sbi");
    let bank = savings(&mut v);
    v.pay(&bank, "2026-11-25", 5_000_00, "SBI CARD PAYMENT", "");
    sbi_page(
        &mut v,
        "2026-11-25",
        "2026-11-20",
        &[BOOTS, tv],
        8_000_00,
        PAGE_NOV,
    );
    let list = &[BOOTS, tv, ("2026-11-27", -900_00, "BAG")];
    sbi_page(&mut v, "2026-11-28", "2026-11-27", list, 8_000_00, PAGE_NOV);
    assert_eq!(v.first("2026-11-28").0, 8_900_00);
}

/// The line of a later payment is not for one that the first total had already.
#[test]
fn a_line_is_not_for_a_payment_the_first_total_had() {
    let mut v = vault("sbi");
    let bank = savings(&mut v);
    v.pay(&bank, "2026-11-24", 2_000_00, "SBI CARD PAYMENT", "");
    sbi_page(
        &mut v,
        "2026-11-25",
        "2026-11-05",
        &[BOOTS],
        3_000_00,
        PAGE_NOV,
    );
    v.pay(&bank, "2026-11-27", 2_000_00, "SBI CARD PAYMENT", "");
    let list = &[
        BOOTS,
        ("2026-11-27", 2_000_00, "PAYMENT RECEIVED"),
        ("2026-11-27", -900_00, "BAG"),
    ];
    sbi_page(&mut v, "2026-11-28", "2026-11-27", list, 1_000_00, PAGE_NOV);
    assert_eq!(v.first("2026-11-28").0, 1_900_00);
}

/// Payments around the hour of the figure behind the starting balance: a later total of the bank
/// tells which ones that figure had. (payments before it, its total, payments after it, the next
/// total, and what is owed when a new spend of ₹900 is listed before the total has it)
#[test]
fn the_next_total_tells_what_the_first_one_had() {
    type Pays = &'static [(&'static str, i64)];
    let cases: &[(Pays, i64, Pays, i64)] = &[
        (
            &[("2026-11-20", 2_000_00)],
            3_000_00,
            &[("2026-11-25", 1_500_00)],
            1_500_00,
        ),
        (&[], 3_000_00, &[("2026-11-25", 1_500_00)], 1_500_00),
        (
            &[("2026-11-20", 2_000_00)],
            3_000_00,
            &[("2026-11-25", 2_000_00)],
            1_000_00,
        ),
        (
            &[("2026-11-25", 2_000_00)],
            3_000_00,
            &[("2026-11-25", 1_000_00)],
            2_000_00,
        ),
        // The bank had not counted it at the first fetch.
        (&[("2026-11-24", 2_000_00)], 5_000_00, &[], 3_000_00),
        // The bill rounded up to the rupee.
        (&[], 5_000_00, &[("2026-11-25", 5_000_50)], 0),
    ];
    for (n, (before, first, after, next)) in cases.iter().enumerate() {
        let mut v = vault("sbi");
        let bank = savings(&mut v);
        for (day, m) in *before {
            v.pay(&bank, day, *m, "SBI CARD PAYMENT", "");
        }
        sbi_page(
            &mut v,
            "2026-11-25",
            "2026-11-05",
            &[BOOTS],
            *first,
            PAGE_NOV,
        );
        for (day, m) in *after {
            v.pay(&bank, day, *m, "SBI CARD PAYMENT", "");
        }
        sbi_page(
            &mut v,
            "2026-11-28",
            "2026-11-05",
            &[BOOTS],
            *next,
            PAGE_NOV,
        );
        assert_eq!(v.first("2026-11-28").0, *next, "case {n}");
        let list = &[BOOTS, ("2026-11-29", -900_00, "BAG")];
        sbi_page(&mut v, "2026-11-30", "2026-11-29", list, *next, PAGE_NOV);
        let owed = v.first("2026-11-30").0;
        assert!((owed - next - 900_00).abs() < 1_00, "case {n}: {owed}");
    }
}

/// The user took the bank's figure while a payment was still on its way to the bank.
#[test]
fn a_payment_on_its_way_when_the_user_took_the_figure() {
    for accepted_before in [false, true] {
        let mut v = vault("sbi");
        let bank = savings(&mut v);
        sbi_page(
            &mut v,
            "2026-11-20",
            "2026-11-05",
            &[BOOTS],
            5_000_00,
            PAGE_NOV,
        );
        v.pay(&bank, "2026-12-08", 2_000_00, "SBI CARD PAYMENT", "");
        sbi_page(
            &mut v,
            "2026-12-09",
            "2026-11-05",
            &[BOOTS],
            5_100_00,
            PAGE_NOV,
        );
        let id = v.cards("2026-12-09")[0].account_id.clone();
        v.run("card.accept_bank", json!({ "account_id": id }))
            .unwrap();
        if accepted_before {
            // An older version kept no day of the figure, only when it was saved.
            for q in [
                "UPDATE balance_reading SET created_at = '2026-12-09T08:00:00.000Z' \
                 WHERE created_at = (SELECT max(created_at) FROM balance_reading)",
                "UPDATE setting SET value = json_set(json_remove(value, '$.opened_on'), \
                 '$.opened_by[1]', '2026-12-09T08:00:00.000Z') WHERE key LIKE 'card.state.%'",
            ] {
                v.v.main.execute(q, []).unwrap();
            }
        }
        sbi_page(
            &mut v,
            "2026-12-11",
            "2026-11-05",
            &[BOOTS],
            3_100_00,
            PAGE_NOV,
        );
        assert_eq!(v.first("2026-12-11").0, 3_100_00);
    }
}

#[test]
fn a_removed_payment_that_the_user_linked_gives_its_line_back() {
    let mut v = vault("sbi");
    let bank = savings(&mut v);
    sbi_page(
        &mut v,
        "2026-11-20",
        "2026-11-05",
        &[BOOTS],
        5_000_00,
        PAGE_NOV,
    );
    let a = v.pay(&bank, "2026-12-08", 2_000_00, "SBI CARD PAYMENT", "");
    let got = ("2026-12-08", 2_000_00, "PAYMENT RECEIVED");
    sbi_page(
        &mut v,
        "2026-12-10",
        "2026-12-08",
        &[BOOTS, got],
        3_000_00,
        PAGE_NOV,
    );
    let id = link_of(&v, &a);
    v.run(
        "transfer.set_kind",
        json!({ "id": id, "kind": "card_bill" }),
    )
    .unwrap();
    v.pay(&bank, "2026-12-09", 2_000_00, "SBI CARD PAYMENT AGAIN", "");
    v.run("txn.void", json!({ "id": a })).unwrap();
    let list = &[BOOTS, got, ("2026-12-11", -900_00, "BAG")];
    sbi_page(&mut v, "2026-12-12", "2026-12-11", list, 3_000_00, PAGE_NOV);
    assert_eq!(v.first("2026-12-12").0, 3_900_00);
}

#[test]
fn a_next_bill_of_nothing_settles_the_one_before() {
    let (mut v, _) = with_a_bill(&[ONE], |p| p.figures.credits = Some(0));
    let card = v.cards("2026-12-05")[0].account_id.clone();
    for amount in [0i64, -50_00] {
        v.run(
            "card.statement_set",
            json!({ "account_id": card, "closes_on": "2027-01-01", "due_on": "2027-01-20", "amount_minor": amount }),
        )
        .unwrap();
        assert_eq!(v.cards("2027-01-05")[0].statements[1].state, "paid");
    }
}

/// A page of the first card's bill of ₹4,320.40, read on `day`.
fn bill_read(v: &mut V, day: &str, owed: i64, lines: Lines, page_of: impl Fn(&mut ReadCard)) {
    let mut p = page(ONE, owed, 0, 0, 4_320_40).unwrap();
    p.closes_on = Some("2026-12-01".into());
    p.due_on = Some("2026-12-20".into());
    p.statement_day = Some(1);
    page_of(&mut p);
    let card = Card {
        ext_ref: ONE,
        lines,
        owed,
        page: Some(p),
    };
    v.fetch(day, &[card]);
}

const BILLED: (&str, i64, &str) = ("2026-11-20", -4_320_40, "SHOES");

/// A payment from another bank comes off what a card owes one time, whatever the order in which the
/// bank's total, the rest of its page, the card's own list and the other account show it.
#[test]
fn a_bill_payment_comes_off_once_in_every_order() {
    let paid = 4_321_00;
    // What the page says beside its total: credits, not settled, last payment.
    let old = Some((4_100_00, "2026-11-10"));
    let new = Some((paid, "2026-12-10"));
    let pages = [
        // The total does not have the payment.
        (false, None, Some(0), old),
        (false, Some(0), Some(0), None),
        (false, Some(0), Some(0), old),
        // It has it, and the page says so in one place, in all, or nowhere yet.
        (true, Some(paid), Some(0), new),
        (true, Some(paid), Some(0), old),
        (true, Some(0), Some(0), new),
        (true, Some(0), Some(0), old),
        (true, Some(0), Some(0), None),
        (true, None, None, old),
        (true, Some(0), Some(-paid), old), // a payment in process
        (true, Some(0), Some(-paid), None),
    ];
    // One vault for each case: side by side, or it takes a minute.
    let ways = [
        (0, "2026-12-10"),
        (0, "2026-12-11"),
        (9_000_00, "2026-12-10"),
        (9_000_00, "2026-12-11"),
    ];
    let try_all = |(spent, day): (i64, &str)| {
        let mut wrong = Vec::new();
        for (has, credits, unsettled, last) in pages {
            for listed in [false, true] {
                if listed && spent > 0 {
                    continue; // the list has it: the same with or without a spend
                }
                let (mut v, bank) = with_a_bill(&[ONE], |_| ());
                let left = if has { -60 } else { 4_320_40 };
                // A spend of this cycle that is in the total must not hide the payment.
                let lamp = ("2026-12-05", -spent, "LAMP");
                let lines: &[_] = if spent > 0 {
                    &[BILLED, lamp]
                } else {
                    &[BILLED]
                };
                bill_read(&mut v, "2026-12-10", left + spent, lines, |p| {
                    p.figures.purchases = Some(spent);
                    p.figures.credits = credits;
                    p.figures.unsettled = unsettled;
                    p.last_payment = last.map(|l| l.0);
                    p.last_payment_on = last.map(|l| l.1.into());
                });
                v.pay(&bank, day, paid, BY_APP, "");
                if listed {
                    let mut lines = lines.to_vec();
                    lines.push(("2026-12-11", paid, "PAYMENT RECEIVED"));
                    bill_read(&mut v, "2026-12-12", spent - 60, &lines, |p| {
                        p.figures.purchases = Some(spent);
                        p.figures.credits = Some(paid);
                    });
                }
                let c = v.cards("2026-12-12").remove(0);
                let (owed, state) = (c.parts.owed_minor, &c.statements[0].state);
                if (owed - spent).abs() >= 100 || state != "paid" {
                    wrong.push(format!(
                        "has {has} credits {credits:?} unsettled {unsettled:?} last {last:?} spent {spent} {day} listed {listed}: owed {owed} {state}"
                    ));
                }
            }
        }
        wrong
    };
    // The payer's bank gives the payment the same day, or the next.
    let wrong: Vec<String> = std::thread::scope(|s| {
        let runs = ways.map(|w| s.spawn(move || try_all(w)));
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A credit as large as the bill that the bank does not show is told, not just shown.
#[test]
fn a_credit_as_large_as_the_bill_is_in_doubt() {
    let paid = 4_321_00;
    let (mut v, bank) = with_a_bill(&[ONE], |_| ());
    bill_read(&mut v, "2026-12-10", -60, &[BILLED], |_| ());
    let mut ids = vec![v.pay(&bank, "2026-12-10", paid, BY_APP, "")];
    let c = v.cards("2026-12-12").remove(0);
    assert_eq!((c.parts.owed_minor, c.credit_in_doubt), (-60, false));
    // The same bill paid again after that: the money is there, and it is said.
    let again = "UPI/DR/123456789013/AMAZON PAY/YESB/x";
    ids.push(v.pay(&bank, "2026-12-11", paid, again, ""));
    for id in ids {
        let to = json!({ "out_txn_id": id, "kind": "card_bill", "card_id": c.account_id });
        v.run("transfer.link", to).unwrap();
    }
    let c = v.cards("2026-12-12").remove(0);
    assert_eq!((c.parts.owed_minor, c.credit_in_doubt), (-60 - paid, true));
}

/// Paid to the first card from another account.
fn pay_card(v: &mut V, bank: &str, day: &str, amount: i64) {
    let n = N.fetch_add(1, Ordering::SeqCst);
    let id = v.pay(bank, day, amount, &format!("NETBANKING {n:012}"), "");
    let card = v.cards(day)[0].account_id.clone();
    let to = json!({ "out_txn_id": id, "kind": "card_bill", "card_id": card });
    v.run("transfer.link", to).unwrap();
}

type OneRead = (
    &'static str,
    Vec<(&'static str, i64, &'static str)>,
    ReadCard,
);

/// One card that a page of any bank was read for, and what was paid after or around it.
struct Case {
    name: &'static str,
    bank: &'static str,
    /// Each read: its day, the card's lines, the page.
    reads: Vec<OneRead>,
    paid: Vec<(&'static str, i64)>,
    owed: i64,
    left: i64,
    state: &'static str,
    /// The day of the payment the user is told about, when nothing tells.
    doubt: Option<&'static str>,
}

/// A page with a bill of 1-Dec (0: none), and its figures.
fn read_of(ext_ref: &str, bill: i64, figures: BankFigures) -> ReadCard {
    ReadCard {
        ext_ref: ext_ref.into(),
        figures: BankFigures {
            statement: Some(bill).filter(|b| *b > 0),
            ..figures
        },
        statement_day: Some(1),
        closes_on: Some("2026-12-01".into()),
        due_on: Some("2026-12-20".into()),
        ..Default::default()
    }
}

/// The payer's bank and the card's bank do not book a payment on one day. The bank's own total is
/// right until its figures prove that a payment came after it.
#[test]
fn only_a_proof_takes_a_payment_off_the_banks_total() {
    let total = |owed: i64| BankFigures {
        outstanding: Some(owed),
        ..Default::default()
    };
    let split = |owed: i64, unsettled: i64, purchases: i64| BankFigures {
        outstanding: Some(owed),
        unsettled: Some(unsettled),
        purchases: Some(purchases),
        credits: Some(0),
        ..Default::default()
    };
    const SBI: &str = "sbi:card:9001";
    const BILL: i64 = 4_320_40;
    let spend = |amount: i64| ("2026-12-05", -amount, "LAMP");
    let shoes = |amount: i64| ("2026-11-20", -amount, "SHOES");
    // Two reads: the first one makes the starting balance, days before any payment.
    let two = |ext: &str, bill: i64, lines: Vec<_>, last: BankFigures| {
        let first = read_of(ext, bill, total(bill));
        let shoes = ("2026-11-20", -bill, "SHOES");
        let mut then = vec![shoes];
        then.extend(lines);
        vec![
            ("2026-12-01", vec![shoes], first),
            ("2026-12-10", then, read_of(ext, bill, last)),
        ]
    };
    let guessed = |owed: i64| {
        let mut reads = two(IC, 1_000_00, vec![], total(owed));
        reads[1].2.estimated = true;
        reads
    };
    let unlisted_bill = |owed: i64| {
        let mut reads = two(IC, 1_000_00, vec![], total(owed));
        (reads[1].2.closes_on, reads[1].2.due_on) = (None, None);
        reads[1].2.figures.statement = None;
        reads
    };
    let case = |name, bank, reads, paid: &[(&'static str, i64)], owed, left, state| Case {
        name,
        bank,
        reads,
        paid: paid.to_vec(),
        owed,
        left,
        state,
        doubt: None,
    };
    const NEXT: &str = "2026-12-11";
    let cases = vec![
        // 1: more was paid than the total says.
        case(
            "1 sbi overpaid",
            "sbi",
            two(SBI, 5_000_00, vec![], total(5_000_00)),
            &[(NEXT, 5_100_00)],
            -100_00,
            0,
            "paid",
        ),
        case(
            "1 sbi overpaid, one read",
            "sbi",
            vec![(
                "2026-12-10",
                vec![shoes(5_000_00)],
                read_of(SBI, 5_000_00, total(5_000_00)),
            )],
            &[(NEXT, 5_100_00)],
            -100_00,
            0,
            "paid",
        ),
        case(
            "1 no split, overpaid",
            "hdfc",
            two(ONE, BILL, vec![], total(BILL)),
            &[(NEXT, 4_400_00)],
            -79_60,
            0,
            "paid",
        ),
        // 2: the total is worked out, so it knows of no payment.
        case(
            "2 guessed 0",
            "icici",
            guessed(0),
            &[(NEXT, 1_000_00)],
            0,
            0,
            "paid",
        ),
        case(
            "2 guessed 300",
            "icici",
            guessed(300_00),
            &[(NEXT, 1_000_00)],
            0,
            0,
            "paid",
        ),
        // 3: a refund that no list shows. The total stands, and it is told.
        Case {
            doubt: Some(NEXT),
            ..case(
                "3 sbi refund",
                "sbi",
                two(SBI, 5_000_00, vec![], total(4_000_00)),
                &[(NEXT, 5_000_00)],
                4_000_00,
                4_000_00,
                "part_paid",
            )
        },
        // 4: the page names no bill any more once it is paid.
        case(
            "4 no bill on the page",
            "icici",
            unlisted_bill(0),
            &[(NEXT, 1_000_00)],
            0,
            0,
            "paid",
        ),
        case(
            "4 no bill, not in it",
            "icici",
            unlisted_bill(1_000_00),
            &[(NEXT, 1_000_00)],
            0,
            0,
            "paid",
        ),
        // 5: a payment in process beside spends that are not settled.
        Case {
            doubt: Some("2026-12-10"),
            ..case(
                "5 pending 500",
                "hdfc",
                two(ONE, BILL, vec![], split(499_40, -3_821_00, 0)),
                &[("2026-12-10", 4_321_00)],
                499_40,
                0,
                "paid",
            )
        },
        Case {
            doubt: Some("2026-12-10"),
            ..case(
                "5 pending 4300",
                "hdfc",
                two(ONE, BILL, vec![], split(4_299_40, -21_00, 0)),
                &[("2026-12-10", 4_321_00)],
                4_299_40,
                0,
                "paid",
            )
        },
        case(
            "5 alone",
            "hdfc",
            two(ONE, BILL, vec![], split(-60, -4_321_00, 0)),
            &[("2026-12-10", 4_321_00)],
            -60,
            0,
            "paid",
        ),
        // 6: new spends as large as the bill hide the payment only when no list shows them.
        case(
            "6 listed",
            "hdfc",
            two(ONE, BILL, vec![spend(9_000_00)], total(8_999_40)),
            &[("2026-12-10", 4_321_00)],
            8_999_40,
            0,
            "paid",
        ),
        Case {
            doubt: Some("2026-12-10"),
            ..case(
                "6 not listed",
                "hdfc",
                two(ONE, BILL, vec![], total(9_000_00)),
                &[("2026-12-10", 4_321_00)],
                9_000_00,
                BILL,
                "not_paid",
            )
        },
        // 7: two parts, and the total has one of them.
        case(
            "7 the second",
            "hdfc",
            two(ONE, BILL, vec![], total(3_320_40)),
            &[("2026-12-10", 3_000_00), (NEXT, 1_000_00)],
            320_40,
            320_40,
            "part_paid",
        ),
        case(
            "7 the first",
            "hdfc",
            two(ONE, BILL, vec![], total(1_320_40)),
            &[("2026-12-10", 3_000_00), (NEXT, 1_000_00)],
            320_40,
            320_40,
            "part_paid",
        ),
        case(
            "7 small first",
            "hdfc",
            two(ONE, BILL, vec![], total(1_320_40)),
            &[("2026-12-10", 1_000_00), (NEXT, 3_000_00)],
            320_40,
            320_40,
            "part_paid",
        ),
        case(
            "7 both",
            "hdfc",
            two(ONE, BILL, vec![], total(320_40)),
            &[("2026-12-10", 1_000_00), (NEXT, 3_000_00)],
            320_40,
            320_40,
            "part_paid",
        ),
        // 9: the payer's bank books it after a long weekend.
        case(
            "9 four days",
            "hdfc",
            two(ONE, BILL, vec![], total(-60)),
            &[("2026-12-14", 4_321_00)],
            -60,
            0,
            "paid",
        ),
        case(
            "9 six days",
            "hdfc",
            two(ONE, BILL, vec![], total(-60)),
            &[("2026-12-16", 4_321_00)],
            -60,
            0,
            "paid",
        ),
        case(
            "9 after it",
            "hdfc",
            two(ONE, BILL, vec![], total(BILL)),
            &[("2026-12-14", 4_321_00)],
            0,
            0,
            "paid",
        ),
    ];
    let try_one = |c: &Case| {
        let mut v = vault(c.bank);
        for (day, lines, page) in &c.reads {
            let owed = page.figures.outstanding.unwrap();
            let card = Card {
                ext_ref: &page.ext_ref,
                lines,
                owed,
                page: Some(page.clone()),
            };
            v.fetch(day, &[card]);
        }
        let bank = savings(&mut v);
        for (day, amount) in &c.paid {
            pay_card(&mut v, &bank, day, *amount);
        }
        v.first("2026-12-16"); // every page says the same
        let k = v.cards("2026-12-16").remove(0);
        let got = (
            k.parts.owed_minor,
            k.parts.left_minor,
            k.statements[0].state.as_str(),
            k.payment_in_doubt.as_deref(),
        );
        let want = (c.owed, c.left, c.state, c.doubt);
        (got != want).then(|| format!("{}: got {got:?}, want {want:?}", c.name))
    };
    let wrong: Vec<String> = std::thread::scope(|s| {
        let runs: Vec<_> = cases
            .chunks(6)
            .map(|some| s.spawn(move || some.iter().filter_map(try_one).collect::<Vec<_>>()))
            .collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The payment of the last bill comes after the next bill closed: it is for the last one.
#[test]
fn a_payment_after_the_next_bill_day_pays_the_bill_before() {
    let mut v = vault("hdfc");
    let page = |bill: i64, owed: i64, closes: &str, due: &str| {
        let f = BankFigures {
            outstanding: Some(owed),
            ..Default::default()
        };
        ReadCard {
            closes_on: Some(closes.into()),
            due_on: Some(due.into()),
            ..read_of(ONE, bill, f)
        }
    };
    let tea = ("2026-12-15", -3_000_00, "TEA SET");
    let read = |v: &mut V, day: &str, lines: Lines, p: ReadCard| {
        let owed = p.figures.outstanding.unwrap();
        v.fetch(
            day,
            &[Card {
                ext_ref: ONE,
                lines,
                owed,
                page: Some(p),
            }],
        );
    };
    read(
        &mut v,
        "2026-12-02",
        &[BILLED],
        page(4_320_40, 4_320_40, "2026-12-01", "2026-12-30"),
    );
    read(
        &mut v,
        "2027-01-02",
        &[BILLED, tea],
        page(3_000_00, 3_000_00, "2027-01-01", "2027-01-30"),
    );
    let bank = savings(&mut v);
    pay_card(&mut v, &bank, "2027-01-03", 4_321_00);
    let c = v.cards("2027-01-04").remove(0);
    assert_eq!(
        (c.parts.owed_minor, c.parts.left_minor),
        (3_000_00, 3_000_00)
    );
    let said: Vec<_> = c
        .statements
        .iter()
        .map(|b| (b.state.as_str(), b.paid_minor))
        .collect();
    assert_eq!(said, [("not_paid", 0), ("paid", 4_321_00)]);
}

/// What is paid shows as paid, also when only the bank's total has it: in process, or in no other
/// figure of the page. And a bill paid twice is told, also beside new spends.
#[test]
fn paid_so_far_and_a_bill_paid_twice() {
    let (mut v, bank) = with_a_bill(&[ONE], |_| ());
    bill_read(&mut v, "2026-12-10", -60, &[BILLED], |p| {
        p.figures.credits = Some(0);
        p.figures.unsettled = Some(-4_321_00);
        p.status = "FULLY PAID".into();
    });
    pay_card(&mut v, &bank, "2026-12-10", 4_321_00);
    let c = v.cards("2026-12-12").remove(0);
    assert_eq!(
        (c.parts.owed_minor, c.bill.unwrap().paid_minor),
        (-60, 4_321_00)
    );
    assert_eq!((c.credit_in_doubt, c.payment_in_doubt), (false, None));
    let lines: Lines = &[BILLED, ("2026-12-05", -700_00, "LAMP")];
    bill_read(&mut v, "2026-12-10", 699_40, lines, |p| {
        p.figures.purchases = Some(700_00);
    });
    pay_card(&mut v, &bank, "2026-12-11", 4_321_00);
    let c = v.cards("2026-12-12").remove(0);
    assert_eq!(
        (c.parts.owed_minor, c.credit_in_doubt),
        (699_40 - 4_321_00, true)
    );
}

/// "PAID" on the page is about the bill. When the listed payment pays it already, the word says
/// nothing of a later one: the bank's total stands, and the user is told.
#[test]
fn paid_on_the_page_is_not_about_a_later_payment() {
    let lines: Lines = &[BILLED, ("2026-12-06", 4_321_00, "PAYMENT RECEIVED")];
    for unsettled in [Some(-200_00), None] {
        for day in ["2026-12-11", "2026-12-12"] {
            let (mut v, bank) = with_a_bill(&[ONE], |_| ());
            bill_read(&mut v, "2026-12-10", 499_40, lines, |p| {
                p.figures.unsettled = unsettled;
                p.figures.purchases = unsettled.map(|_| 0);
                p.status = "FULLY PAID".into();
            });
            pay_card(&mut v, &bank, day, 1_000_00);
            let c = v.cards("2026-12-13").remove(0);
            let told = c.payment_in_doubt.as_deref() == Some(day);
            assert!(
                told || c.parts.owed_minor == 499_40 - 1_000_00,
                "{unsettled:?} {day}: owed {}, and nobody is told",
                c.parts.owed_minor
            );
        }
    }
}

/// The old bill was not paid, so the new one holds it. What is paid after the new bill is a part of
/// the new one, before and after the bank's total has it.
#[test]
fn a_bill_that_holds_the_old_one_is_paid_in_part() {
    let lamp = ("2026-12-05", -9_000_00, "LAMP");
    let tea = ("2026-11-15", -3_000_00, "TEA SET");
    let old = ("2026-10-20", -4_320_40, "SHOES");
    for (bank, card) in [("sbi", "sbi:card:9001"), ("hdfc", ONE)] {
        let mut v = vault(bank);
        let read = |v: &mut V, day: &str, lines: Lines, bill: i64, owed: i64, days: [&str; 2]| {
            let f = BankFigures {
                outstanding: Some(owed),
                ..Default::default()
            };
            let page = ReadCard {
                closes_on: Some(days[0].into()),
                due_on: Some(days[1].into()),
                ..read_of(card, bill, f)
            };
            let one = Card {
                ext_ref: card,
                lines,
                owed,
                page: Some(page),
            };
            v.fetch(day, &[one]);
        };
        let new = ["2026-12-01", "2026-12-20"];
        let first = ["2026-11-01", "2026-11-20"];
        read(&mut v, "2026-11-02", &[old], 4_320_40, 4_320_40, first);
        let lines: Lines = &[old, tea, lamp];
        read(&mut v, "2026-12-06", lines, 7_320_40, 16_320_40, new);
        let savings = savings(&mut v);
        pay_card(&mut v, &savings, "2026-12-07", 4_321_00);
        let look = |v: &V, when: &str| {
            let c = v.cards("2026-12-12").remove(0);
            let b = &c.statements[0];
            let got = (c.parts.owed_minor, c.parts.left_minor, b.state.as_str());
            assert_eq!(got, (11_999_40, 2_999_40, "part_paid"), "{bank}, {when}");
        };
        look(&v, "before the next fetch");
        read(&mut v, "2026-12-10", lines, 7_320_40, 11_999_40, new);
        look(&v, "the total has it, the list not yet");
        let got = ("2026-12-08", 4_321_00, "PAYMENT RECEIVED");
        let lines: Lines = &[old, tea, lamp, got];
        read(&mut v, "2026-12-11", lines, 7_320_40, 11_999_40, new);
        look(&v, "after it");
    }
}

/// The new bill does not hold the old one, but the card books that payment one day after the bill
/// day: the new bill is still open.
#[test]
fn a_late_line_of_the_old_payment_leaves_the_new_bill_open() {
    for spent in [0, 9_000_00] {
        let mut v = vault("sbi");
        let card = "sbi:card:9001";
        let read = |v: &mut V, day: &str, lines: Lines, bill: i64, owed: i64, days: [&str; 2]| {
            let f = BankFigures {
                outstanding: Some(owed),
                ..Default::default()
            };
            let page = ReadCard {
                closes_on: Some(days[0].into()),
                due_on: Some(days[1].into()),
                ..read_of(card, bill, f)
            };
            let one = Card {
                ext_ref: card,
                lines,
                owed,
                page: Some(page),
            };
            v.fetch(day, &[one]);
        };
        let old = ("2026-10-20", -4_320_40, "SHOES");
        let first = ["2026-11-01", "2026-11-20"];
        read(&mut v, "2026-11-02", &[old], 4_320_40, 4_320_40, first);
        let mut lines = vec![
            old,
            ("2026-11-15", -3_000_00, "TEA SET"),
            ("2026-12-02", 4_321_00, "PAYMENT RECEIVED"),
        ];
        if spent > 0 {
            lines.push(("2026-12-05", -spent, "LAMP"));
        }
        let new = ["2026-12-01", "2026-12-20"];
        let owed = 3_000_00 + spent;
        read(&mut v, "2026-12-06", &lines, 3_000_00, owed, new);
        let c = v.cards("2026-12-08").remove(0);
        assert_eq!((c.parts.owed_minor, c.parts.left_minor), (owed, 3_000_00));
        assert_eq!(c.statements[0].state, "not_paid");
    }
}
