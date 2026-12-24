//! Cases a bug hunt proved wrong once: card openings, trip costs, undo. Made-up data only.
#![allow(clippy::inconsistent_digit_grouping, dead_code, unused_imports)]
mod cards {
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
    fn page(
        ext_ref: &str,
        owed: i64,
        unsettled: i64,
        purchases: i64,
        bill: i64,
    ) -> Option<ReadCard> {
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
    fn est<'a>(lines: Lines<'a>, owed: i64) -> Card<'a> {
        let mut c = cd(IC, lines, owed);
        c.page.as_mut().unwrap().estimated = true;
        c
    }
    // The first total sets the opening on the 12th, but `anchor` still points at the guessed
    // reading of the 1st: a spend pending on the 12th is never "unsure".
    #[test]
    fn icici_guess_first_then_total_with_a_pending_spend() {
        let mut v = vault("icici");
        let l = ("2026-11-20", -100_00, "LAMP");
        v.fetch("2026-12-01", &[est(&[l], 100_00)]);
        v.fetch("2026-12-12", &[cd(IC, &[l], 150_00)]); // TEA 50 is pending
        assert_eq!(v.first("2026-12-12"), (150_00, None));
        v.fetch(
            "2026-12-16",
            &[cd(IC, &[l, ("2026-12-11", -50_00, "TEA")], 150_00)],
        );
        assert_eq!(v.first("2026-12-16"), (150_00, None));
    }
    #[test]
    fn icici_guess_first_then_late_old_line() {
        let mut v = vault("icici");
        let l = ("2026-10-20", -100_00, "LAMP");
        v.fetch("2026-11-01", &[est(&[l], 100_00)]);
        v.fetch("2026-12-20", &[cd(IC, &[l], 150_00)]); // the 50 of 5 Nov was missed
        v.fetch(
            "2026-12-22",
            &[cd(IC, &[l, ("2026-11-05", -50_00, "TEA")], 150_00)],
        );
        assert_eq!(v.first("2026-12-22"), (150_00, None));
    }
    #[test]
    fn two_equal_pending_spends() {
        let mut v = vault("icici");
        let l = ("2026-12-08", -100_00, "LAMP");
        v.fetch("2026-12-12", &[cd(IC, &[l], 160_00)]);
        v.fetch(
            "2026-12-16",
            &[cd(
                IC,
                &[
                    l,
                    ("2026-12-10", -30_00, "METRO A"),
                    ("2026-12-11", -30_00, "METRO B"),
                ],
                160_00,
            )],
        );
        assert_eq!(v.first("2026-12-16"), (160_00, None));
    }
    #[test]
    fn pending_spend_like_a_settled_one() {
        let mut v = vault("icici");
        let l = ("2026-12-09", -30_00, "METRO A");
        v.fetch("2026-12-12", &[cd(IC, &[l], 60_00)]);
        v.fetch(
            "2026-12-16",
            &[cd(IC, &[l, ("2026-12-11", -30_00, "METRO B")], 60_00)],
        );
        assert_eq!(v.first("2026-12-16"), (60_00, None));
    }
    // An old copy with no balance came first: the opening holds nothing (`from_figure`),
    // but a card still gives late payments to it.
    #[test]
    fn legacy_first_card_missing_history_in_two_parts() {
        let e = "sbi:card:9001";
        let mut v = vault("sbi");
        v.raw(
            "2026-12-01",
            "credit_card",
            e,
            &[("2026-09-01", -100_00, "LAMP", None)],
            None,
            true,
        );
        let new = ("2026-12-09", -10_00, "BUS");
        v.fetch("2026-12-10", &[cd(e, &[new], 310_00)]);
        assert_eq!(v.first("2026-12-10"), (310_00, Some(200_00)));
        v.raw(
            "2026-12-11",
            "credit_card",
            e,
            &[("2026-10-01", -120_00, "RENT", None)],
            None,
            false,
        );
        v.raw(
            "2026-12-12",
            "credit_card",
            e,
            &[("2026-10-05", -80_00, "SHOES", None)],
            None,
            false,
        );
        assert_eq!(v.first("2026-12-12"), (310_00, None));
    }
    // A payment that waits since December takes the blame for a real copy a month later.
    #[test]
    fn a_waiting_payment_hides_a_later_copy() {
        let mut v = vault("hdfc");
        let c = ("2026-12-01", -900_00, "CHAIR");
        let u = ("2026-12-04", -199_00, "NETFLIX");
        v.fetch("2026-12-05", &[one(&[c], 900_00, 0)]);
        v.fetch("2026-12-08", &[one(&[c, u], 1129_00, 0)]); // 30 is missing
        assert_eq!(v.first("2026-12-08"), (1129_00, Some(30_00)));
        let l: Lines = &[
            c,
            u,
            ("2026-12-07", -30_00, "BUS"),
            ("2027-01-04", -199_00, "NETFLIX"),
            ("2027-01-04", -199_00, "NETFLIX COM MUMBAI"),
        ];
        v.fetch("2027-01-10", &[one(l, 1328_00, 0)]);
        assert_eq!(
            v.first("2027-01-10"),
            (1328_00, Some(-199_00)),
            "January is there twice"
        );
    }
    // Hide a copy, fetch, undo.
    #[test]
    fn undo_of_a_hidden_copy_after_a_fetch() {
        let mut v = vault("hdfc");
        let a = ("2026-12-01", -900_00, "CHAIR");
        v.fetch("2026-12-05", &[one(&[a], 900_00, 0)]);
        let l: Lines = &[
            a,
            ("2026-12-07", -50_00, "SHOP ONE"),
            ("2026-12-07", -50_00, "SHOP ONE BLR"),
        ];
        v.fetch("2026-12-08", &[one(l, 950_00, 0)]);
        let (k, d) = (
            v.id("SELECT id FROM txn WHERE text = 'SHOP ONE'"),
            v.id("SELECT id FROM txn WHERE text = 'SHOP ONE BLR'"),
        );
        let (c, _) = v
            .run("txn.merge_copies", json!({"keep": k, "drop": d}))
            .unwrap();
        assert_eq!(v.first("2026-12-08"), (950_00, None));
        v.fetch("2026-12-09", &[one(l, 950_00, 0)]);
        v.run("undo", json!({"target": c})).unwrap();
        assert_eq!(v.first("2026-12-09"), (950_00, Some(-50_00)));
    }
    // The user takes the bank's figure for a spend that is on its way; then its line comes.
    #[test]
    fn accept_then_the_line_comes() {
        let mut v = vault("hdfc");
        let a = ("2026-12-01", -900_00, "CHAIR");
        v.fetch("2026-12-05", &[one(&[a], 900_00, 0)]);
        v.fetch("2026-12-20", &[one(&[a], 950_00, 0)]);
        let id = views::accounts(&v.v.main).unwrap()[0].id.clone();
        v.run("card.accept_bank", json!({"account_id": id}))
            .unwrap();
        v.fetch(
            "2026-12-22",
            &[one(&[a, ("2026-12-19", -50_00, "TEA")], 950_00, 0)],
        );
        assert_eq!(v.first("2026-12-22"), (950_00, None));
    }

    // H1: the user takes the bank's figure, a fetch runs, the user undoes it.
    #[test]
    fn h1_undo_accept_after_a_fetch() {
        for undo in [false, true] {
            let mut v = vault("hdfc");
            let a = ("2026-12-01", -900_00, "CHAIR");
            v.fetch("2026-12-05", &[one(&[a], 900_00, 0)]);
            v.fetch("2026-12-20", &[one(&[a], 980_00, 0)]);
            if undo {
                let id = views::accounts(&v.v.main).unwrap()[0].id.clone();
                let (c, _) = v
                    .run("card.accept_bank", json!({"account_id": id}))
                    .unwrap();
                v.fetch("2026-12-21", &[one(&[a], 980_00, 0)]);
                v.run("undo", json!({"target": c})).unwrap();
            }
            v.fetch(
                "2026-12-22",
                &[one(&[a, ("2026-12-07", -50_00, "TEA")], 980_00, 0)],
            );
            assert_eq!(v.first("2026-12-22"), (980_00, Some(30_00)), "undo: {undo}");
        }
    }
    // H2: fetches a month apart, each with a spend on its way.
    #[test]
    fn h2_monthly_fetches_with_pending_spends() {
        let mut v = vault("icici");
        let a = ("2026-12-01", -900_00, "CHAIR");
        let u = ("2026-12-04", -199_00, "NETFLIX");
        v.fetch("2026-12-05", &[cd(IC, &[a], 1099_00)]);
        v.fetch("2027-01-10", &[cd(IC, &[a, u], 1129_00)]);
        let b = ("2027-01-09", -30_00, "BUS");
        v.fetch("2027-01-12", &[cd(IC, &[a, u, b], 1129_00)]);
        assert_eq!(v.first("2027-01-12"), (1129_00, None));
    }
    // H3: the legacy card again, but the bank tells the unsettled part (HDFC).
    #[test]
    fn h3_legacy_first_hdfc_missing_history_in_two_parts() {
        let e = ONE;
        let mut v = vault("hdfc");
        v.raw(
            "2026-12-01",
            "credit_card",
            e,
            &[("2026-09-01", -100_00, "LAMP", None)],
            None,
            true,
        );
        v.fetch(
            "2026-12-10",
            &[one(&[("2026-12-09", -10_00, "BUS")], 310_00, 0)],
        );
        v.raw(
            "2026-12-11",
            "credit_card",
            e,
            &[("2026-10-01", -120_00, "RENT", None)],
            None,
            false,
        );
        v.raw(
            "2026-12-12",
            "credit_card",
            e,
            &[("2026-10-05", -80_00, "SHOES", None)],
            None,
            false,
        );
        assert_eq!(v.first("2026-12-12"), (310_00, None));
    }
    // H4: an opening for an old lost payment, and a real copy of the same amount.
    #[test]
    fn h4_a_real_copy_like_the_opening() {
        let mut v = vault("icici");
        let l = ("2026-12-09", -30_00, "METRO A");
        v.fetch("2026-12-12", &[cd(IC, &[l], 60_00)]);
        v.fetch(
            "2026-12-16",
            &[cd(IC, &[l, ("2026-12-09", -30_00, "METRO A BLR")], 60_00)],
        );
        assert_eq!(v.first("2026-12-16"), (60_00, Some(-30_00)));
    }
    // H5: the gap was accepted on a card from an old copy; the rest of the history comes.
    #[test]
    fn h5_accept_then_old_history_comes_in_two_parts() {
        let mut v = vault("hdfc");
        let a = ("2026-12-01", -900_00, "CHAIR");
        v.fetch("2026-12-05", &[one(&[a], 900_00, 0)]);
        v.fetch("2026-12-20", &[one(&[a], 1000_00, 0)]);
        let id = views::accounts(&v.v.main).unwrap()[0].id.clone();
        v.run("card.accept_bank", json!({"account_id": id}))
            .unwrap();
        v.fetch(
            "2026-12-22",
            &[one(&[a, ("2026-12-07", -60_00, "TEA")], 1000_00, 0)],
        );
        assert_eq!(v.first("2026-12-22"), (1000_00, None));
        v.fetch(
            "2026-12-23",
            &[one(
                &[
                    a,
                    ("2026-12-07", -60_00, "TEA"),
                    ("2026-12-15", -40_00, "BUS"),
                ],
                1000_00,
                0,
            )],
        );
        assert_eq!(v.first("2026-12-23"), (1000_00, None));
    }
    // H6: as H5, the two pending spends come in two fetches, one with a new spend.
    #[test]
    fn h6_accept_with_unsettled_part() {
        let mut v = vault("hdfc");
        let a = ("2026-12-01", -900_00, "CHAIR");
        v.fetch("2026-12-05", &[one(&[a], 900_00, 0)]);
        v.fetch("2026-12-20", &[one(&[a], 1000_00, 40_00)]);
        let id = views::accounts(&v.v.main).unwrap()[0].id.clone();
        v.run("card.accept_bank", json!({"account_id": id}))
            .unwrap();
        assert_eq!(v.first("2026-12-20").1, None);
        v.fetch(
            "2026-12-22",
            &[one(
                &[
                    a,
                    ("2026-12-07", -60_00, "TEA"),
                    ("2026-12-19", -40_00, "BUS"),
                ],
                1000_00,
                0,
            )],
        );
        assert_eq!(v.first("2026-12-22"), (1000_00, None));
    }
}
mod trips {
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
        fn txn_id(&self, text: &str) -> String {
            self.v
                .main
                .query_row("SELECT id FROM txn WHERE text = ?1", [text], |r| r.get(0))
                .unwrap()
        }
    }

    const KIRANA: &str = "UPI/DR/111122223333/DEMO KIRANA/YESB/kirana@ybl/x";
    const OTHER: &str = "UPI/DR/444455556666/SOMEONE ELSE/YESB/else@ybl/x";

    fn bill_vault() -> V {
        let mut v = vault();
        let (_, r) = v
            .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
            .unwrap();
        let conn = r["id"].as_str().unwrap().to_string();
        v.import(
            &conn,
            &read(
                vec![
                    line("2026-12-09", -402_00, KIRANA, 99_598_00, 0),
                    line("2026-12-10", -150_00, OTHER, 99_448_00, 1),
                    line(
                        "2026-12-10",
                        -150_00,
                        "UPI/DR/777788889999/THIRD/YESB/t@ybl/x",
                        99_298_00,
                        2,
                    ),
                ],
                99_298_00,
                "2026-12-10",
            ),
        )
        .unwrap();
        v
    }

    fn add_bill(v: &mut V, txn: Option<&str>) -> String {
        let blob =
            pennywise_store::bill::put_photo(&v.v.blobs, b"fake jpeg bytes", "image/jpeg").unwrap();
        let (_, r) = v
            .run(
                "bill.add",
                json!({ "blob_id": blob, "mime": "image/jpeg", "txn_id": txn }),
            )
            .unwrap();
        r["id"].as_str().unwrap().to_string()
    }
    fn cat_id(v: &V, key: &str) -> String {
        v.v.main
            .query_row("SELECT id FROM category WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .unwrap()
    }
    fn trip_vault() -> V {
        let mut v = bill_vault();
        v.run(
            "trip.add",
            json!({ "name": "Goa", "start_on": "2026-12-09", "end_on": "2026-12-10" }),
        )
        .unwrap();
        v
    }
    fn trip(v: &V) -> pennywise_store::trip::TripView {
        pennywise_store::trip::list(&v.v.main).unwrap().0.remove(0)
    }
    #[test]
    fn a_series_that_ended_keeps_nothing_out() {
        let mut v = trip_vault();
        assert_eq!(trip(&v).spent_minor, 702_00);
        let (text, account): (String, String) =
            v.v.main
                .query_row(
                    "SELECT text, account_id FROM txn WHERE id = ?1",
                    [v.txn_id(OTHER)],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
        let (_, r) = v.run("recurring.add", json!({ "name": text, "account_id": account, "amount_minor": -150_00, "cadence": "monthly", "start_on": "2025-01-01" })).unwrap();
        v.v.main
            .execute(
                "UPDATE recurring SET ended_on = '2025-06-01' WHERE id = ?1",
                [r["id"].as_str().unwrap()],
            )
            .unwrap();
        assert_eq!(trip(&v).spent_minor, 702_00);
    }
    fn never_in_split(first: bool) {
        {
            let mut v = trip_vault();
            let kirana = v.txn_id(KIRANA);
            let id = add_bill(&mut v, Some(&kirana));
            v.run("bill.edit", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
            "details": { "manual": true, "items": [
                { "description": "Dal", "qty": 1, "amount": 301.5 }, { "description": "Soap", "qty": 1, "amount": 100.5 } ] } })).unwrap();
            let (g, s) = (cat_id(&v, "groceries"), cat_id(&v, "shopping"));
            v.run("bill.assign", json!({ "id": id, "items": [{ "line": 0, "category_id": g }, { "line": 1, "category_id": s }] })).unwrap();
            assert_eq!(trip(&v).spent_minor, 702_00);
            let (never, want) = if first { (&g, 400_50) } else { (&s, 601_50) };
            v.run("trip.never", json!({ "category_id": never, "never": true }))
                .unwrap();
            assert_eq!(
                trip(&v).spent_minor,
                want,
                "first line: {first}, {:?}",
                trip(&v).by_category
            );
            // What stays out is not lost: it is everyday spending of its own category.
            let t = trip(&v);
            let x = t.txns.iter().find(|x| x.id == kirana).unwrap();
            assert_eq!(x.my_minor + x.rest_minor, 402_00);
            assert_eq!(x.rest_minor, 702_00 - want);
            assert_eq!(x.rest_by_category, [(never.clone(), 702_00 - want)]);
        }
    }
    #[test]
    fn never_category_first_in_an_item_split() {
        never_in_split(true);
    }
    #[test]
    fn never_category_second_in_an_item_split() {
        never_in_split(false);
    }
    #[test]
    fn undo_of_count_recurring() {
        let mut v = trip_vault();
        let (text, account): (String, String) =
            v.v.main
                .query_row(
                    "SELECT text, account_id FROM txn WHERE id = ?1",
                    [v.txn_id(OTHER)],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
        v.run("recurring.add", json!({ "name": text, "account_id": account, "amount_minor": -150_00, "cadence": "monthly", "start_on": "2026-12-01" })).unwrap();
        assert_eq!(trip(&v).spent_minor, 552_00);
        let (c, _) = v
            .run(
                "setting.set",
                json!({ "key": "trip.count_recurring", "value": true }),
            )
            .unwrap();
        assert_eq!(trip(&v).spent_minor, 702_00);
        v.run("undo", json!({ "target": c })).unwrap();
        assert_eq!(trip(&v).spent_minor, 552_00);
    }
    #[test]
    fn a_split_payment_refunded_in_full() {
        let mut v = trip_vault();
        let conn: String =
            v.v.main
                .query_row("SELECT id FROM connector", [], |r| r.get(0))
                .unwrap();
        v.import(
            &conn,
            &read(
                vec![
                    line("2026-12-09", -402_00, KIRANA, 99_598_00, 0),
                    line("2026-12-10", -150_00, OTHER, 99_448_00, 1),
                    line(
                        "2026-12-12",
                        402_00,
                        "UPI/CR/999/BACK AGAIN/YESB/z702_00ybl/x",
                        99_850_00,
                        2,
                    ),
                ],
                99_850_00,
                "2026-12-12",
            ),
        )
        .unwrap();
        let kirana = v.txn_id(KIRANA);
        v.run(
            "txn.categorise",
            json!({ "id": v.txn_id(OTHER), "category_id": cat_id(&v, "groceries") }),
        )
        .unwrap();
        v.run(
            "split.set",
            json!({ "txn_id": kirana, "shares": [{ "name": "Asha", "amount_minor": 201_00 }] }),
        )
        .unwrap();
        v.v.main.execute_batch("UPDATE refund_link SET deleted_at = '2026-12-12T00:00:00Z' WHERE deleted_at IS NULL").unwrap();
        v.run("refund.link", json!({ "purchase_txn_id": kirana, "refund_txn_id": v.txn_id("UPI/CR/999/BACK AGAIN/YESB/z702_00ybl/x") })).unwrap();
        let t = trip(&v);
        assert_eq!((t.spent_minor, t.friends_minor), (300_00, 0));
    }
    #[test]
    fn undo_of_person_add_says_done_but_does_nothing() {
        let mut v = trip_vault();
        let (c, _) = v.run("person.add", json!({ "name": "Asha" })).unwrap();
        v.run("split.set", json!({ "txn_id": v.txn_id(KIRANA), "shares": [{ "name": "Asha", "amount_minor": 201_00 }] })).unwrap();
        let r = v.run("undo", json!({ "target": c }));
        assert!(r.is_err(), "{:?}", r.unwrap().1);
    }
}
