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
    // An old copy with no balance came first: the opening holds nothing (`from_figure`),
    // but a card still gives late payments to it.
    // A payment that waits since December takes the blame for a real copy a month later.

    fn state(v: &V) -> (String, Value) {
        let (k, s): (String, String) =
            v.v.main
                .query_row(
                    "SELECT key, value FROM setting WHERE key LIKE 'card.state.%'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
        (k, serde_json::from_str(&s).unwrap())
    }
    /// A payment waits from before the update (no `since`); months later a copy of the same size comes.
    fn waits(strip: bool) -> (usize, Option<i64>) {
        let mut v = vault("hdfc");
        let a = ("2026-12-01", -900_00, "CHAIR");
        let u = ("2026-12-04", -50_00, "TEA");
        v.fetch("2026-12-05", &[one(&[a], 900_00, 0)]);
        // 20 more is owed than the payments say, so the bank never agrees and TEA waits.
        v.fetch("2026-12-08", &[one(&[a, u], 970_00, 0)]);
        let (k, mut s) = state(&v);
        assert_eq!(s["unsure"].as_array().map(Vec::len), Some(1), "TEA waits");
        if strip {
            s["unsure"][0].as_object_mut().unwrap().remove("since");
            v.v.main
                .execute(
                    "UPDATE setting SET value = ?1 WHERE key = ?2",
                    [s.to_string(), k],
                )
                .unwrap();
        }
        v.fetch("2027-04-10", &[one(&[a, u], 970_00, 0)]);
        let n = state(&v).1["unsure"].as_array().map_or(0, Vec::len);
        (n, v.first("2027-04-10").1)
    }
    #[test]
    fn r1_a_waiting_payment_from_before_the_update_stops_waiting() {
        assert_eq!(waits(false).0, 0, "with a day it goes");
        assert_eq!(waits(true).0, 0, "with no day it must go too");
    }
    /// Undo after a fetch that brought a new late payment: does it still wait?
    #[test]
    fn r2_undo_keeps_what_a_later_fetch_left_waiting() {
        let run = |undo: bool| {
            let mut v = vault("hdfc");
            let a = ("2026-12-01", -900_00, "CHAIR");
            v.fetch("2026-12-05", &[one(&[a], 900_00, 0)]);
            let (x, y) = (
                ("2026-12-07", -70_00, "SHOP ONE"),
                ("2026-12-07", -70_00, "SHOP ONE BLR"),
            );
            v.fetch("2026-12-08", &[one(&[a, x, y], 970_00, 0)]);
            let (k, d) = (
                v.id("SELECT id FROM txn WHERE text = 'SHOP ONE'"),
                v.id("SELECT id FROM txn WHERE text = 'SHOP ONE BLR'"),
            );
            let (c, _) = v
                .run("txn.merge_copies", json!({"keep": k, "drop": d}))
                .unwrap();
            // TEA of 04-Dec comes late and nothing tells yet (the bank is 20 off).
            let t = ("2026-12-04", -50_00, "TEA");
            v.fetch("2026-12-09", &[one(&[a, t, x, y], 990_00, 0)]);
            let before = state(&v).1;
            if undo {
                v.run("undo", json!({"target": c})).unwrap();
            }
            let after = state(&v).1;
            (
                before["unsure"].as_array().map_or(0, Vec::len),
                after["unsure"].as_array().map_or(0, Vec::len),
                after["gap_since"].clone(),
                v.first("2026-12-09").1,
            )
        };
        let (b, a, since, gap) = run(true);
        assert_eq!(b, 1, "TEA waits");
        assert_eq!(
            a, 1,
            "TEA still waits after the undo; gap {gap:?} since {since}"
        );
    }
    #[test]
    fn r3_a_difference_after_an_undo_has_its_day() {
        let mut v = vault("hdfc");
        let a = ("2026-12-01", -900_00, "CHAIR");
        v.fetch("2026-12-05", &[one(&[a], 900_00, 0)]);
        let (x, y) = (
            ("2026-12-07", -70_00, "SHOP ONE"),
            ("2026-12-07", -70_00, "SHOP ONE BLR"),
        );
        v.fetch("2026-12-08", &[one(&[a, x, y], 1040_00, 0)]); // the bank counts both
        let (k, d) = (
            v.id("SELECT id FROM txn WHERE text = 'SHOP ONE'"),
            v.id("SELECT id FROM txn WHERE text = 'SHOP ONE BLR'"),
        );
        let (c, _) = v
            .run("txn.merge_copies", json!({"keep": k, "drop": d}))
            .unwrap();
        v.fetch("2026-12-09", &[one(&[a, x, y], 1055_00, 0)]); // and now 15 more is missing
        v.run("undo", json!({"target": c})).unwrap();
        let s = state(&v).1;
        assert_eq!(v.first("2026-12-09").1, Some(15_00));
        assert!(
            !s["gap_since"].is_null(),
            "a difference with no first day: {s}"
        );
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
    fn t1_two_categories_that_stay_out_keep_their_own_part() {
        let mut v = trip_vault();
        let kirana = v.txn_id(KIRANA);
        let id = add_bill(&mut v, Some(&kirana));
        v.run("bill.edit", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
            "details": { "manual": true, "items": [
                { "description": "Dal", "qty": 1, "amount": 100.0 }, { "description": "Soap", "qty": 1, "amount": 200.0 }, { "description": "Bus", "qty": 1, "amount": 102.0 } ] } })).unwrap();
        let (g, s, t) = (
            cat_id(&v, "groceries"),
            cat_id(&v, "shopping"),
            cat_id(&v, "transport"),
        );
        v.run("bill.assign", json!({ "id": id, "items": [{ "line": 0, "category_id": g }, { "line": 1, "category_id": s }, { "line": 2, "category_id": t }] })).unwrap();
        for c in [&g, &s] {
            v.run("trip.never", json!({ "category_id": c, "never": true }))
                .unwrap();
        }
        let tr = trip(&v);
        let x = tr.txns.iter().find(|x| x.id == kirana).unwrap();
        assert_eq!((x.my_minor, x.rest_minor), (102_00, 300_00));
        // Dal is 100.00 of groceries; 200.00 of Soap must not be groceries as well.
        assert!(
            x.rest_by_category == [(g, 100_00), (s, 200_00)],
            "{:?}",
            x.rest_by_category
        );
    }
    /// Items, a friend's part and a part refund on one trip payment: nothing is lost or counted twice.
    #[test]
    fn t2_parts_add_up_with_a_refund() {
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
                        "2026-12-10",
                        -150_00,
                        "UPI/DR/777788889999/THIRD/YESB/t@ybl/x",
                        99_298_00,
                        2,
                    ),
                    line(
                        "2026-12-10",
                        100_01,
                        "UPI/CR/222233334444/DEMO KIRANA/YESB/kirana@ybl/refund",
                        99_398_01,
                        3,
                    ),
                ],
                99_398_01,
                "2026-12-10",
            ),
        )
        .unwrap();
        let kirana = v.txn_id(KIRANA);
        let back = v.txn_id("UPI/CR/222233334444/DEMO KIRANA/YESB/kirana@ybl/refund");
        let id = add_bill(&mut v, Some(&kirana));
        v.run("bill.edit", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
            "details": { "manual": true, "items": [
                { "description": "Dal", "qty": 1, "amount": 301.5 }, { "description": "Soap", "qty": 1, "amount": 100.5 } ] } })).unwrap();
        let (g, s) = (cat_id(&v, "groceries"), cat_id(&v, "shopping"));
        v.run("bill.assign", json!({ "id": id, "items": [{ "line": 0, "category_id": g }, { "line": 1, "category_id": s }] })).unwrap();
        v.run(
            "refund.link",
            json!({ "refund_txn_id": back, "purchase_txn_id": kirana }),
        )
        .unwrap();
        v.run("trip.never", json!({ "category_id": g, "never": true }))
            .unwrap();
        let tr = trip(&v);
        let x = tr.txns.iter().find(|x| x.id == kirana).unwrap();
        assert_eq!(x.my_minor + x.rest_minor, 402_00 - 100_01);
        assert!(x.my_minor > 0 && x.rest_minor > 0);
    }
}
