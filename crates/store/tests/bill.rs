//! Bills: photos, the reader's result, linking to a payment
//! (build step 15).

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

fn bill_state(v: &V, id: &str) -> (String, Option<String>) {
    v.v.main
        .query_row(
            "SELECT link_state, txn_id FROM bill WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

#[test]
fn a_clear_bill_links_itself_and_shows_on_the_payment() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    let (_, r) = v
        .run(
            "bill.read",
            json!({ "id": id, "merchant": "Demo Kirana Store", "date": "2026-12-09", "total": 402.0,
                    "tax_total": 19.16, "details": { "items": [{ "description": "Toor Dal", "amount": 165.0 }] } }),
        )
        .unwrap();
    assert_eq!(r["link"], "linked");
    let kirana = v.txn_id(KIRANA);
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(kirana.clone())));
    let d = views::txn(&v.v.main, &kirana).unwrap().unwrap();
    assert_eq!(d.bills.len(), 1);
    assert_eq!(d.bills[0].total_minor, Some(402_00));
    let photo = pennywise_store::bill::photo(&v.v.main, &v.v.blobs, &id)
        .unwrap()
        .unwrap();
    assert_eq!(photo.1, b"fake jpeg bytes");
    v.healthy();
}

#[test]
fn rivals_are_suggested_and_a_no_is_remembered() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    let args = json!({ "id": id, "merchant": null, "date": "2026-12-10", "total": 150.0 });
    v.run("bill.read", args.clone()).unwrap();
    let (state, first) = bill_state(&v, &id);
    assert_eq!(state, "suggested");
    let first = first.unwrap();
    let (c, _) = v.run("bill.unlink", json!({ "id": id })).unwrap();
    assert_eq!(bill_state(&v, &id), ("rejected".into(), None));
    // A second read does not bring the same payment back.
    v.run("bill.read", args).unwrap();
    let (_, again) = bill_state(&v, &id);
    assert_ne!(again.as_deref(), Some(first.as_str()));
    // Undo is generic.
    let _ = c;
    v.run("bill.link", json!({ "id": id, "txn_id": first }))
        .unwrap();
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(first.clone())));
    let (c, _) = v.run("bill.remove", json!({ "id": id })).unwrap();
    assert!(pennywise_store::bill::list(&v.v.main).unwrap().is_empty());
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(pennywise_store::bill::list(&v.v.main).unwrap().len(), 1);
    v.healthy();
}

#[test]
fn a_bill_added_to_a_payment_keeps_that_link() {
    let mut v = bill_vault();
    let other = v.txn_id(OTHER);
    let id = add_bill(&mut v, Some(&other));
    let (_, r) = v
        .run(
            "bill.read",
            json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0 }),
        )
        .unwrap();
    assert_eq!(r["link"], "kept");
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(other)));
    // The server-only commands are not client commands.
    assert!(Command::parse_client("bill.read", &json!({ "id": id })).is_err());
    assert!(
        Command::parse_client("bill.add", &json!({ "blob_id": "x", "mime": "image/jpeg" }))
            .is_err()
    );
}

#[test]
fn a_bill_read_before_its_payment_links_when_the_payment_arrives() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let id = add_bill(&mut v, None);
    let (_, r) = v
        .run(
            "bill.read",
            json!({ "id": id, "merchant": "Demo Kirana Store", "date": "2026-12-09", "total": 402.0 }),
        )
        .unwrap();
    assert_eq!(r["link"], "none");
    v.import(
        &conn,
        &read(
            vec![line("2026-12-09", -402_00, KIRANA, 99_598_00, 0)],
            99_598_00,
            "2026-12-09",
        ),
    )
    .unwrap();
    let kirana = v.txn_id(KIRANA);
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(kirana)));
    v.healthy();
}

fn cat_id(v: &V, key: &str) -> String {
    v.v.main
        .query_row("SELECT id FROM category WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .unwrap()
}

#[test]
fn envelopes_hold_a_month_and_spending_comes_out() {
    let mut v = bill_vault();
    let (_, r) = v.run("envelope.seed", json!({})).unwrap();
    assert_eq!(r["made"], 17);
    let kirana = v.txn_id(KIRANA);
    let groceries = cat_id(&v, "groceries");
    v.run(
        "txn.categorise",
        json!({ "id": kirana, "category_id": groceries }),
    )
    .unwrap();
    let plan = pennywise_store::envelope::view(&v.v.main, "2026-12").unwrap();
    let g = plan
        .envelopes
        .iter()
        .find(|e| e.name == "Groceries")
        .unwrap();
    let food = plan
        .envelopes
        .iter()
        .find(|e| e.name == "Food out")
        .unwrap();
    let (gid, fid) = (g.id.clone(), food.id.clone());
    v.run(
        "envelope.assign",
        json!({ "month": "2026-12", "amounts": { gid.clone(): 1000_00 } }),
    )
    .unwrap();
    v.run(
        "envelope.move",
        json!({ "month": "2026-12", "from": gid, "to": fid, "amount_minor": 100_00 }),
    )
    .unwrap();
    let plan = pennywise_store::envelope::view(&v.v.main, "2026-12").unwrap();
    let g = plan.envelopes.iter().find(|e| e.id == gid).unwrap();
    assert_eq!(
        (g.assigned_minor, g.spent_minor, g.left_minor),
        (900_00, 402_00, 498_00)
    );
    assert_eq!(plan.assigned_minor, 1000_00);
    // A second seed makes nothing.
    let (_, r) = v.run("envelope.seed", json!({})).unwrap();
    assert_eq!(r["made"], 0);
    assert!(
        v.run(
            "envelope.assign",
            json!({ "month": "2026-13", "amounts": {} })
        )
        .is_err()
    );
    v.healthy();
}

#[test]
fn a_trip_takes_the_payments_in_its_dates() {
    let mut v = bill_vault();
    let (_, r) = v
        .run(
            "trip.add",
            json!({ "name": "Goa", "start_on": "2026-12-09", "end_on": "2026-12-10", "budget_minor": 1000_00 }),
        )
        .unwrap();
    let trip = r["id"].as_str().unwrap().to_string();
    let (t, _) = pennywise_store::trip::list(&v.v.main).unwrap();
    assert_eq!(t[0].spent_minor, 702_00);
    let other = v.txn_id(OTHER);
    v.run(
        "trip.member",
        json!({ "trip_id": trip, "txn_id": other, "mode": "remove" }),
    )
    .unwrap();
    let (t, _) = pennywise_store::trip::list(&v.v.main).unwrap();
    assert_eq!(t[0].spent_minor, 552_00);
    assert_eq!(t[0].txns.len(), 3);
    assert!(
        v.run(
            "trip.add",
            json!({ "name": "x", "start_on": "2026-12-10", "end_on": "2026-12-01" })
        )
        .is_err()
    );
    v.healthy();
}

#[test]
fn a_bill_typed_by_hand_and_my_part_of_a_split_get_their_own_category() {
    let mut v = bill_vault();
    let kirana = v.txn_id(KIRANA);
    let id = add_bill(&mut v, Some(&kirana));
    // Not read yet: a normal edit is refused, a hand-typed bill becomes read.
    assert!(
        v.run("bill.edit", json!({ "id": id, "merchant": "X" }))
            .is_err()
    );
    v.run(
        "bill.edit",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
                "details": { "manual": true, "items": [{ "description": "Dal", "qty": 1, "amount": 402.0 }] } }),
    )
    .unwrap();
    let d = views::txn(&v.v.main, &kirana).unwrap().unwrap();
    assert_eq!(d.bills[0].total_minor, Some(402_00));
    v.run(
        "split.set",
        json!({ "txn_id": kirana, "shares": [{ "name": "Asha", "amount_minor": 201_00 }] }),
    )
    .unwrap();
    let groceries = cat_id(&v, "groceries");
    v.run(
        "split.category",
        json!({ "txn_id": kirana, "category_id": groceries }),
    )
    .unwrap();
    let mine: String =
        v.v.main
            .query_row(
                "SELECT category_id FROM d_txn WHERE txn_id = ?1 AND coalesce(flow, '') <> 'lent'",
                [&kirana],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(mine, groceries);
    v.healthy();
}

#[test]
fn a_bill_filed_as_cash_waits_for_no_payment() {
    let mut v = bill_vault();
    let other = v.txn_id(OTHER);
    let id = add_bill(&mut v, Some(&other));
    let (c, _) = v
        .run("bill.file", json!({ "id": id, "as": "cash" }))
        .unwrap();
    let b = &pennywise_store::bill::list(&v.v.main).unwrap()[0];
    assert_eq!(b.filed_as.as_deref(), Some("cash"));
    assert_eq!(bill_state(&v, &id), ("none".into(), None));
    // Not a filing the bill can have.
    assert!(
        v.run("bill.file", json!({ "id": id, "as": "lost" }))
            .is_err()
    );
    // Undo puts the link back.
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(other.clone())));
    v.run("bill.file", json!({ "id": id, "as": "ignored" }))
        .unwrap();
    v.run("bill.file", json!({ "id": id, "as": null })).unwrap();
    assert!(
        pennywise_store::bill::list(&v.v.main).unwrap()[0]
            .filed_as
            .is_none()
    );
    // Linking a filed bill takes it out of the filing.
    v.run("bill.file", json!({ "id": id, "as": "cash" }))
        .unwrap();
    v.run("bill.link", json!({ "id": id, "txn_id": other }))
        .unwrap();
    assert!(
        pennywise_store::bill::list(&v.v.main).unwrap()[0]
            .filed_as
            .is_none()
    );
    v.healthy();
}

fn lines(v: &V, txn: &str) -> Vec<(i64, Option<String>, Option<String>)> {
    let mut s =
        v.v.main
            .prepare(
                "SELECT amount_minor, category_id, flow FROM txn_alloc \
                 WHERE txn_id = ?1 AND deleted_at IS NULL ORDER BY line_no",
            )
            .unwrap();
    s.query_map([txn], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn a_bill_splits_and_files_by_item() {
    let mut v = bill_vault();
    let kirana = v.txn_id(KIRANA);
    let id = add_bill(&mut v, Some(&kirana));
    // Items add to 400; the payment is 402, so 2 of tax spreads over them.
    v.run(
        "bill.edit",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
                "details": { "manual": true, "items": [
                    { "description": "Dal", "qty": 1, "amount": 200.0 },
                    { "description": "Soap", "qty": 1, "amount": 100.0 },
                    { "description": "Chips", "qty": 1, "amount": 100.0 } ] } }),
    )
    .unwrap();
    let groceries = cat_id(&v, "groceries");
    let shopping = cat_id(&v, "shopping");
    // Only my items, in two categories: two lines, nobody owes.
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [
            { "line": 0, "category_id": groceries },
            { "line": 1, "category_id": shopping },
            { "line": 2, "category_id": groceries } ] }),
    )
    .unwrap();
    assert_eq!(
        lines(&v, &kirana),
        vec![
            (-301_50, Some(groceries.clone()), None),
            (-100_50, Some(shopping.clone()), None)
        ]
    );
    v.healthy();

    // Asha shares the dal, Ravi has the chips alone.
    let (c, r) = v
        .run(
            "bill.assign",
            json!({ "id": id, "items": [
                { "line": 0, "category_id": groceries, "people": ["Asha"] },
                { "line": 1, "category_id": shopping },
                { "line": 2, "people": ["Ravi"], "me": false } ] }),
        )
        .unwrap();
    assert_eq!(r["shares"].as_array().unwrap().len(), 2);
    assert_eq!(
        lines(&v, &kirana),
        vec![
            (-100_50, Some(groceries.clone()), None),
            (-100_50, Some(shopping.clone()), None),
            (-100_50, None, Some("lent".into())),
            (-100_50, None, Some("lent".into())),
        ]
    );
    let saved: String =
        v.v.main
            .query_row(
                "SELECT json_extract(details, '$.assign') FROM bill WHERE id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
    assert!(saved.contains("Ravi"));
    v.healthy();

    // Split by amount instead: my part keeps its two categories.
    let (c2, _) = v
        .run(
            "split.set",
            json!({ "txn_id": kirana, "shares": [{ "name": "Asha", "amount_minor": 202_00 }] }),
        )
        .unwrap();
    assert_eq!(
        lines(&v, &kirana),
        vec![
            (-100_00, Some(groceries.clone()), None),
            (-100_00, Some(shopping.clone()), None),
            (-202_00, None, Some("lent".into())),
        ]
    );
    v.healthy();
    v.run("undo", json!({ "target": c2 })).unwrap();

    // Bad picks are refused and change nothing.
    for bad in [
        json!({ "id": id, "items": [{ "line": 9 }] }),
        json!({ "id": id, "items": [{ "line": 0 }, { "line": 0 }] }),
        json!({ "id": id, "items": [{ "line": 0, "me": false }] }),
        json!({ "id": id, "items": [{ "line": 0, "category_id": "nope" }] }),
    ] {
        assert!(v.run("bill.assign", bad).is_err());
    }
    assert_eq!(lines(&v, &kirana).len(), 4);

    // Undo puts the earlier picks back.
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(lines(&v, &kirana).len(), 2);
    v.healthy();

    // Once someone paid back, the split stays as it is.
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [{ "line": 2, "people": ["Ravi"], "me": false }] }),
    )
    .unwrap();
    let share: String =
        v.v.main
            .query_row(
                "SELECT id FROM split_share WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    v.run("split.settle", json!({ "id": share })).unwrap();
    assert!(
        v.run("bill.assign", json!({ "id": id, "items": [] }))
            .is_err()
    );
    // Who had which item can still be added: no amount or mark changes.
    let before = lines(&v, &kirana);
    let detail = json!({ "people": ["Ravi"], "items": [{ "line": 3, "people": ["Ravi"] }] });
    v.run(
        "split.detail",
        json!({ "txn_id": kirana, "detail": detail }),
    )
    .unwrap();
    assert_eq!(lines(&v, &kirana), before);
    let people = pennywise_store::split::people(&v.v.main).unwrap();
    let ravi = people.iter().find(|p| p.name == "Ravi").unwrap();
    let s = ravi.shares.iter().find(|s| s.txn_id == kirana).unwrap();
    assert!(s.settled_at.is_some());
    assert_eq!(s.detail, Some(detail.clone()));
    v.healthy();
    // Only a split payment takes it.
    assert!(
        v.run(
            "split.detail",
            json!({ "txn_id": "nope", "detail": detail })
        )
        .is_err()
    );
}

/// Two names of one friend on a waiting bill, joined before the payment comes.
#[test]
fn a_waiting_bill_follows_a_merge_of_names() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let id = add_bill(&mut v, None);
    v.run(
        "bill.read",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
                "details": { "items": [
                    { "description": "Dal", "qty": 1, "amount": 201.0 },
                    { "description": "Soap", "qty": 1, "amount": 201.0 } ] } }),
    )
    .unwrap();
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [{ "line": 0, "people": ["ASHA K"], "me": false }] }),
    )
    .unwrap();
    let add = |v: &mut V, n: &str| -> String {
        let (_, r) = v.run("person.add", json!({ "name": n })).unwrap();
        r["id"].as_str().unwrap().to_string()
    };
    let (long, short) = (add(&mut v, "ASHA K"), add(&mut v, "Asha"));
    v.run("person.merge", json!({ "from_id": long, "into_id": short }))
        .unwrap();
    v.import(
        &conn,
        &read(
            vec![line("2026-12-09", -402_00, KIRANA, 99_598_00, 0)],
            99_598_00,
            "2026-12-09",
        ),
    )
    .unwrap();
    let p = pennywise_store::split::people(&v.v.main).unwrap();
    assert_eq!(p.len(), 1);
    assert_eq!((p[0].name.as_str(), p[0].owes_minor), ("Asha", 201_00));
    v.healthy();
}

#[test]
fn keeping_one_of_two_photos_moves_what_was_set() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    v.import(
        &conn,
        &read(
            vec![line("2026-12-09", -402_00, KIRANA, 99_598_00, 0)],
            99_598_00,
            "2026-12-09",
        ),
    )
    .unwrap();
    let mut ids = Vec::new();
    for (n, total) in [("a", 402.0), ("b", 402.0)] {
        let (_, r) = v
            .run(
                "bill.add",
                json!({ "blob_id": n.repeat(64), "mime": "image/jpeg" }),
            )
            .unwrap();
        let id = r["id"].as_str().unwrap().to_string();
        v.run(
            "bill.read",
            json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": total,
                "details": { "items": [{ "description": "Dal", "qty": 1, "amount": 402.0 }] } }),
        )
        .unwrap();
        ids.push(id);
    }
    let (first, second) = (ids[0].clone(), ids[1].clone());
    let kirana = v.txn_id(KIRANA);
    assert_eq!(
        bill_state(&v, &first),
        ("linked".into(), Some(kirana.clone()))
    );
    v.run(
        "bill.assign",
        json!({ "id": first, "items": [{ "line": 0, "people": ["Asha"] }] }),
    )
    .unwrap();
    assert!(
        v.run("bill.keep_one", json!({ "id": first, "drop": first }))
            .is_err()
    );
    let (cmd, _) = v
        .run("bill.keep_one", json!({ "id": second, "drop": first }))
        .unwrap();
    assert_eq!(
        bill_state(&v, &second),
        ("linked".into(), Some(kirana.clone()))
    );
    let p = pennywise_store::split::people(&v.v.main).unwrap();
    assert_eq!(p[0].owes_minor, 201_00, "who owes what stays");
    let by: String =
        v.v.main
            .query_row(
                "SELECT json_extract(detail, '$.by_bill') FROM split WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(by, second);
    v.healthy();
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(bill_state(&v, &first), ("linked".into(), Some(kirana)));
    v.healthy();
    // The one that stays was not on any payment yet: it gets the payment of the other.
    v.run("bill.unlink", json!({ "id": second })).unwrap();
    v.run("bill.keep_one", json!({ "id": second, "drop": first }))
        .unwrap();
    assert_eq!(bill_state(&v, &second).0, "linked");
    assert_eq!(
        pennywise_store::split::people(&v.v.main).unwrap()[0].owes_minor,
        201_00
    );
    v.healthy();
}

/// Bills added before their payments: one amount each, and how far the bank's day is.
#[test]
fn a_bill_finds_the_same_amount_on_the_nearest_day() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let bill = |v: &mut V, date: Value, total: f64, taken: Option<&str>| -> String {
        let blob = format!("{:064x}", (total * 100.0) as u64);
        let (_, r) = v
            .run(
                "bill.add",
                json!({ "blob_id": blob, "mime": "image/jpeg", "taken": taken }),
            )
            .unwrap();
        let id = r["id"].as_str().unwrap().to_string();
        v.run(
            "bill.read",
            json!({ "id": id, "merchant": null, "date": date, "total": total, "details": {} }),
        )
        .unwrap();
        id
    };
    let four = bill(&mut v, json!("2026-12-05"), 401.0, None);
    let shot = bill(
        &mut v,
        json!("2026-10-09"),
        402.0,
        Some("2026-12-09 13:10:00"),
    );
    let far = bill(&mut v, json!("2026-11-20"), 403.0, None);
    let none = bill(&mut v, json!("2026-12-09"), 999.0, None);
    v.import(
        &conn,
        &read(
            vec![
                line("2026-12-09", -401_00, KIRANA, 99_599_00, 0),
                line("2026-12-09", -402_00, KIRANA, 99_197_00, 0),
                line("2026-12-09", -403_00, KIRANA, 98_794_00, 0),
            ],
            98_794_00,
            "2026-12-09",
        ),
    )
    .unwrap();
    assert_eq!(bill_state(&v, &four).0, "linked", "four days apart");
    assert_eq!(bill_state(&v, &shot).0, "linked", "the day of the photo");
    assert_eq!(bill_state(&v, &far).0, "suggested", "the only such amount");
    assert_ne!(bill_state(&v, &none).0, "linked");
    let why = pennywise_store::bill::why_waiting(&v.v.main).unwrap();
    assert!(
        why.contains(&("bill, suggested".into(), 1)),
        "the log says why: {why:?}"
    );
    // A second look changes nothing.
    assert_eq!(v.run("bill.link_scan", json!({})).unwrap().1["linked"], 0);
    v.healthy();
}

#[test]
fn one_item_by_percent_waits_for_the_payment() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let id = add_bill(&mut v, None);
    v.run(
        "bill.read",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
                "details": { "items": [
                    { "description": "Dal", "qty": 1, "amount": 201.0 },
                    { "description": "Soap", "qty": 1, "amount": 201.0 } ] } }),
    )
    .unwrap();
    let pick = |mode: &str, me: f64, asha: f64| {
        json!({ "id": id, "items": [{ "line": 0, "people": ["Asha"], "mode": mode,
                "values": { "You": me, "Asha": asha } }] })
    };
    for bad in [
        pick("percent", 50.0, 20.0),
        pick("amount", 50.0, 20.0),
        pick("shares", 0.0, 0.0),
        pick("percent", 120.0, -20.0),
    ] {
        assert!(v.run("bill.assign", bad).is_err());
    }
    v.run("bill.assign", pick("shares", 1.0, 3.0)).unwrap();
    v.run("bill.assign", pick("amount", 1.0, 200.0)).unwrap();
    v.run("bill.assign", pick("percent", 25.0, 75.0)).unwrap();
    v.import(
        &conn,
        &read(
            vec![line("2026-12-09", -402_00, KIRANA, 99_598_00, 0)],
            99_598_00,
            "2026-12-09",
        ),
    )
    .unwrap();
    let p = pennywise_store::split::people(&v.v.main).unwrap();
    assert_eq!(p.len(), 1);
    assert_eq!((p[0].name.as_str(), p[0].owes_minor), ("Asha", 150_75));
    v.healthy();
}

#[test]
fn a_bill_set_before_its_payment_comes_carries_over() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    // The bill comes first: read, but no payment for it yet.
    let id = add_bill(&mut v, None);
    v.run(
        "bill.read",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
                "details": { "items": [
                    { "description": "Dal", "qty": 1, "amount": 200.0 },
                    { "description": "Soap", "qty": 1, "amount": 100.0 },
                    { "description": "Chips", "qty": 1, "amount": 100.0 } ] } }),
    )
    .unwrap();
    assert_eq!(bill_state(&v, &id).0, "none");
    let groceries = cat_id(&v, "groceries");
    let (_, r) = v
        .run(
            "trip.add",
            json!({ "name": "Weekend", "start_on": "2026-11-01", "end_on": "2026-11-02" }),
        )
        .unwrap();
    let trip = r["id"].as_str().unwrap().to_string();
    // Split, category, trip and note, all on the bill.
    let (_, r) = v
        .run(
            "bill.assign",
            json!({ "id": id, "items": [
                { "line": 0, "category_id": groceries, "people": ["Asha"] },
                { "line": 2, "people": ["Ravi"], "me": false } ] }),
        )
        .unwrap();
    assert_eq!(r["pending"], json!(true));
    let (_, r) = v
        .run(
            "bill.plan",
            json!({ "id": id, "trip_id": trip, "note": "Saturday groceries" }),
        )
        .unwrap();
    assert_eq!(r["pending"], json!(true));
    // Bad picks are still refused before the payment comes.
    assert!(
        v.run(
            "bill.assign",
            json!({ "id": id, "items": [{ "line": 0, "me": false }] })
        )
        .is_err()
    );
    assert!(
        v.run("bill.plan", json!({ "id": id, "trip_id": "nope" }))
            .is_err()
    );
    // A read again keeps what was set.
    v.run(
        "bill.read",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
                "details": { "items": [
                    { "description": "Dal", "qty": 1, "amount": 200.0 },
                    { "description": "Soap", "qty": 1, "amount": 100.0 },
                    { "description": "Chips", "qty": 1, "amount": 100.0 } ] } }),
    )
    .unwrap();
    v.healthy();

    // The bank sends the payment: the bill links itself and everything goes on it.
    v.import(
        &conn,
        &read(
            vec![line("2026-12-09", -402_00, KIRANA, 99_598_00, 0)],
            99_598_00,
            "2026-12-09",
        ),
    )
    .unwrap();
    let kirana = v.txn_id(KIRANA);
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(kirana.clone())));
    // Dal (groceries) and soap (the payment's own category) are mine, two people owe.
    let l = lines(&v, &kirana);
    assert_eq!(l.len(), 4);
    assert_eq!(
        l.iter().filter(|x| x.2.as_deref() == Some("lent")).count(),
        2
    );
    let people: i64 =
        v.v.main
            .query_row(
                "SELECT count(*) FROM split_share WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(people, 2);
    let member: String =
        v.v.main
            .query_row(
                "SELECT mode FROM trip_member WHERE trip_id = ?1 AND txn_id = ?2",
                [&trip, &kirana],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(member, "add");
    let note: String =
        v.v.main
            .query_row(
                "SELECT note FROM txn_user WHERE txn_id = ?1",
                [&kirana],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(note, "Saturday groceries");
    let pending: Option<i64> =
        v.v.main
            .query_row(
                "SELECT json_extract(details, '$.assign_pending') FROM bill WHERE id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(pending, None);
    v.healthy();

    // Later changes on the linked bill go straight onto the payment.
    let (_, r) = v
        .run(
            "bill.plan",
            json!({ "id": id, "note": "Groceries with Asha" }),
        )
        .unwrap();
    assert_eq!(r["applied"], json!(true));
    let note: String =
        v.v.main
            .query_row(
                "SELECT note FROM txn_user WHERE txn_id = ?1",
                [&kirana],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(note, "Groceries with Asha");
    // The plan names no trip now, so the trip lets go of the payment.
    let gone: Option<String> =
        v.v.main
            .query_row(
                "SELECT deleted_at FROM trip_member WHERE trip_id = ?1 AND txn_id = ?2",
                [&trip, &kirana],
                |r| r.get(0),
            )
            .unwrap();
    assert!(gone.is_some());
    v.healthy();
}

#[test]
fn a_whole_bill_category_waits_for_the_payment() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    let shopping = cat_id(&v, "shopping");
    v.run("bill.plan", json!({ "id": id, "category_id": shopping }))
        .unwrap();
    let kirana = v.txn_id(KIRANA);
    v.run("bill.link", json!({ "id": id, "txn_id": kirana }))
        .unwrap();
    let c: Option<String> =
        v.v.main
            .query_row(
                "SELECT category_id FROM d_txn WHERE txn_id = ?1 ORDER BY line_no LIMIT 1",
                [&kirana],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(c, Some(shopping));
    v.healthy();
}

#[test]
fn the_bills_item_categories_become_the_payments() {
    let mut v = bill_vault();
    let third = v.txn_id("UPI/DR/777788889999/THIRD/YESB/t@ybl/x");
    let kirana = v.txn_id(KIRANA);
    let items = json!({ "items": [
        { "description": "Dosa", "amount": 100.0, "category": { "category": "Food Out" } },
        { "description": "Milk", "amount": 50.0, "category": { "category": "Groceries" } }
    ] });
    let cat = |v: &V, t: &str| -> (Option<String>, Option<String>) {
        v.v.main
            .query_row(
                "SELECT c.name, d.cat_source FROM d_txn d LEFT JOIN category c ON c.id = d.category_id \
                 WHERE d.txn_id = ?1 AND d.line_no = 0",
                [t],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    };
    // A payment with no category gets the category with the most money.
    let id = add_bill(&mut v, Some(&third));
    v.run(
        "bill.read",
        json!({ "id": id, "date": "2026-12-10", "total": 150.0, "details": items }),
    )
    .unwrap();
    assert_eq!(
        cat(&v, &third),
        (Some("Food Out".into()), Some("bill".into()))
    );
    // The bill says what was bought, so it beats a rule on the payee.
    assert_eq!(
        cat(&v, &kirana),
        (Some("Provisions".into()), Some("rule".into()))
    );
    let id = add_bill(&mut v, Some(&kirana));
    v.run(
        "bill.read",
        json!({ "id": id, "date": "2026-12-09", "total": 402.0, "details": items }),
    )
    .unwrap();
    assert_eq!(
        cat(&v, &kirana),
        (Some("Food Out".into()), Some("bill".into()))
    );
    // The user's own pick beats the bill.
    let shopping = cat_id(&v, "shopping");
    v.run(
        "txn.categorise",
        json!({ "id": kirana, "category_id": shopping }),
    )
    .unwrap();
    assert_eq!(
        cat(&v, &kirana),
        (Some("Shopping".into()), Some("txn".into()))
    );
    v.healthy();
}

#[test]
fn copies_in_two_wordings_are_merged_or_listed() {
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
                    "2026-11-12",
                    -3816_00,
                    "FLIPKART INTERNET PVT L -BANGALORE",
                    96_184_00,
                    0,
                ),
                line(
                    "2026-11-12",
                    -3816_00,
                    "Flipkart Internet Pvt",
                    92_368_00,
                    1,
                ),
                line(
                    "2026-11-25",
                    -3247_00,
                    "LE GRAND MANDI -OLDTOWNXY",
                    89_121_00,
                    2,
                ),
                line("2026-11-25", -3247_00, "Le Grand Mandi", 85_874_00, 3),
            ],
            85_874_00,
            "2026-11-25",
        ),
    )
    .unwrap();
    let a = v.txn_id("FLIPKART INTERNET PVT L -BANGALORE");
    let b = v.txn_id("Flipkart Internet Pvt");
    // Listed in one and the same read, they are both real.
    let (_, r) = v.run("txn.merge_copies", json!({})).unwrap();
    assert_eq!(r["hidden"], 0);
    // An older version saved the second wording in a later read (its bank
    // shows no balance).
    for t in ["Flipkart Internet Pvt", "Le Grand Mandi"] {
        v.v.main
            .execute(
                "INSERT INTO import_run (id, connector_id, started_at, lines, added, matched, held, created_at, updated_at) \
                 SELECT 'r-' || ?1, connector_id, started_at, 0, 0, 0, 0, created_at, updated_at FROM import_run LIMIT 1",
                [t],
            )
            .unwrap();
        v.v.main
            .execute(
                "UPDATE observation SET run_id = 'r-' || ?1 WHERE text = ?1",
                [t],
            )
            .unwrap();
    }
    v.v.main
        .execute("UPDATE observation SET balance_minor = NULL", [])
        .unwrap();
    let c = v.txn_id("LE GRAND MANDI -OLDTOWNXY");
    let d = v.txn_id("Le Grand Mandi");
    // Both Le Grand copies have a note: left for the user.
    v.run("txn.note", json!({ "id": c, "note": "one" }))
        .unwrap();
    v.run("txn.note", json!({ "id": d, "note": "two" }))
        .unwrap();
    let (_, r) = v.run("txn.merge_copies", json!({})).unwrap();
    assert_eq!(r["hidden"], 1);
    assert_eq!(r["left"].as_array().unwrap().len(), 1);
    let live = |v: &V, id: &str| -> String {
        v.v.main
            .query_row("SELECT status FROM txn WHERE id = ?1", [id], |x| x.get(0))
            .unwrap()
    };
    // Flipkart: neither has work, the older stays.
    assert_ne!(live(&v, &a), "void");
    assert_eq!(live(&v, &b), "void");
    // The user's pick.
    assert!(
        v.run("txn.merge_copies", json!({ "keep": c, "drop": a }))
            .is_err()
    );
    v.run("txn.merge_copies", json!({ "keep": d, "drop": c }))
        .unwrap();
    assert_eq!(live(&v, &c), "void");
    assert_ne!(live(&v, &d), "void");
    v.healthy();
}

fn sub_named(v: &V, name: &str) -> String {
    v.v.main
        .query_row(
            "SELECT id FROM category WHERE name = ?1 AND parent_id IS NULL",
            [name],
            |r| r.get(0),
        )
        .unwrap()
}

/// (category, paise) of every counted line of a payment, in their order.
fn counted(v: &V, t: &str) -> Vec<(Option<String>, i64)> {
    v.v.main
        .prepare(
            "SELECT c.name, d.amount_minor FROM d_txn d LEFT JOIN category c ON c.id = d.category_id \
             WHERE d.txn_id = ?1 ORDER BY d.line_no",
        )
        .unwrap()
        .query_map([t], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn a_bill_with_items_in_several_categories_counts_in_each() {
    let mut v = bill_vault();
    let third = v.txn_id(THIRD);
    let id = add_bill(&mut v, Some(&third));
    let item = |d: &str, a: f64, c: &str| json!({ "description": d, "amount": a, "category": { "category": c } });
    // 140 of items and 10 of charges; one item has no category of its own.
    let items = json!([
        item("Rice", 70.0, "Groceries"),
        item("Soap", 40.0, "Personal Care"),
        { "description": "Bag", "amount": 30.0 },
        { "description": "Sub Total", "amount": 140.0 },
    ]);
    let read = |sub: &str, cat: &str| {
        json!({ "id": id, "date": "2026-12-10", "total": 150.0,
        "details": { "category": { "category": cat, "subcategory": sub }, "items": items } })
    };
    v.run("bill.read", read("", "Groceries")).unwrap();
    assert_eq!(
        counted(&v, &third),
        [
            (Some("Groceries".into()), -107_15),
            (Some("Personal Care".into()), -42_85)
        ]
    );
    let row = |v: &V| {
        views::txns(&v.v.main, &views::TxnFilter::default())
            .unwrap()
            .into_iter()
            .find(|r| r.id == third)
            .unwrap()
    };
    let parts: Vec<i64> = row(&v).parts.iter().map(|p| p.1).collect();
    assert_eq!(parts, [107_15, 42_85]);
    v.healthy();
    // The month counts each part in its own category, and the sum is the payment.
    let care = sub_named(&v, "Personal Care");
    let month: i64 =
        v.v.main
            .query_row(
                "SELECT expense_minor FROM d_month_category WHERE category_id = ?1",
                [&care],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(month, 42_85);
    // A category that the user gives the payment is for all of it; undo brings the parts back.
    let (own, _) = v
        .run(
            "txn.categorise",
            json!({ "id": third, "category_id": care }),
        )
        .unwrap();
    assert_eq!(
        counted(&v, &third),
        [(Some("Personal Care".into()), -150_00)]
    );
    assert!(row(&v).parts.is_empty());
    v.run("undo", json!({ "target": own })).unwrap();
    assert_eq!(counted(&v, &third).len(), 2);
    // Without the bill it is one payment again.
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    assert_eq!(counted(&v, &third), [(None, -150_00)]);
    v.healthy();
}

#[test]
fn a_meal_is_one_category_whatever_is_on_the_bill() {
    let mut v = bill_vault();
    let third = v.txn_id(THIRD);
    let id = add_bill(&mut v, Some(&third));
    v.run(
        "bill.read",
        json!({ "id": id, "date": "2026-12-10", "total": 150.0, "details": {
            "category": { "category": "Food Out", "subcategory": "Lunch" },
            "items": [
                { "description": "Thali", "amount": 100.0, "category": { "category": "Food Out", "subcategory": "Lunch" } },
                { "description": "Water", "amount": 50.0, "category": { "category": "Groceries" } }
            ] } }),
    )
    .unwrap();
    assert_eq!(counted(&v, &third).len(), 1);
    v.healthy();
}

const THIRD: &str = "UPI/DR/777788889999/THIRD/YESB/t@ybl/x";

/// (category name, where it comes from) of a payment.
fn cat_of(v: &V, t: &str) -> (Option<String>, String) {
    v.v.main
        .query_row(
            "SELECT c.name, d.cat_source FROM d_txn d LEFT JOIN category c ON c.id = d.category_id \
             WHERE d.txn_id = ?1 ORDER BY d.line_no LIMIT 1",
            [t],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

fn from_bill(name: &str) -> (Option<String>, String) {
    (Some(name.into()), "bill".into())
}

fn no_cat() -> (Option<String>, String) {
    (None, "none".into())
}

#[test]
fn a_bill_with_only_one_category_for_all_gives_it_to_the_payment() {
    let mut v = bill_vault();
    let third = v.txn_id(THIRD);
    assert_eq!(cat_of(&v, &third), no_cat());
    let id = add_bill(&mut v, Some(&third));
    let details = json!({
        "category": { "category": "Groceries", "subcategory": "" },
        "items": [{ "description": "Sweet", "amount": 150.0 }]
    });
    v.run(
        "bill.read",
        json!({ "id": id, "date": "2026-12-10", "total": 150.0, "details": details }),
    )
    .unwrap();
    assert_eq!(cat_of(&v, &third), from_bill("Groceries"));
    // A change of the bill, an unlink and its undo all reach the payment.
    v.run(
        "bill.edit",
        json!({ "id": id, "details": { "category": { "category": "Food Out" } } }),
    )
    .unwrap();
    assert_eq!(cat_of(&v, &third), from_bill("Food Out"));
    let (unlink, _) = v.run("bill.unlink", json!({ "id": id })).unwrap();
    assert_eq!(cat_of(&v, &third), no_cat());
    v.run("undo", json!({ "target": unlink })).unwrap();
    assert_eq!(cat_of(&v, &third), from_bill("Food Out"));
    // The owner's own category always wins.
    let own: String =
        v.v.main
            .query_row(
                "SELECT id FROM category WHERE name = 'Groceries' AND parent_id IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    v.run("txn.categorise", json!({ "id": third, "category_id": own }))
        .unwrap();
    assert_eq!(cat_of(&v, &third), (Some("Groceries".into()), "txn".into()));
    v.healthy();
}

#[test]
fn a_bill_read_before_its_payment_came_gives_the_category_at_the_import() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run(
        "bill.read",
        json!({ "id": id, "date": "2026-12-11", "total": 77.0, "merchant": "NEW PLACE",
                "details": { "items": [
                    { "description": "Tea", "amount": 77.0, "category": { "category": "No Such Name" } }
                ], "category": { "category": "Food Out" } } }),
    )
    .unwrap();
    let conn: String =
        v.v.main
            .query_row("SELECT id FROM connector", [], |r| r.get(0))
            .unwrap();
    let text = "UPI/DR/121212121212/NEW PLACE/YESB/n@ybl/x";
    v.import(
        &conn,
        &read(
            vec![line("2026-12-11", -77_00, text, 1_00, 9)],
            1_00,
            "2026-12-11",
        ),
    )
    .unwrap();
    let t = v.txn_id(text);
    assert_eq!(bill_state(&v, &id).1, Some(t.clone()));
    // The item's category is not in this vault, so the whole bill's counts.
    assert_eq!(cat_of(&v, &t), from_bill("Food Out"));
    assert_eq!(check::derived(&mut v.v.main).unwrap(), Vec::<String>::new());
}

#[test]
fn a_total_saved_as_an_item_is_dropped_once_and_can_come_back() {
    let mut v = bill_vault();
    let (third, kirana) = (v.txn_id(THIRD), v.txn_id(KIRANA));
    let details = json!({ "item_total": 300.0, "items": [
        { "description": "Sweet", "amount": 150.0 }, { "description": "Item Total Amount", "amount": 150.0 }
    ] });
    let id = add_bill(&mut v, Some(&third));
    v.run(
        "bill.read",
        json!({ "id": id, "date": "2026-12-10", "total": 150.0, "details": details }),
    )
    .unwrap();
    // This one's items are already given out: line numbers must not move.
    let shared = add_bill(&mut v, Some(&kirana));
    let mut given = details.clone();
    given["assign"] = json!([{ "line": 0, "people": ["Asha"], "me": true }]);
    v.run(
        "bill.read",
        json!({ "id": shared, "date": "2026-12-09", "total": 402.0, "details": given }),
    )
    .unwrap();
    let items = |v: &V, id: &str| -> (i64, f64) {
        v.v.main
            .query_row(
                "SELECT json_array_length(details, '$.items'), json_extract(details, '$.item_total') \
                 FROM bill WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    };
    let (cmd, r) = v.run("bill.drop_totals", json!({})).unwrap();
    assert_eq!(r, json!({ "fixed": 1, "left": 1 }));
    assert_eq!(items(&v, &id), (1, 150.0));
    assert_eq!(items(&v, &shared), (2, 300.0));
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(items(&v, &id), (2, 300.0));
    assert!(Command::parse_client("bill.drop_totals", &json!({})).is_err());
    v.healthy();
}

#[test]
fn item_rows_follow_a_read_an_edit_and_an_undo() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    let items = |v: &V| -> i64 {
        v.v.main
            .query_row(
                "SELECT count(*) FROM d_bill_item WHERE bill_id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert_eq!(items(&v), 0);
    let two = json!({"items": [
        {"description": "Tea", "qty": 2, "rate": 10.0, "amount": 20.0},
        {"description": "Bun", "qty": 1, "amount": 15.0}
    ], "fees": [{"label": "Packing", "amount": 5.0}]});
    let (c, _) = v
        .run("bill.read", json!({"id": id, "merchant": "Cafe", "date": "2026-12-10", "total": 40.0, "details": two}))
        .unwrap();
    assert_eq!(items(&v), 2);
    let charges: i64 =
        v.v.main
            .query_row(
                "SELECT count(*) FROM d_bill_charge WHERE bill_id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(charges, 1);
    assert!(
        pennywise_store::items::mismatches(&v.v.main)
            .unwrap()
            .is_empty()
    );
    // the bill the screen gets carries the rows
    let b = pennywise_store::bill::list(&v.v.main).unwrap();
    assert_eq!(b[0].items.len(), 2);
    assert_eq!(b[0].items[0]["rate_minor"], 1000);
    // undo the read: the rows go with it
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(items(&v), 0);
    assert!(
        pennywise_store::items::mismatches(&v.v.main)
            .unwrap()
            .is_empty()
    );
    v.healthy();
}

#[test]
fn split_pick_rows_follow_the_splitter_and_an_undo() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let detail = json!({
        "people": ["Asha"],
        "items": [
            {"line": 1, "people": ["You", "Asha"], "mode": "even", "values": {}},
            {"line": "club-1", "people": ["You", "Asha"], "mode": "shares", "values": {"You": 2, "Asha": 1}}
        ],
        "clubs": [{"id": "club-1", "name": "Mandi", "lines": [2, 3]}],
        "overrides": {"Asha": 50}
    });
    let (c, _) = v
        .run("split.set", json!({"txn_id": t, "shares": [{"name": "Asha", "amount_minor": 5000}], "detail": detail}))
        .unwrap();
    fn n(v: &V, q: &str) -> i64 {
        v.v.main.query_row(q, [], |r| r.get(0)).unwrap()
    }
    assert_eq!(n(&v, "SELECT count(*) FROM d_split_item"), 4);
    assert_eq!(n(&v, "SELECT count(*) FROM d_split_club"), 2);
    assert_eq!(
        n(
            &v,
            "SELECT amount_minor FROM d_split_override WHERE person = 'Asha'"
        ),
        5000
    );
    assert_eq!(
        n(
            &v,
            "SELECT value_e6 FROM d_split_item WHERE person = 'You' AND line = 'club-1'"
        ),
        2_000_000
    );
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(n(&v, "SELECT count(*) FROM d_split_item"), 0);
    v.healthy();
}

#[test]
fn a_split_payments_own_lines_take_the_bills_category() {
    let mut v = bill_vault();
    let kirana = v.txn_id(KIRANA);
    let id = add_bill(&mut v, Some(&kirana));
    v.run(
        "bill.edit",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
                "details": { "manual": true,
                  "category": { "category": "Groceries", "subcategory": "" },
                  "items": [
                    { "description": "Dal", "qty": 1, "amount": 200.0 },
                    { "description": "Soap", "qty": 1, "amount": 100.0 },
                    { "description": "Chips", "qty": 1, "amount": 100.0 } ] } }),
    )
    .unwrap();
    // No category picked on the items: my lines get the bill's, the lent line none.
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [
            { "line": 0, "people": ["Asha"] },
            { "line": 1 },
            { "line": 2, "people": ["Ravi"], "me": false } ] }),
    )
    .unwrap();
    let got = lines(&v, &kirana);
    let name = |id: &str| -> String {
        v.v.main
            .query_row("SELECT name FROM category WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    };
    let mine: Vec<_> = got.iter().filter(|(_, _, f)| f.is_none()).collect();
    assert_eq!(mine.len(), 1, "{got:?}");
    assert!(
        ["Groceries", "Provisions"]
            .contains(&name(mine[0].1.as_deref().expect("my part has a category")).as_str())
    );
    assert!(
        got.iter()
            .all(|(_, c, f)| f.as_deref() != Some("lent") || c.is_none()),
        "{got:?}"
    );
    // the list row shows it too
    let f = pennywise_store::views::TxnFilter::default();
    let rows = pennywise_store::views::txns(&v.v.main, &f).unwrap();
    let row = rows.iter().find(|r| r.id == kirana).unwrap();
    assert!(row.category_id.is_some(), "the row has a category");
    v.healthy();
}

/// A pick on an item of a split bill, and a pick for the whole payment (also as a rule for
/// its payee), change my part; who owes what stays, also after someone paid back.
#[test]
fn the_category_of_a_split_payment_can_be_changed() {
    let mut v = bill_vault();
    let kirana = v.txn_id(KIRANA);
    let id = add_bill(&mut v, Some(&kirana));
    v.run(
        "bill.edit",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
                "details": { "manual": true, "category": { "category": "Food Out", "subcategory": "Dinner" },
                  "items": [
                    { "description": "Eggs", "qty": 1, "amount": 102.0 },
                    { "description": "Drinks", "qty": 1, "amount": 300.0 } ] } }),
    )
    .unwrap();
    let (dinner, other) = (
        cat_id(&v, "food_out.dinner"),
        cat_id(&v, "groceries.produce"),
    );
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [
            { "line": 0, "people": ["Asha"] },
            { "line": 1, "people": ["Asha"], "category_id": other } ] }),
    )
    .unwrap();
    let lent = |v: &V| -> Vec<i64> {
        v.v.main
            .prepare("SELECT amount_minor FROM d_txn WHERE txn_id = ?1 AND flow = 'lent'")
            .unwrap()
            .query_map([&kirana], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let mine = |v: &V| -> Vec<(i64, Option<String>)> {
        v.v.main
            .prepare("SELECT amount_minor, category_id FROM d_txn WHERE txn_id = ?1 AND coalesce(flow, '') <> 'lent' ORDER BY line_no")
            .unwrap()
            .query_map([&kirana], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let owed = lent(&v);
    let total: i64 = mine(&v).iter().map(|x| x.0).sum();
    assert_eq!(mine(&v).len(), 2);
    let share: String =
        v.v.main
            .query_row(
                "SELECT id FROM split_share WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    v.run("split.settle", json!({ "id": share })).unwrap();

    // The first item goes to the other category too: one category is left.
    let both = json!({ "txn_id": kirana, "bill_id": id, "items": [
        { "line": 0, "category_id": other, "mine_minor": 51_00 },
        { "line": 1, "category_id": other, "mine_minor": 150_00 } ] });
    let (cmd, _) = v.run("split.category", both).unwrap();
    assert_eq!(mine(&v), [(total, Some(other.clone()))]);
    assert_eq!(lent(&v), owed);
    assert_eq!(details(&v, &id)["assign"][0]["category_id"], json!(other));
    assert_eq!(details(&v, &id)["assign"][0]["people"], json!(["Asha"]));
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(mine(&v).len(), 2);
    // Two categories: the larger is first, and they add up.
    let two = json!({ "txn_id": kirana, "bill_id": id, "items": [
        { "line": 0, "category_id": dinner, "mine_minor": 51_00 },
        { "line": 1, "category_id": other, "mine_minor": 150_00 } ] });
    v.run("split.category", two).unwrap();
    let got = mine(&v);
    assert_eq!(got[0].1, Some(other.clone()));
    assert_eq!(got.iter().map(|x| x.0).sum::<i64>(), total);
    // "All from this payee" changes this payment as well.
    v.run(
        "payee.teach",
        json!({ "txn_id": kirana, "category_id": dinner }),
    )
    .unwrap();
    assert!(
        mine(&v)
            .iter()
            .all(|x| x.1.as_deref() == Some(dinner.as_str()))
    );
    assert_eq!(lent(&v), owed);
    v.healthy();
}

#[test]
fn the_activity_log_tells_each_saved_change_and_keeps_undone_ones() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let groceries = cat_id(&v, "groceries");
    v.run("txn.note", json!({"id": t, "note": "for the party"}))
        .unwrap();
    let (c, _) = v
        .run("txn.categorise", json!({"id": t, "category_id": groceries}))
        .unwrap();
    v.run("undo", json!({"target": c})).unwrap();
    let all = pennywise_store::activity::list(&v.v.main, None, 50, None, "all", None).unwrap();
    let text = |e: &pennywise_store::activity::Entry| -> Vec<String> {
        e.items
            .iter()
            .flat_map(|i| i.changes.iter())
            .map(|c| match (&c.from, &c.to, &c.text) {
                (Some(a), Some(b), _) => format!("{}: {a} -> {b}", c.label),
                (_, _, Some(t)) => format!("{}: {t}", c.label),
                _ => c.label.clone(),
            })
            .collect()
    };
    let lines: Vec<String> = all.iter().flat_map(text).collect();
    assert!(
        lines.iter().any(|l| l == "Note: “for the party”"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("Category: No category -> ")),
        "{lines:?}"
    );
    // the entry names the payment
    let e = all.iter().find(|e| e.cmd_id == c).unwrap();
    assert_eq!(e.title, "Changed a category");
    assert!(
        !e.items[0].name.is_empty() && e.items[0].amount.contains("402"),
        "{:?}",
        e.items[0]
    );
    // the undo is its own entry, and the entry it undid is marked, not removed
    assert!(all.iter().any(|e| e.is_undo));
    assert!(all.iter().any(|e| e.cmd_id == c && e.undone));
    // only this payment
    let mine = pennywise_store::activity::list(&v.v.main, None, 50, Some(&t), "all", None).unwrap();
    assert!(
        mine.iter()
            .any(|e| text(e).iter().any(|l| l.starts_with("Note")))
    );
    let other = v.txn_id(OTHER);
    let theirs =
        pennywise_store::activity::list(&v.v.main, None, 50, Some(&other), "all", None).unwrap();
    assert!(
        theirs
            .iter()
            .all(|e| text(e).iter().all(|l| !l.contains("for the party")))
    );
}

#[test]
fn a_payment_made_for_others_still_shows_its_bills_category_on_the_row() {
    let mut v = bill_vault();
    let kirana = v.txn_id(KIRANA);
    let id = add_bill(&mut v, Some(&kirana));
    v.run(
        "bill.edit",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
                "details": { "manual": true,
                  "category": { "category": "Groceries", "subcategory": "" },
                  "items": [ { "description": "Dal", "qty": 1, "amount": 402.0 } ] } }),
    )
    .unwrap();
    // Everything is for Ravi: none of it is my spending.
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [ { "line": 0, "people": ["Ravi"], "me": false } ] }),
    )
    .unwrap();
    let rows =
        pennywise_store::views::txns(&v.v.main, &pennywise_store::views::TxnFilter::default())
            .unwrap();
    let row = rows.iter().find(|r| r.id == kirana).unwrap();
    assert!(
        row.category_id.is_some() || row.bill_category_id.is_some(),
        "the row names a category"
    );
    v.healthy();
}

#[test]
fn the_activity_log_names_people_amounts_and_bills() {
    let mut v = bill_vault();
    let kirana = v.txn_id(KIRANA);
    let id = add_bill(&mut v, Some(&kirana));
    v.run(
        "bill.edit",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
                "details": { "manual": true, "items": [
                    { "description": "Dal", "qty": 1, "amount": 200.0 },
                    { "description": "Soap", "qty": 1, "amount": 202.0 } ] } }),
    )
    .unwrap();
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [ { "line": 0, "people": ["Asha"] }, { "line": 1 } ] }),
    )
    .unwrap();
    let all = pennywise_store::activity::list(&v.v.main, None, 50, None, "all", None).unwrap();
    let said: Vec<String> = all
        .iter()
        .flat_map(|e| e.items.iter())
        .flat_map(|i| i.changes.iter())
        .map(|c| {
            format!(
                "{} {} {:?}",
                c.label,
                c.text.clone().unwrap_or_default(),
                c.to
            )
        })
        .collect();
    assert!(said.iter().any(|l| l.contains("Added Asha")), "{said:?}");
    assert!(said.iter().any(|l| l.starts_with("Lines ")), "{said:?}");
}

fn rcat(v: &V, txn: &str) -> Option<String> {
    v.v.main
        .query_row(
            "SELECT category_id FROM d_txn WHERE txn_id = ?1 ORDER BY line_no LIMIT 1",
            [txn],
            |r| r.get(0),
        )
        .unwrap()
}

#[test]
fn a_custom_rule_sets_the_category_in_order_and_never_over_a_hand_pick() {
    let mut v = bill_vault();
    let (kirana, other) = (v.txn_id(KIRANA), v.txn_id(OTHER));
    let account: String =
        v.v.main
            .query_row("SELECT account_id FROM txn WHERE id = ?1", [&kirana], |r| {
                r.get(0)
            })
            .unwrap();
    let (groceries, shopping) = (cat_id(&v, "groceries"), cat_id(&v, "shopping"));
    let when = json!({ "account_ids": [account], "direction": "out", "amount_min": 10_000 });
    // a rule must say what it does and when
    assert!(
        v.run(
            "rule.add",
            json!({ "name": "x", "cond": {}, "act": { "category_id": groceries } })
        )
        .is_err()
    );
    assert!(
        v.run("rule.add", json!({ "name": "x", "cond": when, "act": {} }))
            .is_err()
    );
    let (c1, r1) = v
        .run(
            "rule.add",
            json!({ "name": "Out: groceries", "cond": when, "act": { "category_id": groceries } }),
        )
        .unwrap();
    // an older payment follows a new rule at once
    assert_eq!(rcat(&v, &kirana).as_deref(), Some(groceries.as_str()));
    assert_eq!(rcat(&v, &other).as_deref(), Some(groceries.as_str()));
    // second rule below: the first still wins; moved up, it wins
    let (_, r2) = v
        .run(
            "rule.add",
            json!({ "name": "Out: shopping", "cond": when, "act": { "category_id": shopping } }),
        )
        .unwrap();
    assert_eq!(rcat(&v, &other).as_deref(), Some(groceries.as_str()));
    v.run("rule.move", json!({ "id": r2["id"], "by": -1 }))
        .unwrap();
    assert_eq!(rcat(&v, &other).as_deref(), Some(shopping.as_str()));
    // a pick made by hand stays
    v.run(
        "txn.categorise",
        json!({ "id": kirana, "category_id": groceries }),
    )
    .unwrap();
    v.run("rule.move", json!({ "id": r1["id"], "by": -1 }))
        .unwrap();
    assert_eq!(rcat(&v, &kirana).as_deref(), Some(groceries.as_str()));
    // off: the rule stops; undo of the add takes the rule away
    v.run("rule.enable", json!({ "id": r2["id"], "enabled": false }))
        .unwrap();
    v.run("rule.enable", json!({ "id": r1["id"], "enabled": false }))
        .unwrap();
    assert_ne!(rcat(&v, &other).as_deref(), Some(shopping.as_str()));
    v.run("rule.enable", json!({ "id": r1["id"], "enabled": true }))
        .unwrap();
    assert_eq!(rcat(&v, &other).as_deref(), Some(groceries.as_str()));
    v.run("undo", json!({ "target": c1 })).unwrap_or_default();
    let list = pennywise_store::rule::list(&v.v.main).unwrap();
    assert_eq!(list.len(), 2, "{} rules", list.len());
    v.healthy();
}

#[test]
fn a_custom_rule_preview_counts_without_writing_and_a_rule_can_join_a_trip() {
    let mut v = bill_vault();
    let other = v.txn_id(OTHER);
    let (_, t) = v
        .run(
            "trip.add",
            json!({ "name": "Goa", "start_on": "2026-12-01", "end_on": "2026-12-02" }),
        )
        .unwrap();
    let rule: pennywise_core::rule::Rule = serde_json::from_value(json!({
        "cond": { "direction": "out", "amount_min": 14_000, "amount_max": 16_000 },
        "act": { "trip_id": t["id"] }
    }))
    .unwrap();
    let p = pennywise_store::rule::preview(&v.v.main, &rule).unwrap();
    assert_eq!(p.matches, 2);
    assert_eq!(p.protected, 0);
    let before: i64 =
        v.v.main
            .query_row("SELECT count(*) FROM custom_rule", [], |r| r.get(0))
            .unwrap();
    assert_eq!(before, 0);
    v.run(
        "rule.add",
        json!({ "name": "Goa", "cond": rule.cond, "act": rule.act }),
    )
    .unwrap();
    let hit: Option<String> =
        v.v.main
            .query_row(
                "SELECT trip_id FROM d_rule_hit WHERE txn_id = ?1",
                [&other],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(hit, Some(t["id"].as_str().unwrap().to_string()));
}

#[test]
fn a_trip_rule_puts_a_payment_in_the_trip_and_taking_it_out_wins() {
    let mut v = bill_vault();
    let other = v.txn_id(OTHER);
    // the trip's dates do not cover the payments; only the rule does
    let (_, t) = v
        .run(
            "trip.add",
            json!({ "name": "Goa", "start_on": "2026-01-01", "end_on": "2026-01-02" }),
        )
        .unwrap();
    let tid = t["id"].as_str().unwrap().to_string();
    v.run(
        "rule.add",
        json!({ "name": "Goa", "cond": { "direction": "out", "amount_min": 14_000, "amount_max": 16_000 },
                "act": { "trip_id": tid } }),
    )
    .unwrap();
    let (trips, _) = pennywise_store::trip::list(&v.v.main).unwrap();
    let trip = trips.iter().find(|x| x.id == tid).unwrap();
    assert!(
        trip.txns.iter().any(|x| x.id == other && x.how == "rule"),
        "{:?}",
        trip.txns.len()
    );
    v.run(
        "trip.member",
        json!({ "trip_id": tid, "txn_id": other, "mode": "remove" }),
    )
    .unwrap();
    let (trips, _) = pennywise_store::trip::list(&v.v.main).unwrap();
    let trip = trips.iter().find(|x| x.id == tid).unwrap();
    assert!(trip.txns.iter().any(|x| x.id == other && x.how == "remove"));
}

#[test]
fn a_from_now_rule_leaves_old_payments_alone_and_an_all_rule_does_not() {
    let mut v = bill_vault();
    let other = v.txn_id(OTHER);
    let shopping = cat_id(&v, "shopping");
    let before = rcat(&v, &other);
    v.run(
        "rule.add",
        json!({ "name": "later", "from_now": true, "cond": { "direction": "out" }, "act": { "category_id": shopping } }),
    )
    .unwrap();
    assert_eq!(rcat(&v, &other), before, "old payments are not touched");
    let stored: String =
        v.v.main
            .query_row("SELECT cond FROM custom_rule", [], |r| r.get(0))
            .unwrap();
    assert!(stored.contains("added_after"), "{stored}");
    v.run(
        "rule.add",
        json!({ "name": "all", "from_now": false, "cond": { "direction": "out" }, "act": { "category_id": shopping } }),
    )
    .unwrap();
    // the first rule is above and does not match old payments, so the second decides
    assert_eq!(rcat(&v, &other).as_deref(), Some(shopping.as_str()));
}

#[test]
fn item_photos_replace_the_old_ones_and_stay_with_their_bill() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run(
        "bill.read",
        json!({ "id": id, "details": { "items": two_items() } }),
    )
    .unwrap();
    let png = b"\x89PNG\r\n\x1a\nfake";
    let blob = pennywise_store::bill::put_photo(&v.v.blobs, png, "image/png").unwrap();
    let photo = |line: i64| json!({ "line": line, "blob_id": blob, "x": 1, "y": 2, "w": 3, "h": 4, "confidence": 0.9 });
    v.run(
        "bill.item_photos",
        json!({ "id": id, "photos": [photo(0), photo(1)] }),
    )
    .unwrap();
    let n = |v: &V| -> i64 {
        v.v.main
            .query_row(
                "SELECT count(*) FROM d_bill_item_photo WHERE bill_id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert_eq!(n(&v), 2);
    // A new run replaces the photos it found again and keeps the others.
    v.run(
        "bill.item_photos",
        json!({ "id": id, "photos": [photo(1)] }),
    )
    .unwrap();
    assert_eq!(n(&v), 2);
    let got = pennywise_store::bill::item_photo(&v.v.main, &v.v.blobs, &id, 1)
        .unwrap()
        .unwrap();
    assert_eq!(got.0, "image/png");
    assert!(
        pennywise_store::bill::item_photo(&v.v.main, &v.v.blobs, &id, 7)
            .unwrap()
            .is_none()
    );
    // Bad input is refused; the command is not a client command.
    assert!(
        v.run(
            "bill.item_photos",
            json!({ "id": id, "photos": [{ "line": 0, "blob_id": "zz" }] })
        )
        .is_err()
    );
    assert!(
        v.run("bill.item_photos", json!({ "id": "nope", "photos": [] }))
            .is_err()
    );
    assert!(Command::parse_client("bill.item_photos", &json!({ "id": id, "photos": [] })).is_err());
    v.healthy();
}

/// The categories found from the names go on the bill as suggestions: the user's
/// own picks and edits stay, an item renamed meanwhile is left alone, undo works.
#[test]
fn categories_found_later_leave_the_rest_of_the_bill() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run(
        "bill.read",
        json!({"id": id, "merchant": "Demo Mart", "date": "2026-04-02", "total": 90.0, "details": {
            "import_key": "old-1",
            "items": [{"description": "Banana", "amount": 40.0}, {"description": "Soap", "amount": 50.0}]}}),
    )
    .unwrap();
    let args = json!({"id": id, "names": ["Banana", "Soep"], "category": {"category": "Groceries", "subcategory": ""},
        "items": [{"category": "Groceries", "subcategory": "Fruit"}, {"category": "Pets", "subcategory": ""}]});
    assert!(Command::parse_client("bill.categories", &args).is_err());
    let (cmd, _) = v.run("bill.categories", args).unwrap();
    let bill =
        |v: &V| serde_json::to_value(&pennywise_store::bill::list(&v.v.main).unwrap()[0]).unwrap();
    let b = bill(&v);
    assert_eq!(b["details"]["category"]["category"], "Groceries");
    assert_eq!(b["items"][0]["subcategory"], "Fruit");
    assert_eq!(b["items"][1]["category"], Value::Null);
    assert_eq!(b["total_minor"], 9000);
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(bill(&v)["items"][0]["category"], Value::Null);
    // A new read keeps the key that says where the bill came from.
    v.run(
        "bill.read",
        json!({"id": id, "total": 90.0, "details": {"items": []}}),
    )
    .unwrap();
    assert_eq!(bill(&v)["details"]["import_key"], "old-1");
    v.healthy();
}

// ------------------------------------------------- several photos of one bill

fn details(v: &V, id: &str) -> Value {
    let s: String =
        v.v.main
            .query_row("SELECT details FROM bill WHERE id = ?1", [id], |r| r.get(0))
            .unwrap();
    serde_json::from_str(&s).unwrap()
}

fn total(v: &V, id: &str) -> Option<i64> {
    v.v.main
        .query_row("SELECT total_minor FROM bill WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
}

fn names(v: &V, id: &str) -> Vec<String> {
    details(v, id)["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["description"].as_str().unwrap().to_string())
        .collect()
}

/// The two screenshots of one order: the items, then the rest with the total.
fn two_shots(v: &mut V) -> (String, String) {
    let (a, b) = (add_bill(v, None), add_bill(v, None));
    v.run(
        "bill.read",
        json!({ "id": a, "merchant": "Demo Kirana", "date": "2026-12-09", "details": {
            "platform": "Demo App", "warnings": ["no total found"],
            "items": [{ "description": "Rice", "amount": 200.0 }, { "description": "Soap", "amount": 40.0 }] } }),
    )
    .unwrap();
    v.run(
        "bill.read",
        json!({ "id": b, "date": "2026-12-09", "total": 402.0, "details": {
            "platform": "Demo App", "order_id": 5512, "delivery_date": "2026-12-12",
            "items": [{ "description": "soap", "amount": 40.0 }, { "description": "Tea", "amount": 150.0 }],
            "fees": [{ "label": "Handling fee", "amount": 12.0 }] } }),
    )
    .unwrap();
    (a, b)
}

#[test]
fn two_screenshots_become_one_bill_and_come_apart_again() {
    let mut v = bill_vault();
    let (a, b) = two_shots(&mut v);
    // The total alone finds the payment; the joined bill keeps it.
    assert_eq!(bill_state(&v, &b).0, "linked");
    let pair = pennywise_store::bill_page::suggest(&v.v.main).unwrap();
    assert_eq!(
        pair,
        vec![json!({ "id": b, "page_id": a, "same_id": false })]
    );

    let (join, r) = v
        .run("bill.join", json!({ "id": a, "page_id": b }))
        .unwrap();
    assert_eq!(
        (&r["id"], &r["page_id"]),
        (&json!(b), &json!(a)),
        "the linked one is the main bill"
    );
    assert_eq!(
        names(&v, &b),
        ["soap", "Tea", "Rice"],
        "the soap is on both photos and counts once"
    );
    let d = details(&v, &b);
    assert_eq!(d["items"][2]["from"], json!(a));
    assert!(d["items"][0].get("from").is_none() && d.get("warnings").is_none());
    let list = pennywise_store::bill::list(&v.v.main).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].merchant.as_deref(), list[0].pages[0]["id"].as_str()),
        (Some("Demo Kirana"), Some(a.as_str()))
    );
    assert!(
        pennywise_store::bill_page::suggest(&v.v.main)
            .unwrap()
            .is_empty()
    );
    // Item prices count a joined item once.
    let goods = pennywise_store::goods::list(&v.v.main).unwrap();
    assert!(goods.iter().all(|g| {
        serde_json::to_value(g).unwrap()["history"]
            .as_array()
            .unwrap()
            .len()
            == 1
    }));
    // A page has no payment of its own.
    let t = v.txn_id(OTHER);
    assert!(v.run("bill.link", json!({ "id": a, "txn_id": t })).is_err());
    assert!(
        v.run("bill.assign", json!({ "id": a, "items": [] }))
            .is_err()
    );
    v.healthy();

    // What the user changes on the joined bill stays when the photo leaves.
    let mut items = d["items"].clone();
    items[1]["amount"] = json!(155.0);
    v.run(
        "bill.edit",
        json!({ "id": b, "merchant": "My Kirana", "details": { "items": items } }),
    )
    .unwrap();
    let (sep, _) = v.run("bill.separate", json!({ "id": a })).unwrap();
    assert_eq!(names(&v, &b), ["soap", "Tea"]);
    assert_eq!(details(&v, &b)["items"][1]["amount"], json!(155.0));
    let list = pennywise_store::bill::list(&v.v.main).unwrap();
    assert_eq!(list.len(), 2);
    assert!(
        list.iter()
            .any(|x| x.merchant.as_deref() == Some("My Kirana"))
    );
    assert_eq!(
        names(&v, &a),
        ["Rice", "Soap"],
        "the photo's own bill never changed"
    );
    // Separated by hand: not asked again.
    assert!(
        pennywise_store::bill_page::suggest(&v.v.main)
            .unwrap()
            .is_empty()
    );
    v.healthy();

    v.run("undo", json!({ "target": sep })).unwrap();
    assert_eq!(names(&v, &b), ["soap", "Tea", "Rice"]);
    v.healthy();
    let _ = join;
}

#[test]
fn undo_of_a_join_and_a_view_that_only_fills_fields() {
    let mut v = bill_vault();
    let (a, b) = two_shots(&mut v);
    let before = (details(&v, &a), details(&v, &b), bill_state(&v, &b));
    let (c, _) = v
        .run(
            "bill.join",
            json!({ "id": b, "page_id": a, "kind": "view" }),
        )
        .unwrap();
    assert_eq!(
        names(&v, &b),
        ["soap", "Tea"],
        "the lines of a view never count"
    );
    assert_eq!(
        pennywise_store::bill::list(&v.v.main).unwrap()[0]
            .merchant
            .as_deref(),
        Some("Demo Kirana")
    );
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(
        (details(&v, &a), details(&v, &b), bill_state(&v, &b)),
        before
    );
    assert_eq!(pennywise_store::bill::list(&v.v.main).unwrap().len(), 2);
    // "Not the same" is remembered.
    v.run("bill.not_same", json!({ "a_id": b, "b_id": a }))
        .unwrap();
    assert!(
        pennywise_store::bill_page::suggest(&v.v.main)
            .unwrap()
            .is_empty()
    );
    v.healthy();
}

#[test]
fn a_page_gives_an_unlinked_bill_its_total_and_its_payment() {
    let mut v = bill_vault();
    let a = add_bill(&mut v, None);
    v.run(
        "bill.read",
        json!({ "id": a, "merchant": "Demo Kirana", "date": "2026-12-09", "details": {
        "items": [{ "description": "Rice", "amount": 402.0 }] } }),
    )
    .unwrap();
    // A screenshot added straight into the bill is a page before it is read.
    let p = add_bill(&mut v, None);
    v.run("bill.join", json!({ "id": a, "page_id": p }))
        .unwrap();
    assert_eq!(bill_state(&v, &a).0, "none");
    let (_, r) = v
        .run(
            "bill.read",
            json!({ "id": p, "total": 402.0, "date": "2026-12-09", "details": { "items": [] } }),
        )
        .unwrap();
    assert_eq!(r["link"], "page");
    assert_eq!(
        bill_state(&v, &a),
        ("linked".into(), Some(v.txn_id(KIRANA)))
    );
    assert_eq!(bill_state(&v, &p), ("none".into(), None));
    // Read again: the page follows its new reading, and so does the bill.
    v.run("bill.read", json!({ "id": p, "total": 402.0, "details": { "items": [{ "description": "Tea", "amount": 9.0 }] } })).unwrap();
    assert_eq!(names(&v, &a), ["Rice", "Tea"]);
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Kirana", "details": { "items": [{ "description": "Red rice", "amount": 393.0 }] } })).unwrap();
    assert_eq!(
        (names(&v, &a), total(&v, &a)),
        (vec!["Red rice".into(), "Tea".into()], Some(402_00))
    );
    // Removing the page takes its lines and total along; undo brings all back.
    let (c, _) = v.run("bill.remove", json!({ "id": p })).unwrap();
    assert_eq!(
        (names(&v, &a), total(&v, &a)),
        (vec!["Red rice".into()], None)
    );
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!((names(&v, &a).len(), total(&v, &a)), (2, Some(402_00)));
    // Removing the main bill frees its page.
    v.run("bill.remove", json!({ "id": a })).unwrap();
    let list = pennywise_store::bill::list(&v.v.main).unwrap();
    assert_eq!((list.len(), list[0].id.as_str()), (1, p.as_str()));
    v.healthy();
}

#[test]
fn a_split_holds_the_lines_it_uses() {
    let mut v = bill_vault();
    let (a, b) = two_shots(&mut v);
    v.run("bill.join", json!({ "id": b, "page_id": a }))
        .unwrap();
    let pick = |line: i64| json!({ "id": b, "items": [{ "line": line, "category_id": null, "people": ["Asha"], "me": true }] });
    v.run("bill.assign", pick(2)).unwrap();
    assert!(
        matches!(v.run("bill.separate", json!({ "id": a })), Err(CmdError::Rejected(m)) if m.contains("split"))
    );
    assert!(v.run("bill.remove", json!({ "id": a })).is_err());
    // Split by a line of the first photo: the other photo may leave.
    v.run("bill.assign", pick(0)).unwrap();
    v.run("bill.separate", json!({ "id": a })).unwrap();
    assert_eq!(names(&v, &b), ["soap", "Tea"]);
    v.healthy();
}

#[test]
fn bills_of_two_payments_are_not_joined() {
    let mut v = bill_vault();
    let (x, y) = (v.txn_id(KIRANA), v.txn_id(OTHER));
    let (a, b) = (add_bill(&mut v, Some(&x)), add_bill(&mut v, Some(&y)));
    assert!(
        v.run("bill.join", json!({ "id": a, "page_id": b }))
            .is_err()
    );
    assert!(
        v.run("bill.join", json!({ "id": a, "page_id": a }))
            .is_err()
    );
    v.run("bill.unlink", json!({ "id": b })).unwrap();
    v.run("bill.join", json!({ "id": a, "page_id": b }))
        .unwrap();
    // A photo is part of one bill only.
    let c = add_bill(&mut v, None);
    assert!(
        v.run("bill.join", json!({ "id": c, "page_id": b }))
            .is_err()
    );
    // A bill with pages brings them along.
    v.run("bill.join", json!({ "id": c, "page_id": a }))
        .unwrap();
    let list = pennywise_store::bill::list(&v.v.main).unwrap();
    assert_eq!(
        (list.len(), list[0].id.as_str(), list[0].pages.len()),
        (1, a.as_str(), 2)
    );
    v.healthy();
}

// ------------------------------------------------------------- "Received it?"

type Row = (String, String, bool, bool);

/// Name, state and date of each delivery on `day`: (name, state + date, ask, by the user).
fn deliveries(v: &V, day: &str) -> Vec<Row> {
    let day = pennywise_core::calendar::Date::parse(day).unwrap();
    pennywise_store::delivery::list(&v.v.main, day)
        .unwrap()
        .into_iter()
        .map(|d| {
            (
                d.name,
                format!("{} {}", d.state, d.due_on),
                d.ask,
                d.by_user,
            )
        })
        .collect()
}

#[test]
fn an_order_waits_until_it_is_received() {
    let mut v = bill_vault();
    assert!(
        deliveries(&v, "2026-12-11").is_empty(),
        "a shop next door sends nothing"
    );
    let (_, b) = two_shots(&mut v);
    let kirana = v.txn_id(KIRANA);
    let row = |s: &str, ask, user| vec![(String::from("UPI/DR"), s.to_string(), ask, user)];
    let on = |v: &V, day: &str| -> Vec<Row> {
        deliveries(v, day)
            .into_iter()
            .map(|r| ("UPI/DR".into(), r.1, r.2, r.3))
            .collect()
    };
    assert_eq!(
        on(&v, "2026-12-11"),
        row("waiting 2026-12-12", false, false)
    );
    assert_eq!(on(&v, "2026-12-12"), row("waiting 2026-12-12", true, false));
    // Old guesses fall off the list; an answer stays.
    assert!(on(&v, "2027-01-20").is_empty());

    v.run(
        "delivery.set",
        json!({ "txn_id": kirana, "action": "date", "due_on": "2026-12-20" }),
    )
    .unwrap();
    assert_eq!(on(&v, "2026-12-12"), row("waiting 2026-12-20", false, true));
    assert_eq!(on(&v, "2027-01-20"), row("waiting 2026-12-20", true, true));
    // An answer on the linked bill is the payment's.
    let (c, _) = v
        .run(
            "delivery.set",
            json!({ "bill_id": b, "action": "received" }),
        )
        .unwrap();
    assert_eq!(
        on(&v, "2026-12-21"),
        row("received 2026-12-20", false, true)
    );
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(on(&v, "2026-12-21"), row("waiting 2026-12-20", true, true));
    v.run(
        "delivery.set",
        json!({ "txn_id": kirana, "action": "auto" }),
    )
    .unwrap();
    assert_eq!(on(&v, "2026-12-12"), row("waiting 2026-12-12", true, false));
    v.run(
        "delivery.set",
        json!({ "txn_id": kirana, "action": "not_online" }),
    )
    .unwrap();
    assert_eq!(
        on(&v, "2026-12-12"),
        row("not_online 2026-12-12", false, true)
    );
    for bad in [
        json!({ "action": "received" }),
        json!({ "txn_id": kirana, "bill_id": b, "action": "received" }),
        json!({ "txn_id": kirana, "action": "date" }),
        json!({ "txn_id": kirana, "action": "date", "due_on": "soon" }),
        json!({ "txn_id": "nobody", "action": "wait" }),
    ] {
        assert!(v.run("delivery.set", bad).is_err());
    }
    v.healthy();
}

#[test]
fn not_yet_asks_again_in_two_days() {
    let mut v = bill_vault();
    let t = v.txn_id(OTHER);
    // Any payment can be waited for by hand.
    v.run("delivery.set", json!({ "txn_id": t, "action": "wait" }))
        .unwrap();
    v.run("delivery.set", json!({ "txn_id": t, "action": "not_yet" }))
        .unwrap();
    let today = pennywise_store::delivery::today(&v.v.main).unwrap();
    let d = &pennywise_store::delivery::list(&v.v.main, today).unwrap()[0];
    let due = today.add_days(2).unwrap().max("2026-12-17".parse_date());
    assert_eq!((d.due_on.clone(), d.ask), (due.to_string(), false));
    v.healthy();
}

trait ParseDate {
    fn parse_date(&self) -> pennywise_core::calendar::Date;
}
impl ParseDate for str {
    fn parse_date(&self) -> pennywise_core::calendar::Date {
        pennywise_core::calendar::Date::parse(self).unwrap()
    }
}

#[test]
fn an_answer_given_before_the_payment_comes_goes_with_the_bill() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Shop", "date": "2026-12-10", "total": 999.0, "details": {
        "platform": "Demo App", "order_id": "X-1" } })).unwrap();
    let was = deliveries(&v, "2026-12-11");
    assert_eq!(
        was,
        [(
            "Demo Shop".into(),
            "waiting 2026-12-17".into(),
            false,
            false
        )]
    );
    v.run(
        "delivery.set",
        json!({ "bill_id": id, "action": "received" }),
    )
    .unwrap();
    let t = v.txn_id(OTHER);
    v.run("bill.link", json!({ "id": id, "txn_id": t }))
        .unwrap();
    let now = pennywise_store::delivery::list(&v.v.main, "2026-12-11".parse_date()).unwrap();
    assert_eq!(
        (now.len(), now[0].txn_id.as_deref(), now[0].state.as_str()),
        (1, Some(t.as_str()), "received")
    );
    // The payment's own answer wins, and "auto" clears both.
    v.run("delivery.set", json!({ "txn_id": t, "action": "wait" }))
        .unwrap();
    assert_eq!(deliveries(&v, "2026-12-11")[0].1, "waiting 2026-12-17");
    v.run("delivery.set", json!({ "txn_id": t, "action": "auto" }))
        .unwrap();
    assert_eq!(deliveries(&v, "2026-12-11"), was);
    // The bill goes: nothing waits for it.
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    v.run("delivery.set", json!({ "bill_id": id, "action": "wait" }))
        .unwrap();
    v.run("bill.remove", json!({ "id": id })).unwrap();
    assert!(deliveries(&v, "2026-12-11").is_empty());
    v.healthy();
}

#[test]
fn what_the_user_typed_stays_when_the_photo_is_read_again() {
    let mut v = vault();
    let id = add_bill(&mut v, None);
    let read = |shop: &str, total: f64, items: Value, time: &str| {
        json!({ "id": id, "merchant": shop, "date": "2026-04-02", "total": total,
            "details": { "items": items, "time": time, "discount": 5.0 } })
    };
    let tea = json!([{ "description": "Tea", "amount": 20.0 }]);
    v.run("bill.read", read("Demo Cfae", 200.0, tea.clone(), "10:00"))
        .unwrap();
    // The editor sends everything; only the shop and the total are new.
    v.run(
        "bill.edit",
        json!({ "id": id, "merchant": "Demo Cafe", "date": "2026-04-02", "total": 20,
            "details": { "items": [{ "description": "Tea", "amount": 20 }] } }),
    )
    .unwrap();
    let get = |v: &V| -> (String, i64, Value) {
        let (m, t, d): (String, i64, String) =
            v.v.main
                .query_row(
                    "SELECT merchant, total_minor, details FROM bill WHERE id = ?1",
                    [&id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
        (m, t, serde_json::from_str(&d).unwrap())
    };
    assert_eq!(get(&v).2["edited"], json!(["merchant", "total"]));
    v.run(
        "bill.edit",
        json!({ "id": id, "details": { "time": null } }),
    )
    .unwrap();
    let two =
        json!([{ "description": "Tea", "amount": 10.0 }, { "description": "Bun", "amount": 10.0 }]);
    v.run("bill.read", read("DEMO CFAE", 2000.0, two.clone(), "11:00"))
        .unwrap();
    let (m, t, d) = get(&v);
    assert_eq!((m.as_str(), t), ("Demo Cafe", 2000));
    // Items were not changed by hand, so the new reading counts; the emptied time stays empty.
    assert_eq!((&d["items"], &d["time"]), (&two, &Value::Null));
    v.run(
        "bill.edit",
        json!({ "id": id, "details": { "items": tea } }),
    )
    .unwrap();
    v.run("bill.read", read("x", 1.0, two, "11:00")).unwrap();
    assert_eq!(get(&v).2["items"], tea);
}

// ------------------------------------------------------------- other kinds

/// A bank that holds these payments: (day, amount, text).
fn bank_with(lines: &[(&str, i64, &str)]) -> (V, String) {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    more(&mut v, &conn, lines);
    (v, conn)
}

fn more(v: &mut V, conn: &str, lines: &[(&str, i64, &str)]) {
    let mut bal = 9_000_000_00;
    let rows = lines
        .iter()
        .enumerate()
        .map(|(i, (d, a, t))| {
            bal += a;
            line(d, *a, t, bal, i as i64)
        })
        .collect();
    v.import(conn, &read(rows, bal, lines.last().unwrap().0))
        .unwrap();
}

fn kind(v: &mut V, total: Option<f64>, date: Option<&str>, details: Value) -> String {
    let id = add_bill(v, None);
    v.run(
        "bill.read",
        json!({ "id": id, "date": date, "total": total, "details": details }),
    )
    .unwrap();
    id
}

const NOTED: &str = "UPI/DR/000011112222/DEMO NAME/YESB/demo@ybl/x";
const TWIN: &str = "UPI/DR/000011113333/DEMO NAME/YESB/demo@ybl/x";

fn upi(reference: &str, remark: &str, is: &str) -> Value {
    json!({ "kind": "upi", "upi": { "ref": reference, "remark": remark, "remark_is": is, "time": "19:05" } })
}

#[test]
fn a_upi_screen_finds_its_payment_by_the_id_and_leaves_room_for_the_bill() {
    let (mut v, _) = bank_with(&[
        ("2026-12-09", -240_00, NOTED),
        ("2026-12-09", -240_00, TWIN),
    ]);
    let a = kind(
        &mut v,
        Some(240.0),
        Some("2026-12-09"),
        upi("000011113333", "for lunch", "note"),
    );
    let twin = v.txn_id(TWIN);
    assert_eq!(bill_state(&v, &a), ("linked".into(), Some(twin.clone())));
    let note = |v: &V, id: &str| views::txn(&v.v.main, id).unwrap().unwrap().note;
    assert_eq!(note(&v, &twin).as_deref(), Some("for lunch"));
    // Another amount: the id alone is no proof.
    let wrong = kind(
        &mut v,
        Some(241.0),
        Some("2026-12-09"),
        upi("000011112222", "x", "note"),
    );
    assert_eq!(bill_state(&v, &wrong).0, "none");
    // The user's own note stays.
    let noted = v.txn_id(NOTED);
    v.run("txn.note", json!({ "id": noted, "note": "mine" }))
        .unwrap();
    kind(
        &mut v,
        Some(240.0),
        Some("2026-12-09"),
        upi("000011112222", "theirs", "note"),
    );
    assert_eq!(note(&v, &noted).as_deref(), Some("mine"));
    // The shop's own bill still links to a payment that has a UPI screen.
    let (mut v, _) = bank_with(&[("2026-12-09", -240_00, NOTED)]);
    let s = kind(
        &mut v,
        Some(240.0),
        Some("2026-12-09"),
        upi("000011112222", "1kg chicken", "item"),
    );
    let b = kind(&mut v, Some(240.0), Some("2026-12-09"), json!({}));
    assert_eq!(bill_state(&v, &s), bill_state(&v, &b));
    assert_eq!(bill_state(&v, &b).0, "linked");
    assert_eq!(note(&v, &v.txn_id(NOTED)), None);
    v.healthy();
}

#[test]
fn a_salary_slip_waits_for_money_in() {
    let slip = json!({ "kind": "salary", "salary": { "month": "2026-11", "net": 38_200_00,
        "gross": 42_000_00, "total_deductions": 3_800_00,
        "earnings": [{ "label": "Basic", "amount": 42_000_00 }], "deductions": [] } });
    let (mut v, conn) = bank_with(&[("2026-11-28", -38_200_00, "NEFT RENT")]);
    let id = kind(&mut v, None, None, slip.clone());
    assert_eq!(bill_state(&v, &id).0, "none");
    more(
        &mut v,
        &conn,
        &[("2026-11-30", 38_200_00, "NEFT DEMO WORKS SALARY")],
    );
    let pay = v.txn_id("NEFT DEMO WORKS SALARY");
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(pay.clone())));
    // The slip says what the money is: Salary, whatever a rule on the payee says.
    let cat: Option<String> = v.v.main.query_row("SELECT c.name FROM d_txn d JOIN category c ON c.id = d.category_id WHERE d.txn_id = ?1", [&pay], |r| r.get(0)).unwrap();
    assert_eq!(cat.as_deref(), Some("Salary"));
    let view = &pennywise_store::bill::list(&v.v.main).unwrap()[0];
    assert_eq!(
        view.facts["checks"][1],
        json!({ "what": "net", "got_minor": 38_200_00, "says_minor": 38_200_00, "ok": true })
    );
    assert!(
        v.run("bill.assign", json!({ "id": id, "items": [] }))
            .is_err()
    );
    // Two equal credits: only a suggestion.
    let (mut v, _) = bank_with(&[
        ("2026-11-30", 38_200_00, "NEFT DEMO WORKS A"),
        ("2026-12-02", 38_200_00, "NEFT DEMO WORKS B"),
    ]);
    let id = kind(&mut v, None, None, slip);
    assert_eq!(bill_state(&v, &id).0, "suggested");
}

#[test]
fn a_dashboard_takes_the_petrol_of_its_day() {
    let dash = |trip: i64, time: Option<&str>| json!({ "kind": "petrol", "trip": { "trip_tenths": trip, "trip_sure": true, "time": time } });
    let (mut v, _) = bank_with(&[
        ("2026-12-01", -300_00, "UPI/DEMO PETROL PUMP/a"),
        ("2026-12-09", -300_00, "UPI/DEMO FUELS/b"),
        ("2026-12-09", -99_00, "UPI/DEMO SHOP/c"),
        ("2026-12-10", -200_00, "POS DEMO FUELS 09:10"),
        ("2026-12-10", -210_00, "POS DEMO FUELS 18:30"),
    ]);
    let none = kind(&mut v, None, Some("2026-12-05"), dash(100, None));
    assert_eq!(bill_state(&v, &none).0, "none");
    kind(&mut v, None, Some("2026-12-01"), dash(50_000, None));
    let b = kind(&mut v, None, Some("2026-12-09"), dash(51_500, None));
    assert_eq!(
        bill_state(&v, &b),
        ("linked".into(), Some(v.txn_id("UPI/DEMO FUELS/b")))
    );
    let view = |v: &V, id: &str| {
        pennywise_store::bill::list(&v.v.main)
            .unwrap()
            .into_iter()
            .find(|x| x.id == id)
            .unwrap()
    };
    assert_eq!(
        view(&v, &b).facts["since"],
        json!({ "on": "2026-12-01", "km_tenths": 1_500, "per_km_minor": 200, "km_per_litre_tenths": null })
    );
    // The pump's own slip goes on the same payment; each photo then knows what the other says.
    let slip = |qty: f64| {
        json!({ "kind": "bill", "fuel": { "pump": "6", "nozzle": "11" },
        "items": [{ "description": "Petrol", "qty": qty, "unit": "L", "rate": 100.0, "amount": 300.0 }] })
    };
    let old = kind(&mut v, Some(300.0), Some("2026-12-01"), slip(3.0));
    let new = kind(&mut v, Some(300.0), Some("2026-12-09"), slip(3.0));
    assert_eq!(
        bill_state(&v, &old),
        ("linked".into(), Some(v.txn_id("UPI/DEMO PETROL PUMP/a")))
    );
    // 150 km on the 3 litres of the fill before.
    for id in [&b, &new] {
        let f = view(&v, id).facts;
        assert_eq!(
            (
                &f["since"]["km_per_litre_tenths"],
                &f["litres_ml"],
                &f["trip_tenths"]
            ),
            (&json!(500), &json!(3_000), &json!(51_500))
        );
    }
    // Two on one day: the nearest in time; with no time the user is asked.
    let c = kind(&mut v, None, Some("2026-12-10"), dash(10, Some("18:20")));
    assert_eq!(
        bill_state(&v, &c),
        ("linked".into(), Some(v.txn_id("POS DEMO FUELS 18:30")))
    );
    let d = kind(&mut v, None, Some("2026-12-10"), dash(10, None));
    assert_eq!(bill_state(&v, &d).0, "suggested");
    v.healthy();
}

#[test]
fn a_petrol_photo_uses_the_time_in_its_file() {
    let (mut v, _) = bank_with(&[
        ("2026-12-10", -200_00, "POS DEMO FUELS 09:10"),
        ("2026-12-10", -210_00, "POS DEMO FUELS 18:30"),
        ("2026-12-22", -300_00, "POS DEMO FUELS LATE"),
    ]);
    let mut n = 0;
    let mut photo = |v: &mut V, taken: Option<&str>| {
        n += 1;
        let (_, r) = v
            .run(
                "bill.add",
                json!({ "blob_id": format!("{n:064}"), "mime": "image/jpeg", "taken": taken }),
            )
            .unwrap();
        let id = r["id"].as_str().unwrap().to_string();
        let d = json!({ "kind": "petrol", "trip": { "trip_tenths": 10, "trip_sure": true } });
        v.run("bill.read", json!({ "id": id, "details": d }))
            .unwrap();
        id
    };
    // The dashboard shows no date and no time: the file knows both.
    let a = photo(&mut v, Some("2026-12-10 18:22:05"));
    assert_eq!(
        bill_state(&v, &a),
        ("linked".into(), Some(v.txn_id("POS DEMO FUELS 18:30")))
    );
    // Paid by card, in the bank two days later: only a question.
    let b = photo(&mut v, Some("2026-12-20 08:00:00"));
    assert_eq!(
        bill_state(&v, &b),
        ("suggested".into(), Some(v.txn_id("POS DEMO FUELS LATE")))
    );
    let far = photo(&mut v, Some("2026-12-19 08:00:00"));
    assert_eq!(bill_state(&v, &far).0, "none");
    // Not a date: the day it was added counts, as before.
    photo(&mut v, Some("0000-00-00 00:00:00"));
    photo(&mut v, Some("₹₹₹₹"));
    v.healthy();
}

#[test]
fn a_ticket_is_paid_weeks_before_and_a_kind_can_be_changed() {
    let (mut v, _) = bank_with(&[
        ("2026-10-01", -450_00, "UPI/DR/1/IRCTC/x"),
        ("2026-12-09", -450_00, "UPI/DR/2/DEMO SHOP/x"),
    ]);
    let t = json!({ "kind": "train", "ticket": { "type": "train", "date": "2026-12-09", "pnr": "0001112223" } });
    let id = kind(&mut v, Some(450.0), None, t);
    let irctc = v.txn_id("UPI/DR/1/IRCTC/x");
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(irctc.clone())));
    // Joined screenshots are for shop bills.
    let shop = kind(&mut v, Some(9.0), Some("2026-12-09"), json!({}));
    assert!(
        v.run("bill.join", json!({ "id": shop, "page_id": id }))
            .is_err()
    );
    assert!(
        v.run("bill.kind", json!({ "id": id, "kind": "boat" }))
            .is_err()
    );
    let (c, _) = v
        .run("bill.kind", json!({ "id": id, "kind": "bill" }))
        .unwrap();
    // The app's own link stays too.
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(irctc.clone())));
    assert_eq!(
        pennywise_store::bill_kind::chosen(&v.v.main, &id)
            .unwrap()
            .as_deref(),
        Some("bill")
    );
    // The pick stays when the photo is read again.
    v.run(
        "bill.read",
        json!({ "id": id, "date": "2026-12-09", "total": 450.0, "details": { "kind": "bill" } }),
    )
    .unwrap();
    assert_eq!(
        pennywise_store::bill_kind::chosen(&v.v.main, &id)
            .unwrap()
            .as_deref(),
        Some("bill")
    );
    let _ = c;
    // A payment the user picked stays with a change of kind.
    v.run("bill.link", json!({ "id": id, "txn_id": irctc }))
        .unwrap();
    v.run("bill.kind", json!({ "id": id, "kind": "train" }))
        .unwrap();
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(irctc)));
    v.healthy();
}

#[test]
fn an_import_that_changes_no_bill_does_not_name_its_payment() {
    let (mut v, conn) = bank_with(&[
        ("2026-12-09", -150_00, "UPI/DR/1/DEMO ONE/x"),
        ("2026-12-09", -150_00, "UPI/DR/2/DEMO TWO/x"),
    ]);
    let id = kind(&mut v, Some(150.0), Some("2026-12-09"), json!({}));
    assert_eq!(bill_state(&v, &id).0, "suggested");
    let imports = |v: &V| {
        pennywise_store::activity::list(&v.v.main, None, 50, None, "all", None)
            .unwrap()
            .into_iter()
            .filter(|e| e.name == "import.commit")
            .collect::<Vec<_>>()
    };
    let at = |v: &V| -> String {
        v.v.main
            .query_row("SELECT updated_at FROM bill WHERE id = ?1", [&id], |r| {
                r.get(0)
            })
            .unwrap()
    };
    assert_eq!(imports(&v).len(), 1);
    let before = at(&v);
    more(
        &mut v,
        &conn,
        &[("2026-12-10", -20_00, "UPI/DR/3/DEMO THREE/x")],
    );
    assert_eq!(at(&v), before);
    let seen = imports(&v);
    assert_eq!((seen.len(), seen[0].items.len(), seen[0].more), (2, 1, 0));
    // What older versions wrote: the same row again, inside an import.
    let args = json!({});
    let meta = CmdMeta {
        cmd_id: "old-import",
        name: "import.commit",
        args: &args,
        client: "fetcher",
    };
    pennywise_store::command::execute(&mut v.v.main, &meta, |tx| {
        tx.execute(
            "UPDATE bill SET updated_at = '2026-12-11T00:00:00.000Z'",
            [],
        )?;
        Ok(json!({}))
    })
    .unwrap();
    assert_eq!(imports(&v).len(), 2);
}

/// A trip costs what it cost me: my part of a split, less a refund. What I pay every
/// month is no trip cost, and a category stands for its subcategories.
#[test]
fn a_trip_counts_my_part_and_follows_its_rules() {
    let mut v = bill_vault();
    v.run(
        "trip.add",
        json!({ "name": "Goa", "start_on": "2026-12-09", "end_on": "2026-12-10" }),
    )
    .unwrap();
    let trip = |v: &V| pennywise_store::trip::list(&v.v.main).unwrap().0.remove(0);
    let agree = |v: &V, want: i64, others: i64| {
        let t = trip(v);
        assert_eq!((t.spent_minor, t.friends_minor), (want, others));
        assert_eq!(t.by_category.iter().map(|c| c.1).sum::<i64>(), want);
        let month = pennywise_store::trip::month_spent(&v.v.main, "2026-12").unwrap();
        assert_eq!(month.iter().map(|m| m.1).sum::<i64>(), want, "Home agrees");
    };
    agree(&v, 702_00, 0);
    let kirana = v.txn_id(KIRANA);
    v.run(
        "split.set",
        json!({ "txn_id": kirana, "shares": [{ "name": "Asha", "amount_minor": 201_00 }] }),
    )
    .unwrap();
    agree(&v, 501_00, 201_00);

    // A category that never counts takes its subcategories along.
    let sub: String =
        v.v.main
            .query_row(
                "SELECT id FROM category WHERE deleted_at IS NULL AND parent_id IN \
                 (SELECT id FROM category WHERE key = 'transport') LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
    let top: String =
        v.v.main
            .query_row(
                "SELECT parent_id FROM category WHERE id = ?1",
                [&sub],
                |r| r.get(0),
            )
            .unwrap();
    let other = v.txn_id(OTHER);
    v.run("txn.categorise", json!({ "id": other, "category_id": sub }))
        .unwrap();
    agree(&v, 501_00, 201_00);
    // On, off and on again: the last answer counts.
    for (never, want) in [
        (true, 351_00),
        (false, 501_00),
        (true, 351_00),
        (false, 501_00),
    ] {
        v.run("trip.never", json!({ "category_id": top, "never": never }))
            .unwrap();
        agree(&v, want, 201_00);
    }

    // A payment of a tracked series stays out, unless the user counts those too.
    let (text, account): (String, String) =
        v.v.main
            .query_row(
                "SELECT text, account_id FROM txn WHERE id = ?1",
                [&other],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
    v.run(
        "recurring.add",
        json!({ "name": text, "account_id": account, "amount_minor": -150_00, "cadence": "monthly", "start_on": "2026-12-01" }),
    )
    .unwrap();
    agree(&v, 351_00, 201_00);
    v.run(
        "setting.set",
        json!({ "key": "trip.count_recurring", "value": true }),
    )
    .unwrap();
    agree(&v, 501_00, 201_00);
    v.healthy();
}

#[test]
fn a_new_name_keeps_the_start_of_a_from_now_rule() {
    let mut v = bill_vault();
    let shopping = cat_id(&v, "shopping");
    let args = json!({ "name": "later", "from_now": true, "cond": { "direction": "out" }, "act": { "category_id": shopping } });
    let (_, r) = v.run("rule.add", args.clone()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let conn: String =
        v.v.main
            .query_row("SELECT id FROM connector LIMIT 1", [], |r| r.get(0))
            .unwrap();
    let text = "UPI/DR/999900001111/NEW SHOP/YESB/new@ybl/x";
    v.import(
        &conn,
        &read(
            vec![line("2026-12-11", -200_00, text, 99_098_00, 0)],
            99_098_00,
            "2026-12-11",
        ),
    )
    .unwrap();
    let id = v.txn_id(text);
    assert_eq!(rcat(&v, &id).as_deref(), Some(shopping.as_str()), "set-up");
    std::thread::sleep(std::time::Duration::from_millis(50));
    // What the editor sends when only the name changed.
    let mut u = args;
    u["id"] = r["id"].clone();
    u["name"] = json!("later on");
    v.run("rule.update", u).unwrap();
    assert_eq!(
        rcat(&v, &id).as_deref(),
        Some(shopping.as_str()),
        "the payment lost the category of its rule"
    );
}

// ---- cases a bug hunt proved wrong once ----

fn waiting(names: [&str; 2]) -> (V, String, String) {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
        "details": { "items": [{ "description": "Dal", "qty": 1, "amount": 201.0 }, { "description": "Soap", "qty": 1, "amount": 201.0 }] } })).unwrap();
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [{ "line": 0, "people": names, "me": true }] }),
    )
    .unwrap();
    let (_, r) = v.run("person.add", json!({ "name": "Asha" })).unwrap();
    (v, conn, r["id"].as_str().unwrap().to_string())
}
fn pay(v: &mut V, conn: &str) -> Vec<(String, i64)> {
    v.import(
        conn,
        &read(
            vec![line("2026-12-09", -402_00, KIRANA, 99_598_00, 0)],
            99_598_00,
            "2026-12-09",
        ),
    )
    .unwrap();
    pennywise_store::split::people(&v.v.main)
        .unwrap()
        .into_iter()
        .map(|p| (p.name, p.owes_minor))
        .collect()
}
#[test]
fn name_add_when_a_waiting_bill_has_both() {
    let (mut v, conn, a) = waiting(["Asha", "Asha K"]);
    assert!(
        v.run("person.name_add", json!({ "id": a, "name": "Asha K" }))
            .is_err()
    );
    let p = pay(&mut v, &conn);
    assert_eq!(
        p.iter().map(|x| x.1).sum::<i64>(),
        134_00,
        "two of three people owe two thirds of 201"
    );
}
#[test]
fn rename_when_a_waiting_bill_has_both() {
    let (mut v, conn, a) = waiting(["Asha", "Ravi"]);
    assert!(
        v.run("person.rename", json!({ "id": a, "name": "Ravi" }))
            .is_err()
    );
    let p = pay(&mut v, &conn);
    assert_eq!(p.iter().map(|x| x.1).sum::<i64>(), 134_00);
}

/// A fill in between with the pump's slip only: its litres were used too.
#[test]
fn km_per_litre_with_a_fill_that_has_no_dashboard_photo() {
    let dash = |trip: i64| json!({ "kind": "petrol", "trip": { "trip_tenths": trip, "trip_sure": true, "time": null } });
    let slip = |q: f64| json!({ "kind": "bill", "fuel": { "pump": "6", "nozzle": "11" }, "items": [{ "description": "Petrol", "qty": q, "unit": "L", "rate": 100.0, "amount": 300.0 }] });
    let (mut v, _) = bank_with(&[
        ("2026-12-01", -300_00, "UPI/DEMO PETROL PUMP/a"),
        ("2026-12-05", -300_00, "UPI/DEMO PETROL PUMP/m"),
        ("2026-12-09", -300_00, "UPI/DEMO FUELS/b"),
    ]);
    kind(&mut v, None, Some("2026-12-01"), dash(50_000));
    kind(&mut v, Some(300.0), Some("2026-12-01"), slip(3.0));
    let m = kind(&mut v, Some(300.0), Some("2026-12-05"), slip(3.0));
    assert_eq!(bill_state(&v, &m).0, "linked");
    let b = kind(&mut v, None, Some("2026-12-09"), dash(52_400));
    let f = pennywise_store::bill::list(&v.v.main)
        .unwrap()
        .into_iter()
        .find(|x| x.id == b)
        .unwrap()
        .facts;
    // 240 km on 3 + 3 litres is 40 km a litre, never 80.
    assert_ne!(f["since"]["km_per_litre_tenths"], json!(800));
}

/// Two names of one person picked on a bill that waits (the list offers the other name as new).
fn two_names(names: [&str; 2]) -> i64 {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let (_, r) = v.run("person.add", json!({ "name": "Asha" })).unwrap();
    let a = r["id"].as_str().unwrap().to_string();
    v.run("person.name_add", json!({ "id": a, "name": "Asha Kumar" }))
        .unwrap();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
        "details": { "items": [{ "description": "Dal", "qty": 1, "amount": 201.0 }, { "description": "Soap", "qty": 1, "amount": 201.0 }] } })).unwrap();
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [{ "line": 0, "people": names, "me": true }] }),
    )
    .unwrap();
    let p = pay(&mut v, &conn);
    v.healthy();
    p.iter().map(|x| x.1).sum()
}
#[test]
fn waiting_bill_with_a_name_and_its_other_name() {
    assert_eq!(two_names(["Asha", "Asha Kumar"]), 100_50);
}
#[test]
fn waiting_bill_with_one_name_in_two_cases() {
    assert_eq!(two_names(["ASHA", "Asha"]), 100_50);
}
#[test]
fn linked_bill_with_a_name_and_its_other_name() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let (_, r) = v.run("person.add", json!({ "name": "Asha" })).unwrap();
    let a = r["id"].as_str().unwrap().to_string();
    v.run("person.name_add", json!({ "id": a, "name": "Asha Kumar" }))
        .unwrap();
    let id = add_bill(&mut v, Some(&t));
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
        "details": { "items": [{ "description": "Dal", "qty": 1, "amount": 201.0 }, { "description": "Soap", "qty": 1, "amount": 201.0 }] } })).unwrap();
    v.run("bill.assign", json!({ "id": id, "items": [{ "line": 0, "people": ["Asha", "Asha Kumar"], "me": true }, { "line": 1, "people": ["Asha"], "me": true }] })).unwrap();
    let p = pennywise_store::split::people(&v.v.main).unwrap();
    assert_eq!(p[0].owes_minor, 201_00);
}

// ---- a whole bill split by percent, amount or shares ----
const TWO: &str =
    r#"[{ "line": 0, "people": ["Asha"], "me": true }, { "line": 1, "people": [], "me": true }]"#;
fn whole_bill(
    whole: serde_json::Value,
    linked_first: bool,
) -> (V, Vec<(String, i64)>, i64, String) {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
        "details": { "items": [{ "description": "Dal", "qty": 1, "amount": 201.0 }, { "description": "Soap", "qty": 1, "amount": 190.0 }] } })).unwrap();
    let picks: serde_json::Value = serde_json::from_str(TWO).unwrap();
    let cmd = json!({ "id": id, "items": picks, "whole": whole });
    if !linked_first {
        let (_, r) = v.run("bill.assign", cmd.clone()).unwrap();
        assert_eq!(r["pending"], true);
    }
    let mut p = pay(&mut v, &conn);
    if linked_first {
        v.run("bill.assign", cmd).unwrap();
        p = shares_of(&v);
    }
    v.healthy();
    let mine: i64 = v.v.main.query_row(
        "SELECT coalesce(-sum(amount_minor), 0) FROM txn_alloc WHERE deleted_at IS NULL AND note = 'My part'", [], |r| r.get(0)).unwrap();
    let detail: String =
        v.v.main
            .query_row(
                "SELECT detail FROM split WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
    (v, p, mine, detail)
}
fn shares_of(v: &V) -> Vec<(String, i64)> {
    let mut st = v.v.main.prepare("SELECT p.name, s.amount_minor FROM split_share s JOIN person p ON p.id = s.person_id WHERE s.deleted_at IS NULL ORDER BY 1").unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn a_bill_split_by_percent_amount_or_shares() {
    for first in [false, true] {
        let w = |mode: &str, values: serde_json::Value| json!({ "mode": mode, "people": ["Asha", "Ravi"], "values": values });
        let (_, p, mine, d) = whole_bill(w("percent", json!({ "Asha": 50, "Ravi": 12.5 })), first);
        assert_eq!(
            (p, mine),
            (
                vec![("Asha".into(), 201_00), ("Ravi".into(), 50_25)],
                150_75
            )
        );
        let d: serde_json::Value = serde_json::from_str(&d).unwrap();
        assert_eq!(
            d["whole"],
            json!({ "mode": "percent", "values": { "Asha": 50.0, "Ravi": 12.5 } })
        );
        assert_eq!(d["overrides"], json!({ "Asha": 201.0, "Ravi": 50.25 }));
        assert_eq!(d["items"][0]["people"], json!(["You", "Asha"]));
        // What is typed stays exact; the rest is shared equally.
        let (_, p, mine, _) = whole_bill(w("amount", json!({ "Asha": 200 })), first);
        assert_eq!(
            (p, mine),
            (
                vec![("Asha".into(), 200_00), ("Ravi".into(), 101_00)],
                101_00
            )
        );
        let (_, p, mine, _) = whole_bill(w("shares", json!({ "Asha": 2 })), first);
        assert_eq!(
            (p, mine),
            (
                vec![("Asha".into(), 201_00), ("Ravi".into(), 100_50)],
                100_50
            )
        );
        // Not me: they pay all of it.
        let (_, p, mine, _) = whole_bill(w("percent", json!({ "You": 0 })), first);
        assert_eq!(
            (p, mine),
            (vec![("Asha".into(), 201_00), ("Ravi".into(), 201_00)], 0)
        );
    }
}

#[test]
fn a_waiting_bill_split_by_percent_follows_a_new_name() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let a = v.run("person.add", json!({ "name": "Asha" })).unwrap().1["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = v.run("person.add", json!({ "name": "Ravi" })).unwrap().1["id"]
        .as_str()
        .unwrap()
        .to_string();
    let id = add_bill(&mut v, None);
    // Read with another total: the percentages go by the real payment.
    v.run(
        "bill.read",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
        "details": { "items": [{ "description": "Dal", "qty": 1, "amount": 100.0 }] } }),
    )
    .unwrap();
    let whole = json!({ "mode": "percent", "people": ["Asha", "Ravi"], "values": { "Asha": 25 , "Ravi": 25 } });
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [], "whole": whole }),
    )
    .unwrap();
    // Both are on the bill: they cannot become one person now.
    assert!(
        v.run("person.merge", json!({ "from_id": r, "into_id": a }))
            .is_err()
    );
    v.run("person.rename", json!({ "id": a, "name": "Asha Kumar" }))
        .unwrap();
    assert_eq!(
        pay(&mut v, &conn),
        vec![
            ("Asha Kumar".to_string(), 100_50),
            ("Ravi".to_string(), 100_50)
        ]
    );
    v.healthy();
}

#[test]
fn a_whole_split_that_does_not_add_up_is_refused() {
    let mut v = vault();
    let id = add_bill(&mut v, None);
    v.run(
        "bill.read",
        json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
        "details": { "items": [{ "description": "Dal", "qty": 1, "amount": 402.0 }] } }),
    )
    .unwrap();
    for (mode, values) in [
        ("percent", json!({ "Asha": 101 })),
        ("percent", json!({ "Asha": 40, "You": 50 })),
        ("amount", json!({ "Asha": 402.01 })),
        ("amount", json!({ "Asha": -1 })),
        ("shares", json!({ "Asha": 0, "You": 0 })),
    ] {
        let w = json!({ "mode": mode, "people": ["Asha"], "values": values });
        assert!(
            v.run("bill.assign", json!({ "id": id, "items": [], "whole": w }))
                .is_err(),
            "{mode} {values}"
        );
    }
}

// ------------------------------------------ nothing changes by itself

/// Everything the user can see or has set on a payment and its bill.
fn all_of(v: &V, bill: &str, txn: &str) -> Value {
    let one = |sql: &str, id: &str| -> Value {
        let s: Option<String> = v.v.main.query_row(sql, [id], |r| r.get(0)).unwrap();
        s.map_or(Value::Null, |s| serde_json::from_str(&s).unwrap())
    };
    json!({
        "link": one("SELECT json_array(link_state, txn_id, source, filed_as) FROM bill WHERE id = ?1", bill),
        "total": one("SELECT json_array(total_minor) FROM bill WHERE id = ?1", bill),
        "set": one("SELECT json_array(json_extract(details, '$.assign'), json_extract(details, '$.assign_whole'), \
            json_extract(details, '$.plan'), json_extract(details, '$.edited')) FROM bill WHERE id = ?1", bill),
        "payment": one("SELECT json_group_array(json_array(line_no, category_id, flow, amount_minor, expense_minor, income_minor)) FROM \
            (SELECT * FROM d_txn WHERE txn_id = ?1 ORDER BY line_no)", txn),
        "note": one("SELECT json_group_array(note) FROM txn_user WHERE txn_id = ?1", txn),
        "shares": one("SELECT json_group_array(json_array(person_id, amount_minor)) FROM (SELECT x.* FROM split_share x \
            JOIN split s ON s.id = x.split_id WHERE s.txn_id = ?1 AND s.deleted_at IS NULL AND x.deleted_at IS NULL ORDER BY person_id)", txn),
    })
}

fn two_items() -> Value {
    json!([{ "description": "Milk", "amount": 300.0, "category": { "category": "Groceries", "subcategory": "" } },
           { "description": "Rice", "amount": 102.0, "category": { "category": "Groceries", "subcategory": "" } }])
}

/// Whatever the app does by itself with a linked bill, what the user set stays:
/// the link, the picks, the split, the plan, the note and the payment's category.
#[test]
fn nothing_the_app_does_changes_what_the_user_set() {
    let blob = "a".repeat(64);
    let read = |id: &str, details: Value| json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": details });
    for setup in ["auto", "user", "categories", "split", "whole"] {
        let mut v = bill_vault();
        let txn = v.txn_id(KIRANA);
        let id = add_bill(&mut v, (setup != "auto").then_some(txn.as_str()));
        v.run("bill.read", read(&id, json!({ "items": two_items(), "category": { "category": "Groceries", "subcategory": "" } })))
            .unwrap();
        assert_eq!(bill_state(&v, &id).0, "linked", "{setup}");
        let food = cat_id(&v, "groceries");
        let person = v.run("person.add", json!({ "name": "Asha" })).unwrap().1["id"].clone();
        match setup {
            "categories" => {
                v.run(
                    "bill.assign",
                    json!({ "id": id, "items": [{ "line": 1, "category_id": food }] }),
                )
                .unwrap();
            }
            "split" => {
                v.run(
                    "bill.assign",
                    json!({ "id": id, "items": [{ "line": 1, "people": ["Asha"], "me": false }] }),
                )
                .unwrap();
            }
            "whole" => {
                v.run("bill.assign", json!({ "id": id, "items": [], "whole": { "mode": "percent", "people": ["Asha"], "values": { "Asha": 40 } } })).unwrap();
            }
            _ => {}
        }
        let _ = person;
        let was = all_of(&v, &id, &txn);
        // The same items in another order, other items, no items, nothing at all.
        let mut turned = two_items();
        turned.as_array_mut().unwrap().reverse();
        let mut steps: Vec<(&str, Value)> = vec![
            (
                "bill.failed",
                json!({ "id": id, "error": "the reader stopped" }),
            ),
            ("bill.read", json!({ "id": id })),
            ("bill.read", json!({ "id": id, "details": { "items": [] } })),
            (
                "bill.item_photos",
                json!({ "id": id, "photos": [{ "line": 1, "blob_id": blob }] }),
            ),
            ("bill.item_photos", json!({ "id": id, "photos": [] })),
            ("bill.guess_scan", json!({})),
            ("bill.drop_totals", json!({})),
            ("bill.relink", json!({})),
            ("transfer.scan", json!({})),
            ("bill.read", read(&id, json!({ "items": turned }))),
        ];
        if !matches!(setup, "split" | "whole") {
            steps.insert(0, ("bill.kind", json!({ "id": id, "kind": "movie" })));
            steps.insert(0, ("bill.kind", json!({ "id": id, "kind": "upi" })));
        }
        if !matches!(setup, "auto" | "user") {
            let other = json!([{ "description": "Something else", "amount": 9.0 }]);
            steps.push((
                "bill.read",
                json!({ "id": id, "total": 9.0, "details": { "items": other } }),
            ));
        }
        for (name, args) in steps {
            v.run(name, args.clone())
                .unwrap_or_else(|e| panic!("{setup}: {name}: {e:?}"));
            assert_eq!(all_of(&v, &id, &txn), was, "{setup}: {name} {args}");
        }
        v.healthy();
    }
}

#[test]
fn a_read_that_fails_keeps_the_bill_and_a_new_bill_still_fails() {
    let mut v = bill_vault();
    let state = |v: &V, id: &str| -> (String, Option<String>) {
        v.v.main
            .query_row("SELECT state, error FROM bill WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap()
    };
    let new = add_bill(&mut v, None);
    v.run("bill.failed", json!({ "id": new, "error": "no" }))
        .unwrap();
    assert_eq!(state(&v, &new).0, "failed");
    v.run(
        "bill.read",
        json!({ "id": new, "merchant": "Demo", "total": 5.0, "details": { "items": two_items() } }),
    )
    .unwrap();
    v.run("bill.failed", json!({ "id": new, "error": "no" }))
        .unwrap();
    assert_eq!(state(&v, &new), ("read".into(), Some("no".into())));
    assert_eq!(total(&v, &new), Some(500));
    assert_eq!(names(&v, &new).len(), 2);
}

/// Until 2026-12-24 a new kind dropped the app's link. The old write is made
/// here by hand, as that version made it.
#[test]
fn a_link_that_a_new_kind_dropped_comes_back_once() {
    let mut v = bill_vault();
    let txn = v.txn_id(KIRANA);
    let lost = |v: &mut V| -> String {
        let id = add_bill(v, None);
        v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": { "items": two_items() } })).unwrap();
        assert_eq!(bill_state(v, &id).0, "linked");
        id
    };
    let id = lost(&mut v);
    let (cmd, _) = v
        .run("bill.kind", json!({ "id": id, "kind": "movie" }))
        .unwrap();
    // What the old version left in the bill and in the history.
    v.v.main.execute("UPDATE bill SET link_state = 'none', txn_id = NULL, certainty = NULL, source = NULL WHERE id = ?1", [&id]).unwrap();
    v.v.main.execute(
        "UPDATE history SET new = json_set(new, '$.link_state', 'none', '$.txn_id', NULL) WHERE cmd_id = ?1 AND tbl = 'bill'",
        [&cmd],
    ).unwrap();
    let n = v.run("bill.relink", json!({})).unwrap().1["linked"].clone();
    assert_eq!(n, json!(1));
    assert_eq!(bill_state(&v, &id), ("linked".into(), Some(txn)));
    // One the user took off since stays off.
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    assert_eq!(
        v.run("bill.relink", json!({})).unwrap().1["linked"],
        json!(0)
    );
    assert!(Command::parse_client("bill.relink", &json!({})).is_err());
    v.healthy();
}

#[test]
fn cut_pictures_stay_with_their_items() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    let read = |items: Value| json!({ "id": id, "total": 402.0, "details": { "items": items } });
    v.run("bill.read", read(two_items())).unwrap();
    assert_eq!(
        pennywise_store::bill::uncropped(&v.v.main, 1).unwrap(),
        vec![id.clone()]
    );
    let blob = "b".repeat(64);
    let photos = json!({ "id": id, "photos": [{ "line": 0, "blob_id": blob }, { "line": 1, "blob_id": blob }] });
    v.run("bill.item_photos", photos).unwrap();
    assert!(
        pennywise_store::bill::uncropped(&v.v.main, 1)
            .unwrap()
            .is_empty()
    );
    let has = |v: &V| -> Vec<i64> {
        v.v.main
            .prepare("SELECT line FROM d_bill_item_photo WHERE bill_id = ?1 ORDER BY line")
            .unwrap()
            .query_map([&id], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    v.run("bill.item_photos", json!({ "id": id, "photos": [] }))
        .unwrap();
    assert_eq!(has(&v), [0, 1], "a run that finds none keeps them");
    // A better cutter looks at it once more, and then never again.
    let left = |v: &V| pennywise_store::bill::uncropped(&v.v.main, 2).unwrap();
    assert_eq!(left(&v), std::slice::from_ref(&id));
    v.run(
        "bill.item_photos",
        json!({ "id": id, "photos": [], "cut": 2 }),
    )
    .unwrap();
    assert!(left(&v).is_empty());
    assert_eq!(has(&v), [0, 1]);
    let mut other = two_items();
    other[1]["description"] = json!("Sugar");
    v.run("bill.read", read(other)).unwrap();
    assert_eq!(has(&v), [0], "the line that is another item now has none");
}

/// A second photo of a bill never adds a line twice because a letter was read
/// in another way, and says before the join what it adds.
#[test]
fn a_second_photo_says_what_it_adds() {
    use pennywise_store::bill_page::adds;
    let mut v = vault();
    let shot = |v: &mut V, total: Option<f64>, items: Value| -> String {
        let id = add_bill(v, None);
        v.run("bill.read", json!({ "id": id, "merchant": "Demo Mart", "date": "2026-12-09", "total": total, "details": { "items": items } })).unwrap();
        id
    };
    let i = |n: &str, a: f64| json!({ "description": n, "amount": a });
    let main = shot(
        &mut v,
        Some(100.0),
        json!([i("Demo Toned Milk", 40.0), i("Demo Chips Red", 20.0)]),
    );
    let what = |v: &V, page: &str, same: &[String]| {
        let a = adds(&v.v.main, &main, page, same).unwrap();
        (
            a["what"].as_str().unwrap().to_string(),
            a["items"].as_i64().unwrap(),
            !a["ask"].is_null(),
        )
    };
    let same = shot(&mut v, Some(100.0), json!([i("DEMO TONNED MILK", 40.0)]));
    assert_eq!(what(&v, &same, &[]), ("same".into(), 0, false));
    let more = shot(
        &mut v,
        None,
        json!([i("Demo Toned Milk", 40.0), i("Demo Tea", 40.0)]),
    );
    assert_eq!(what(&v, &more, &[]), ("more".into(), 1, false));
    let picture = shot(&mut v, None, json!([]));
    assert_eq!(what(&v, &picture, &[]), ("picture".into(), 0, false));
    // The same price and half the name: only the model can say.
    let unsure = shot(&mut v, None, json!([i("Demo Chips Green", 20.0)]));
    assert_eq!(what(&v, &unsure, &[]), ("more".into(), 1, true));
    let yes = ["Demo Chips Green".to_string()];
    assert_eq!(what(&v, &unsure, &yes), ("same".into(), 0, false));
    let (join, _) = v
        .run(
            "bill.join",
            json!({ "id": main, "page_id": unsure, "same": yes }),
        )
        .unwrap();
    assert_eq!(names(&v, &main).len(), 2);
    // Read again, the main bill still knows the answer.
    v.run(
        "bill.read",
        json!({ "id": main, "merchant": "Demo Mart", "date": "2026-12-09", "total": 100.0,
        "details": { "items": [i("Demo Toned Milk", 40.0), i("Demo Chips Red", 20.0)] } }),
    )
    .unwrap();
    assert_eq!(names(&v, &main).len(), 2);
    let _ = join;
    v.run("bill.join", json!({ "id": main, "page_id": more }))
        .unwrap();
    assert_eq!(
        names(&v, &main),
        ["Demo Toned Milk", "Demo Chips Red", "Demo Tea"]
    );
    // The bill adds up now, so a line that may be on it is not added again.
    v.run("bill.separate", json!({ "id": unsure })).unwrap();
    v.run("bill.join", json!({ "id": main, "page_id": unsure }))
        .unwrap();
    assert_eq!(names(&v, &main).len(), 3);
    v.healthy();
}

// ================================================================ HUNT
// Each test says what should be true. A failing one is a finding.

fn it(n: &str, a: f64) -> Value {
    json!({ "description": n, "amount": a })
}
fn amounts(v: &V, id: &str) -> Vec<(String, f64)> {
    details(v, id)["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["description"].as_str().unwrap().to_string(),
                i["amount"].as_f64().unwrap(),
            )
        })
        .collect()
}
/// A main bill (Rice 200) with a page (Tea 150); no payment. Returns (main, page).
fn joined(v: &mut V) -> (String, String) {
    let (a, b) = (add_bill(v, None), add_bill(v, None));
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "date": "2026-11-09", "total": 777.0, "details": { "items": [it("Rice", 200.0)] } })).unwrap();
    v.run(
        "bill.read",
        json!({ "id": b, "date": "2026-11-09", "details": { "items": [it("Tea", 150.0)] } }),
    )
    .unwrap();
    v.run("bill.join", json!({ "id": a, "page_id": b }))
        .unwrap();
    assert_eq!(names(v, &a), ["Rice", "Tea"]);
    (a, b)
}
fn page_reading() -> Value {
    json!({ "items": [it("Tea", 150.0)] })
}

#[test]
fn page_reread_keeps_an_edited_page_line() {
    let mut v = bill_vault();
    let (a, b) = joined(&mut v);
    let mut items = details(&v, &a)["items"].clone();
    items[1]["amount"] = json!(155.0);
    v.run(
        "bill.edit",
        json!({ "id": a, "details": { "items": items } }),
    )
    .unwrap();
    v.run(
        "bill.read",
        json!({ "id": b, "date": "2026-11-09", "details": page_reading() }),
    )
    .unwrap();
    assert_eq!(
        amounts(&v, &a),
        [("Rice".to_string(), 200.0), ("Tea".to_string(), 155.0)]
    );
}

#[test]
fn main_reread_keeps_an_edited_page_line_once() {
    let mut v = bill_vault();
    let (a, _) = joined(&mut v);
    let mut items = details(&v, &a)["items"].clone();
    items[1]["amount"] = json!(155.0);
    v.run(
        "bill.edit",
        json!({ "id": a, "details": { "items": items } }),
    )
    .unwrap();
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "total": 777.0, "details": { "items": [it("Rice", 200.0)] } })).unwrap();
    assert_eq!(
        amounts(&v, &a),
        [("Rice".to_string(), 200.0), ("Tea".to_string(), 155.0)]
    );
}

#[test]
fn a_removed_page_line_stays_removed() {
    for which in ["main", "page"] {
        let mut v = bill_vault();
        let (a, b) = joined(&mut v);
        let items = json!([details(&v, &a)["items"][0]]);
        v.run(
            "bill.edit",
            json!({ "id": a, "details": { "items": items } }),
        )
        .unwrap();
        let r = if which == "main" {
            json!({ "id": a, "merchant": "Demo Mart", "total": 777.0, "details": { "items": [it("Rice", 200.0)] } })
        } else {
            json!({ "id": b, "date": "2026-11-09", "details": page_reading() })
        };
        v.run("bill.read", r).unwrap();
        println!("{which}: {:?}", names(&v, &a));
        assert_eq!(names(&v, &a), ["Rice"], "{which}");
    }
}

/// Picks on the bill's own lines; the page gave nothing they use.
#[test]
fn a_removed_page_line_does_not_come_back_on_a_split_bill() {
    let mut v = bill_vault();
    let txn = v.txn_id(KIRANA);
    let a = add_bill(&mut v, Some(&txn));
    let b = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": { "items": [it("Rice", 402.0)] } })).unwrap();
    v.run(
        "bill.read",
        json!({ "id": b, "date": "2026-12-09", "details": page_reading() }),
    )
    .unwrap();
    v.run("bill.join", json!({ "id": a, "page_id": b }))
        .unwrap();
    let items = json!([details(&v, &a)["items"][0]]);
    v.run(
        "bill.edit",
        json!({ "id": a, "details": { "items": items } }),
    )
    .unwrap();
    v.run(
        "bill.assign",
        json!({ "id": a, "items": [{ "line": 0, "people": ["Asha"], "me": true }] }),
    )
    .unwrap();
    v.run(
        "bill.read",
        json!({ "id": a, "details": { "items": [it("Rice", 402.0)] } }),
    )
    .unwrap();
    assert_eq!(names(&v, &a), ["Rice"]);
}

#[test]
fn a_page_that_gave_the_total_changes_a_split_bill() {
    let mut v = bill_vault();
    let a = add_bill(&mut v, None);
    let b = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "date": "2026-11-09", "details": { "items": [it("Rice", 200.0), it("Tea", 100.0)] } })).unwrap();
    v.run("bill.read", json!({ "id": b, "date": "2026-11-09", "total": 330.0, "details": { "items": [], "discount": 10.0 } })).unwrap();
    v.run("bill.join", json!({ "id": a, "page_id": b }))
        .unwrap();
    v.run(
        "bill.assign",
        json!({ "id": a, "items": [{ "line": 0, "people": ["Asha"], "me": true }] }),
    )
    .unwrap();
    assert_eq!(total(&v, &a), Some(330_00));
    v.run("bill.read", json!({ "id": b, "date": "2026-11-09", "total": 33.0, "details": { "items": [], "discount": 99.0 } })).unwrap();
    assert_eq!(
        (total(&v, &a), &details(&v, &a)["discount"]),
        (Some(330_00), &json!(10.0))
    );
}

#[test]
fn a_whole_split_that_waits_goes_with_a_join() {
    let mut v = bill_vault();
    let (a, b) = (add_bill(&mut v, None), add_bill(&mut v, None));
    for id in [&a, &b] {
        v.run("bill.read", json!({ "id": id, "merchant": "Demo Mart", "date": "2026-11-09", "total": 777.0, "details": { "items": [it("Rice", 200.0)] } })).unwrap();
    }
    v.run("bill.assign", json!({ "id": b, "items": [], "whole": { "mode": "percent", "people": ["Asha"], "values": { "Asha": 40 } } })).unwrap();
    // With picks this is refused ("the other bill is split").
    let r = v.run("bill.join", json!({ "id": a, "page_id": b }));
    assert!(
        r.is_err() || details(&v, &a)["assign_whole"].is_object(),
        "the split is on neither bill the user sees"
    );
}

#[test]
fn a_plan_goes_with_a_join() {
    let mut v = bill_vault();
    let (a, b) = (add_bill(&mut v, None), add_bill(&mut v, None));
    for id in [&a, &b] {
        v.run("bill.read", json!({ "id": id, "merchant": "Demo Mart", "date": "2026-11-09", "total": 777.0, "details": { "items": [it("Rice", 200.0)] } })).unwrap();
    }
    v.run("bill.plan", json!({ "id": b, "note": "for the trip" }))
        .unwrap();
    let r = v.run("bill.join", json!({ "id": a, "page_id": b }));
    assert!(r.is_err() || details(&v, &a)["plan"]["note"] == "for the trip");
}

#[test]
fn a_page_that_fails_after_the_join_still_gives_its_lines() {
    let mut v = bill_vault();
    let (a, b) = (add_bill(&mut v, None), add_bill(&mut v, None));
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "date": "2026-11-09", "total": 777.0, "details": { "items": [it("Rice", 200.0)] } })).unwrap();
    v.run(
        "bill.read",
        json!({ "id": b, "date": "2026-11-09", "details": page_reading() }),
    )
    .unwrap();
    // `reread` in the server.
    v.v.main
        .execute("UPDATE bill SET state = 'reading' WHERE id = ?1", [&b])
        .unwrap();
    v.run("bill.join", json!({ "id": a, "page_id": b }))
        .unwrap();
    v.run("bill.failed", json!({ "id": b, "error": "stopped" }))
        .unwrap();
    assert_eq!(names(&v, &a), ["Rice", "Tea"]);
}

#[test]
fn main_read_while_its_page_is_reading_then_the_page_fails() {
    let mut v = bill_vault();
    let (a, b) = joined(&mut v);
    v.v.main
        .execute("UPDATE bill SET state = 'reading' WHERE id = ?1", [&b])
        .unwrap();
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "total": 777.0, "details": { "items": [it("Rice", 200.0)] } })).unwrap();
    v.run("bill.failed", json!({ "id": b, "error": "stopped" }))
        .unwrap();
    assert_eq!(names(&v, &a), ["Rice", "Tea"]);
}

#[test]
fn undo_of_a_read_does_not_start_it_again() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Mart", "total": 777.0, "details": { "items": [it("Rice", 200.0)] } })).unwrap();
    v.v.main
        .execute("UPDATE bill SET state = 'reading' WHERE id = ?1", [&id])
        .unwrap();
    let (c, _) = v.run("bill.read", json!({ "id": id, "merchant": "Demo Mart", "total": 777.0, "details": { "items": [it("Rlce", 200.0)] } })).unwrap();
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(names(&v, &id), ["Rice"]);
    assert!(
        pennywise_store::bill::unread(&v.v.main).unwrap().is_empty(),
        "the undone bill is in the queue again"
    );
}

#[test]
fn a_bill_taken_off_is_not_linked_by_a_read() {
    // Two payments of one amount on two days.
    const TWO_K: &str = "UPI/DR/777788889999/DEMO KIRANA/YESB/kirana@ybl/y";
    let (mut v, _) = bank_with(&[
        ("2026-12-08", -402_00, TWO_K),
        ("2026-12-09", -402_00, KIRANA),
    ]);
    let (x, y) = (v.txn_id(KIRANA), v.txn_id(TWO_K));
    let id = add_bill(&mut v, Some(&x));
    let r = json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": { "items": two_items() } });
    v.run("bill.read", r.clone()).unwrap();
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    v.run("bill.link", json!({ "id": id, "txn_id": y }))
        .unwrap();
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    v.run("bill.read", r).unwrap();
    let s = bill_state(&v, &id);
    assert_ne!(
        s.0, "linked",
        "the user took it off both payments; now {s:?}, x = {x}"
    );
}

/// The write of the version before 291d697: a new kind drops the app's link.
fn drop_link(v: &mut V, id: &str) {
    let (cmd, _) = v
        .run("bill.kind", json!({ "id": id, "kind": "movie" }))
        .unwrap();
    v.v.main.execute("UPDATE bill SET link_state = 'none', txn_id = NULL, certainty = NULL, source = NULL WHERE id = ?1", [id]).unwrap();
    v.v.main.execute("UPDATE history SET new = json_set(new, '$.link_state', 'none', '$.txn_id', NULL) WHERE cmd_id = ?1 AND tbl = 'bill'", [&cmd]).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
}
fn kirana_bill(v: &mut V) -> String {
    let id = add_bill(v, None);
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": { "items": two_items() } })).unwrap();
    id
}

#[test]
fn relink_never_brings_back_a_rejected_payment() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let id = kirana_bill(&mut v);
    drop_link(&mut v, &id);
    // The user links it again, sees it is wrong, takes it off; later the photo is read again.
    v.run("bill.link", json!({ "id": id, "txn_id": t }))
        .unwrap();
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": { "kind": "movie", "items": two_items() } })).unwrap();
    assert_ne!(bill_state(&v, &id).0, "linked");
    v.run("bill.relink", json!({})).unwrap();
    assert_ne!(bill_state(&v, &id).0, "linked");
}

#[test]
fn relink_leaves_a_payment_that_an_older_bill_took() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let older = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": older, "merchant": "Zed", "date": "2026-11-01", "total": 5.0, "details": { "items": [it("Pen", 5.0)] } })).unwrap();
    let id = kirana_bill(&mut v);
    drop_link(&mut v, &id);
    v.run("bill.link", json!({ "id": older, "txn_id": t }))
        .unwrap();
    v.run("bill.relink", json!({})).unwrap();
    assert_eq!(
        bill_state(&v, &id).0,
        "none",
        "two shop bills on one payment"
    );
}

#[test]
fn relink_leaves_a_payment_merged_into_another() {
    let mut v = bill_vault();
    let (t, o) = (v.txn_id(KIRANA), v.txn_id(OTHER));
    let id = kirana_bill(&mut v);
    drop_link(&mut v, &id);
    v.v.main
        .execute("UPDATE txn SET merged_into = ?2 WHERE id = ?1", [&t, &o])
        .unwrap();
    v.run("bill.relink", json!({})).unwrap();
    assert_eq!(
        bill_state(&v, &id).0,
        "none",
        "linked to a payment no screen shows"
    );
}

#[test]
fn a_new_kind_and_its_read_keep_the_payments_category() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let id = kirana_bill(&mut v);
    assert_eq!(bill_state(&v, &id).0, "linked");
    let was = all_of(&v, &id, &t)["payment"].clone();
    v.run("bill.kind", json!({ "id": id, "kind": "upi" }))
        .unwrap();
    v.run("bill.read", json!({ "id": id, "date": "2026-12-09", "total": 402.0, "details": { "kind": "upi", "items": [], "upi": { "ref": "111122223333" } } })).unwrap();
    assert_eq!(all_of(&v, &id, &t)["payment"], was);
}

#[test]
fn a_kind_the_user_set_wins_over_a_reading_of_before() {
    let mut v = bill_vault();
    let id = kirana_bill(&mut v);
    v.run("bill.kind", json!({ "id": id, "kind": "upi" }))
        .unwrap();
    // The reader took the photo before the pick (or an import that knows no kind).
    v.run(
        "bill.read",
        json!({ "id": id, "total": 402.0, "details": { "kind": "bill", "items": two_items() } }),
    )
    .unwrap();
    assert_eq!(details(&v, &id)["kind"], json!("upi"));
}

#[test]
fn a_page_reread_does_not_lose_a_line_by_its_own_old_line() {
    let mut v = bill_vault();
    let (a, b) = (add_bill(&mut v, None), add_bill(&mut v, None));
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "date": "2026-11-09", "total": 777.0, "details": { "items": [it("Demo Chips Red", 20.0)] } })).unwrap();
    v.run("bill.read", json!({ "id": b, "date": "2026-11-09", "details": { "items": [it("Demo Chips Green", 20.0)] } })).unwrap();
    v.run("bill.join", json!({ "id": a, "page_id": b }))
        .unwrap();
    assert_eq!(names(&v, &a).len(), 2);
    // Read again, one word shorter. What `read_one` asks the model:
    let new = json!({ "items": [it("Demo Chps Grn", 20.0)] });
    let ask = pennywise_store::bill_page::adds_new(&v.v.main, &a, &b, &new).unwrap()["ask"].clone();
    println!("ask: {ask}");
    let on = ask["bill"]
        .as_array()
        .map(|x| x.iter().any(|l| l["name"] == "demo chips green"))
        .unwrap_or(false);
    if on {
        // The right answer to that question is "same": the page's own old line.
        let d = json!({ "items": [it("Demo Chps Grn", 20.0)], "same_lines": { "main": a, "names": ["demo chps grn"] } });
        v.run(
            "bill.read",
            json!({ "id": b, "date": "2026-11-09", "details": d }),
        )
        .unwrap();
    }
    assert_eq!(
        names(&v, &a).len(),
        2,
        "an item is lost: {:?}",
        names(&v, &a)
    );
}

#[test]
fn a_discounted_bill_does_not_lose_an_item() {
    let mut v = bill_vault();
    let (a, b) = (add_bill(&mut v, None), add_bill(&mut v, None));
    // Three packs at 100, 100 off. The first photo shows two of them.
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "date": "2026-11-09", "total": 200.0, "details": { "discount": 100.0, "items": [it("Demo Rice", 100.0), it("Demo Chips Red", 100.0)] } })).unwrap();
    v.run("bill.read", json!({ "id": b, "date": "2026-11-09", "details": { "items": [it("Demo Chips Green", 100.0)] } })).unwrap();
    let adds = pennywise_store::bill_page::adds(&v.v.main, &a, &b, &[]).unwrap();
    println!("{adds}");
    v.run("bill.join", json!({ "id": a, "page_id": b }))
        .unwrap();
    assert_eq!(names(&v, &a).len(), 3);
}

#[test]
fn a_fee_is_not_lost_when_the_items_add_up() {
    let mut v = bill_vault();
    let (a, b) = (add_bill(&mut v, None), add_bill(&mut v, None));
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "date": "2026-11-09", "total": 110.0, "details": { "subtotal": 100.0, "items": [it("Demo Rice", 100.0)], "fees": [{ "label": "Handling fee", "amount": 5.0 }] } })).unwrap();
    v.run("bill.read", json!({ "id": b, "date": "2026-11-09", "details": { "items": [], "fees": [{ "label": "Packaging fee", "amount": 5.0 }] } })).unwrap();
    v.run("bill.join", json!({ "id": a, "page_id": b }))
        .unwrap();
    assert_eq!(details(&v, &a)["fees"].as_array().unwrap().len(), 2);
}

#[test]
fn a_crop_that_ran_during_an_edit_puts_pictures_on_the_right_items() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "total": 60.0, "details": { "items": [it("Rice", 10.0), it("Soap", 20.0), it("Tea", 30.0)] } })).unwrap();
    // `crop` takes the lines now ...
    let lines = pennywise_store::bill::items_for_crop(&v.v.main, &id).unwrap();
    // ... the user removes the first item while the cropper runs (bill-patch.ts `removeItem`) ...
    v.run("bill.edit", json!({ "id": id, "details": { "items": [
        { "description": "Soap", "amount": 20.0, "photo_line": -1 }, { "description": "Tea", "amount": 30.0, "photo_line": -1 }] } })).unwrap();
    // ... and the pictures are saved by the old numbers.
    let photos: Vec<Value> = lines
        .iter()
        .map(|l| json!({ "line": l.0, "blob_id": format!("{:064x}", l.0) }))
        .collect();
    let r = v.run("bill.item_photos", json!({ "id": id, "photos": photos }));
    let got: Vec<(String, String)> = v.v.main.prepare("SELECT i.name, p.blob_id FROM d_bill_item i JOIN d_bill_item_photo p ON p.bill_id = i.bill_id AND p.line = i.line ORDER BY i.line").unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
    let first: Option<String> =
        v.v.main
            .query_row(
                "SELECT max(blob_id) FROM d_bill_item_photo WHERE bill_id = ?1 AND line = 0",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
    println!("{got:?}");
    // Line 0 is the soap now: picture 1 or none, never the rice's (0).
    assert!(
        r.is_err() || first.as_deref() != Some(&format!("{:064x}", 0)),
        "the soap shows the picture of the rice"
    );
}

#[test]
fn an_edit_can_be_undone_after_the_pictures_were_cut() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "total": 60.0, "details": { "items": [it("Rice", 10.0), it("Soap", 20.0)] } })).unwrap();
    let (c, _) = v.run("bill.edit", json!({ "id": id, "details": { "items": [{ "description": "Soap", "amount": 20.0, "photo_line": -1 }] } })).unwrap();
    v.run(
        "bill.item_photos",
        json!({ "id": id, "photos": [{ "line": 0, "blob_id": "a".repeat(64) }] }),
    )
    .unwrap();
    let r = v.run("undo", json!({ "target": c }));
    assert!(r.is_ok(), "{r:?}");
}

#[test]
fn a_whole_split_of_items_with_no_price_reaches_the_payment() {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": { "items": [{ "description": "Thali" }] } })).unwrap();
    v.run("bill.assign", json!({ "id": id, "items": [], "whole": { "mode": "percent", "people": ["Asha"], "values": { "Asha": 50 } } })).unwrap();
    let p = pay(&mut v, &conn);
    assert_eq!(p, [("Asha".to_string(), 201_00)]);
}

#[test]
fn a_locked_month_keeps_its_category_when_a_bill_is_read_again() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let id = kirana_bill(&mut v);
    let was = all_of(&v, &id, &t)["payment"].clone();
    let acc: String =
        v.v.main
            .query_row("SELECT account_id FROM txn WHERE id = ?1", [&t], |r| {
                r.get(0)
            })
            .unwrap();
    v.run(
        "account.reconcile",
        json!({ "account_id": acc, "up_to": "2026-12-10", "balance_minor": 99_298_00 }),
    )
    .unwrap();
    let food = cat_id(&v, "transport");
    assert!(
        v.run("txn.categorise", json!({ "id": t, "category_id": food }))
            .is_err(),
        "the month is locked"
    );
    let mut items = two_items();
    for i in 0..2 {
        items[i]["category"]["category"] = json!("Transport");
    }
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": { "items": items } })).unwrap();
    assert_eq!(all_of(&v, &id, &t)["payment"], was);
}

/// Worst: the pictures are cut by the app itself, after each read and for old bills.
#[test]
fn cut_pictures_do_not_destroy_the_items_of_an_edited_bill() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "total": 60.0, "details": { "items": [it("Rice", 10.0), it("Soap", 20.0), it("Tea", 30.0)] } })).unwrap();
    // The user removed the rice (what bill-patch.ts `removeItem` sends).
    v.run("bill.edit", json!({ "id": id, "details": { "items": [
        { "description": "Soap", "amount": 20.0, "photo_line": -1 }, { "description": "Tea", "amount": 30.0, "photo_line": -1 }] } })).unwrap();
    let shown = |v: &V| {
        pennywise_store::bill::list(&v.v.main).unwrap()[0]
            .items
            .len()
    };
    assert_eq!(shown(&v), 2);
    assert_eq!(
        pennywise_store::bill::uncropped(&v.v.main, 1).unwrap(),
        std::slice::from_ref(&id),
        "crop_old takes this bill by itself"
    );
    v.run(
        "bill.item_photos",
        json!({ "id": id, "photos": [{ "line": 0, "blob_id": "a".repeat(64) }] }),
    )
    .unwrap();
    println!("items now: {}", details(&v, &id)["items"]);
    assert!(
        details(&v, &id)["items"].is_array(),
        "items is a string now"
    );
    assert_eq!(shown(&v), 2);
}

/// The same with a split on the payment, then one more read.
#[test]
fn cut_pictures_leave_a_split_bill() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let id = add_bill(&mut v, Some(&t));
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": { "items": two_items() } })).unwrap();
    let mut items = two_items();
    items[1]["photo_line"] = json!(-1);
    v.run(
        "bill.edit",
        json!({ "id": id, "details": { "items": items } }),
    )
    .unwrap();
    v.run(
        "bill.assign",
        json!({ "id": id, "items": [{ "line": 1, "people": ["Asha"], "me": false }] }),
    )
    .unwrap();
    let was = all_of(&v, &id, &t);
    v.run(
        "bill.item_photos",
        json!({ "id": id, "photos": [{ "line": 0, "blob_id": "a".repeat(64) }] }),
    )
    .unwrap();
    assert_eq!(all_of(&v, &id, &t), was);
    let r = v.run(
        "bill.assign",
        json!({ "id": id, "items": [{ "line": 1, "people": ["Asha"], "me": true }] }),
    );
    assert!(r.is_ok(), "the split cannot be changed any more: {r:?}");
}

#[test]
fn a_no_to_a_payment_is_kept_by_a_read() {
    let mut v = bill_vault();
    let id = kirana_bill(&mut v);
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": { "items": two_items() } })).unwrap();
    let (s, src): (String, Option<String>) =
        v.v.main
            .query_row(
                "SELECT link_state, source FROM bill WHERE id = ?1",
                [&id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
    assert_eq!((s.as_str(), src.as_deref()), ("rejected", Some("user")));
}

#[test]
fn items_kept_as_a_text_are_items_again() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run(
        "bill.read",
        json!({ "id": id, "total": 402.0, "details": { "items": two_items() } }),
    )
    .unwrap();
    v.v.main.execute("UPDATE bill SET details = json_set(details, '$.items', json_extract(details, '$.items') || '') WHERE id = ?1", [&id]).unwrap();
    assert!(details(&v, &id)["items"].is_string());
    let fixed = v.run("bill.repair_items", json!({})).unwrap().1["fixed"].clone();
    assert_eq!(
        (fixed, &details(&v, &id)["items"]),
        (json!(1), &two_items())
    );
    assert_eq!(names(&v, &id).len(), 2);
    assert_eq!(
        v.run("bill.repair_items", json!({})).unwrap().1["fixed"],
        json!(0)
    );
    assert!(Command::parse_client("bill.repair_items", &json!({})).is_err());
    v.healthy();
}

// ---- a second look at those fixes ----
const D: &str = "2026-11-09";
fn mart(v: &mut V, items: Value) -> String {
    let a = add_bill(v, None);
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "date": D, "total": 777.0, "details": { "items": items } })).unwrap();
    a
}
fn pg(v: &mut V, items: Value) -> String {
    let b = add_bill(v, None);
    v.run(
        "bill.read",
        json!({ "id": b, "date": D, "details": { "items": items } }),
    )
    .unwrap();
    b
}
fn join(v: &mut V, a: &str, b: &str) {
    v.run("bill.join", json!({ "id": a, "page_id": b }))
        .unwrap();
}

#[test]
fn a_changed_fee_and_a_main_reread_keep_the_page_items() {
    for (k, val) in [
        ("fees", json!([{ "label": "Delivery", "amount": 7.0 }])),
        ("taxes", json!([{ "rate": 5, "cgst": 1.0, "sgst": 1.0 }])),
    ] {
        let mut v = bill_vault();
        let (a, _b) = joined(&mut v);
        v.run("bill.edit", json!({ "id": a, "details": { k: val } }))
            .unwrap();
        println!("edited {}", details(&v, &a)["edited"]);
        v.run("bill.reading", json!({ "id": a })).unwrap();
        v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "total": 777.0, "details": { "items": [it("Rice", 200.0)] } })).unwrap();
        assert_eq!(names(&v, &a), ["Rice", "Tea"], "{k}");
    }
}
#[test]
fn a_changed_fee_does_not_stop_a_better_page_reading() {
    let mut v = bill_vault();
    let (a, b) = joined(&mut v);
    v.run(
        "bill.edit",
        json!({ "id": a, "details": { "fees": [{ "label": "Delivery", "amount": 7.0 }] } }),
    )
    .unwrap();
    v.run(
        "bill.read",
        json!({ "id": b, "date": D, "details": { "items": [it("Tea", 150.0), it("Oil", 90.0)] } }),
    )
    .unwrap();
    assert_eq!(names(&v, &a), ["Rice", "Tea", "Oil"]);
}
#[test]
fn a_page_that_gave_no_item_yet_gives_them_after_an_edit() {
    let mut v = bill_vault();
    let a = mart(&mut v, json!([it("Rlce", 200.0)]));
    let b = pg(&mut v, json!([]));
    join(&mut v, &a, &b);
    v.run(
        "bill.edit",
        json!({ "id": a, "details": { "items": [it("Rice", 200.0)] } }),
    )
    .unwrap();
    v.run("bill.reading", json!({ "id": b })).unwrap();
    v.run(
        "bill.read",
        json!({ "id": b, "date": D, "details": { "items": [it("Tea", 150.0)] } }),
    )
    .unwrap();
    assert_eq!(names(&v, &a), ["Rice", "Tea"]);
}
#[test]
fn sizes_and_parts_are_not_one_item() {
    for (x, y) in [
        ("Demo Tee XL", "Demo Tee XXL"),
        ("Demo Cells AA", "Demo Cells AAA"),
        ("Demo Novel Part I", "Demo Novel Part II"),
    ] {
        let mut v = bill_vault();
        let a = mart(&mut v, json!([it(x, 499.0)]));
        let b = pg(&mut v, json!([it(y, 499.0)]));
        let adds = pennywise_store::bill_page::adds(&v.v.main, &a, &b, &[]).unwrap();
        join(&mut v, &a, &b);
        println!("{adds} {:?}", names(&v, &a));
        assert_eq!(names(&v, &a).len(), 2, "{x} / {y}");
    }
}
#[test]
fn a_discount_on_the_page_also_hides_an_item() {
    let mut v = bill_vault();
    let a = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "date": D, "total": 200.0, "details": { "items": [it("Demo Rice", 100.0), it("Demo Chips Red", 100.0)] } })).unwrap();
    let b = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": b, "date": D, "details": { "discount": 100.0, "items": [it("Demo Chips Green", 100.0)] } })).unwrap();
    println!(
        "{}",
        pennywise_store::bill_page::adds(&v.v.main, &a, &b, &[]).unwrap()
    );
    join(&mut v, &a, &b);
    assert_eq!(names(&v, &a).len(), 3);
}
fn read402(id: &str) -> Value {
    json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0, "details": { "items": two_items() } })
}
#[test]
fn a_no_to_a_wrong_guess_leaves_room_for_the_right_payment() {
    // Misread total 150: OTHER. The user says no, then the photo is read right.
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "merchant": "Demo", "date": "2026-12-09", "total": 150.0, "details": { "items": two_items() } })).unwrap();
    println!("first {:?}", bill_state(&v, &id));
    assert_eq!(bill_state(&v, &id).1, Some(v.txn_id(OTHER)));
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    v.run("bill.read", read402(&id)).unwrap();
    println!("then {:?}", bill_state(&v, &id));
    assert_ne!(bill_state(&v, &id).0, "rejected");
}
#[test]
fn a_no_then_a_new_kind_finds_its_payment() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "merchant": "Demo", "date": "2026-12-09", "total": 150.0, "details": { "items": two_items() } })).unwrap();
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    v.run("bill.kind", json!({ "id": id, "kind": "upi" }))
        .unwrap();
    v.run("bill.read", json!({ "id": id, "date": "2026-12-09", "total": 402.0, "details": { "kind": "upi", "upi": { "ref": "111122223333" } } })).unwrap();
    // After a "no" the app only suggests.
    assert_eq!(
        bill_state(&v, &id),
        ("suggested".into(), Some(v.txn_id(KIRANA)))
    );
}
#[test]
fn a_join_keeps_the_no_of_the_page() {
    let mut v = bill_vault();
    let b = add_bill(&mut v, None);
    v.run("bill.read", read402(&b)).unwrap();
    assert_eq!(bill_state(&v, &b).0, "linked");
    v.run("bill.unlink", json!({ "id": b })).unwrap();
    let a = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Kirana", "date": "2026-12-09", "details": { "items": [it("Oil", 5.0)] } })).unwrap();
    join(&mut v, &a, &b);
    assert_ne!(
        bill_state(&v, &a).0,
        "linked",
        "the payment the user said no to"
    );
}
#[test]
fn file_and_back_keeps_the_no() {
    const TWO_K: &str = "UPI/DR/777788889999/DEMO KIRANA/YESB/kirana@ybl/y";
    let (mut v, _) = bank_with(&[
        ("2026-12-08", -402_00, TWO_K),
        ("2026-12-09", -402_00, KIRANA),
    ]);
    let (x, y) = (v.txn_id(KIRANA), v.txn_id(TWO_K));
    let id = add_bill(&mut v, Some(&x));
    v.run("bill.read", read402(&id)).unwrap();
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    v.run("bill.link", json!({ "id": id, "txn_id": y }))
        .unwrap();
    v.run("bill.unlink", json!({ "id": id })).unwrap();
    v.run("bill.file", json!({ "id": id, "as": "ignored" }))
        .unwrap();
    v.run("bill.file", json!({ "id": id, "as": null })).unwrap();
    v.run("bill.read", read402(&id)).unwrap();
    assert_ne!(bill_state(&v, &id).0, "linked");
}
#[test]
fn filed_by_mistake_and_back_is_looked_at_by_an_import() {
    let (mut v, conn) = bank_with(&[("2026-12-08", -1_00, OTHER)]);
    let id = add_bill(&mut v, None);
    v.run("bill.read", read402(&id)).unwrap();
    v.run("bill.file", json!({ "id": id, "as": "cash" }))
        .unwrap();
    v.run("bill.file", json!({ "id": id, "as": null })).unwrap();
    more(&mut v, &conn, &[("2026-12-09", -402_00, KIRANA)]);
    assert_eq!(bill_state(&v, &id).0, "linked");
}
#[test]
fn a_main_that_reads_its_own_total_keeps_it_after_separate() {
    let mut v = bill_vault();
    let a = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "date": D, "details": { "items": [it("Rice", 200.0)] } })).unwrap();
    let b = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": b, "date": D, "total": 330.0, "details": { "items": [], "subtotal": 330.0 } })).unwrap();
    join(&mut v, &a, &b);
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Mart", "date": D, "total": 330.0, "details": { "subtotal": 330.0, "items": [it("Rice", 200.0)] } })).unwrap();
    v.run("bill.separate", json!({ "id": b })).unwrap();
    assert_eq!(
        (total(&v, &a), details(&v, &a)["subtotal"].clone()),
        (Some(330_00), json!(330.0))
    );
}
#[test]
fn a_plan_is_on_one_bill_after_join_and_separate() {
    let mut v = bill_vault();
    let a = mart(&mut v, json!([it("Rice", 200.0)]));
    let b = pg(&mut v, json!([it("Tea", 150.0)]));
    v.run("bill.plan", json!({ "id": b, "note": "old note" }))
        .unwrap();
    join(&mut v, &a, &b);
    v.run("bill.plan", json!({ "id": a, "note": "new note" }))
        .unwrap();
    v.run("bill.separate", json!({ "id": b })).unwrap();
    println!(
        "main {} page {}",
        details(&v, &a)["plan"],
        details(&v, &b)["plan"]
    );
    // Joined again: the user cleared or changed it, and is refused.
    let again = v.run("bill.join", json!({ "id": a, "page_id": b }));
    println!("again {again:?}");
    assert!(again.is_ok());
}
#[test]
fn a_join_does_not_change_the_category_the_user_gave_the_payment() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let a = kirana_bill(&mut v);
    let (mine, plan) = (cat_id(&v, "transport"), cat_id(&v, "groceries"));
    let b = pg(&mut v, json!([it("Tea", 150.0)]));
    v.run("bill.plan", json!({ "id": b, "category_id": plan }))
        .unwrap();
    v.run("txn.categorise", json!({ "id": t, "category_id": mine }))
        .unwrap();
    let was = all_of(&v, &a, &t)["payment"].clone();
    join(&mut v, &a, &b);
    assert_eq!(all_of(&v, &a, &t)["payment"], was);
}
#[test]
fn relink_gives_one_payment_to_one_bill() {
    let mut v = bill_vault();
    let a = kirana_bill(&mut v);
    drop_link(&mut v, &a);
    v.run("bill.kind", json!({ "id": a, "kind": "bill" }))
        .unwrap();
    let b = kirana_bill(&mut v);
    assert_eq!(bill_state(&v, &b).0, "linked");
    drop_link(&mut v, &b);
    v.run("bill.relink", json!({})).unwrap();
    let n = [&a, &b]
        .iter()
        .filter(|i| bill_state(&v, i).0 == "linked")
        .count();
    assert_eq!(n, 1);
}
#[test]
fn a_page_line_does_not_show_the_picture_of_another_item() {
    let mut v = bill_vault();
    let a = mart(
        &mut v,
        json!([it("Rice", 10.0), it("Soap", 20.0), it("Tea", 30.0)]),
    );
    let ph: Vec<Value> = (0..3).map(|i| json!({ "line": i, "name": (["Rice", "Soap", "Tea"][i as usize]), "blob_id": format!("{i:064x}") })).collect();
    v.run("bill.item_photos", json!({ "id": a, "photos": ph }))
        .unwrap();
    v.run("bill.edit", json!({ "id": a, "details": { "items": [{ "description": "Soap", "amount": 20.0, "photo_line": 1 }, { "description": "Tea", "amount": 30.0, "photo_line": 2 }] } })).unwrap();
    let b = pg(&mut v, json!([it("Oil", 90.0)]));
    join(&mut v, &a, &b);
    let l = pennywise_store::bill::list(&v.v.main).unwrap();
    let i = &l.iter().find(|x| x.id == a).unwrap().items[2];
    println!("{i} {}", details(&v, &a)["items"][2]);
    assert!(
        !(i["name"] == "Oil"
            && i["photo"] == true
            && details(&v, &a)["items"][2]["photo_line"].is_null()),
        "Oil shows picture 2, the tea's"
    );
}
#[test]
fn items_moved_before_the_cut_still_get_pictures() {
    let mut v = bill_vault();
    let a = mart(&mut v, json!([it("Rice", 10.0), it("Soap", 20.0)]));
    v.run("bill.edit", json!({ "id": a, "details": { "items": [{ "description": "Soap", "amount": 20.0, "photo_line": -1 }] } })).unwrap();
    let l = pennywise_store::bill::items_for_crop(&v.v.main, &a).unwrap();
    let r = v.run("bill.item_photos", json!({ "id": a, "photos": [{ "line": l[0].0, "name": l[0].1, "blob_id": "a".repeat(64) }] })).unwrap().1;
    println!(
        "{r} uncropped {:?}",
        pennywise_store::bill::uncropped(&v.v.main, 1).unwrap()
    );
    assert_eq!(r["n"], 1);
}
#[test]
fn an_item_with_no_name_or_a_space_gets_its_picture() {
    for d in [
        json!({ "amount": 5.0 }),
        json!({ "description": "Soap ", "amount": 5.0 }),
    ] {
        let mut v = bill_vault();
        let a = mart(&mut v, json!([d]));
        let l = pennywise_store::bill::items_for_crop(&v.v.main, &a).unwrap();
        let r = v.run("bill.item_photos", json!({ "id": a, "photos": [{ "line": l[0].0, "name": l[0].1, "blob_id": "a".repeat(64) }] })).unwrap().1;
        assert_eq!(r["n"], 1, "{:?}", l);
    }
}
#[test]
fn undo_on_a_bill_never_read_leaves_it_in_the_queue() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run("bill.plan", json!({ "id": id, "note": "for the trip" }))
        .unwrap();
    let t = v.txn_id(OTHER);
    let (c, _) = v
        .run("bill.link", json!({ "id": id, "txn_id": t }))
        .unwrap();
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(
        pennywise_store::bill::unread(&v.v.main).unwrap(),
        std::slice::from_ref(&id),
        "never read, and not in the queue"
    );
}
#[test]
fn a_cleared_plan_does_not_stop_a_join() {
    for clear_page in [true, false] {
        let mut v = bill_vault();
        let a = mart(&mut v, json!([it("Rice", 200.0)]));
        let b = pg(&mut v, json!([it("Tea", 150.0)]));
        for (id, n) in [(&a, "one"), (&b, "two")] {
            v.run("bill.plan", json!({ "id": id, "note": n })).unwrap();
        }
        assert!(
            v.run("bill.join", json!({ "id": a, "page_id": b }))
                .is_err()
        );
        v.run(
            "bill.plan",
            json!({ "id": if clear_page { &b } else { &a } }),
        )
        .unwrap();
        join(&mut v, &a, &b);
        assert_eq!(
            details(&v, &a)["plan"]["note"],
            if clear_page { "one" } else { "two" }
        );
    }
}
#[test]
fn a_changed_item_and_a_main_reread_keep_the_page_fee_once() {
    let mut v = bill_vault();
    let a = mart(&mut v, json!([it("Rlce", 200.0)]));
    let b = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": b, "date": D, "details": { "items": [], "fees": [{ "label": "Delivery", "amount": 7.0 }] } })).unwrap();
    join(&mut v, &a, &b);
    v.run(
        "bill.edit",
        json!({ "id": a, "details": { "items": [it("Rice", 200.0)] } }),
    )
    .unwrap();
    for _ in 0..2 {
        v.run(
            "bill.read",
            json!({ "id": a, "total": 777.0, "details": { "items": [it("Rlce", 200.0)] } }),
        )
        .unwrap();
        assert_eq!(details(&v, &a)["fees"].as_array().unwrap().len(), 1);
        assert_eq!(names(&v, &a), ["Rice"]);
    }
}

/// Money back on a bill with several categories comes off each of them, and one such bill is
/// one payment in the list of small leaks.
#[test]
fn a_refund_of_a_bill_with_several_categories_comes_off_each() {
    let mut v = bill_vault();
    let third = v.txn_id(THIRD);
    let id = add_bill(&mut v, Some(&third));
    v.run(
        "bill.read",
        json!({ "id": id, "date": "2026-12-10", "total": 150.0, "details": {
            "category": { "category": "Groceries" },
            "items": [
                { "description": "Rice", "amount": 100.0, "category": { "category": "Groceries" } },
                { "description": "Soap", "amount": 50.0, "category": { "category": "Personal Care" } },
            ] } }),
    )
    .unwrap();
    let account: String =
        v.v.main
            .query_row("SELECT account_id FROM txn WHERE id = ?1", [&third], |r| {
                r.get(0)
            })
            .unwrap();
    let (_, r) = v
        .run(
            "txn.create",
            json!({ "account_id": account, "booked_on": "2026-12-11", "direction": "in", "amount": "150", "text": "MONEY BACK" }),
        )
        .unwrap();
    let back = r["id"].as_str().unwrap().to_string();
    v.run(
        "refund.link",
        json!({ "refund_txn_id": back, "purchase_txn_id": third }),
    )
    .unwrap();
    assert_eq!(
        counted(&v, &back),
        [
            (Some("Groceries".into()), 100_00),
            (Some("Personal Care".into()), 50_00)
        ]
    );
    let left: i64 =
        v.v.main
            .query_row(
                "SELECT sum(abs(m.expense_minor)) FROM d_month_category m JOIN category c ON c.id = m.category_id \
                 WHERE c.name IN ('Groceries', 'Personal Care')",
                [],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(left, 0);
    v.healthy();
}

/// The car's fill says nothing about the scooter's kilometres, and a tag never changes by itself.
#[test]
fn a_petrol_payment_has_a_vehicle_and_fills_compare_within_it() {
    let mut v = bill_vault();
    let today = pennywise_core::calendar::Date::parse("2026-12-11").unwrap();
    let mut d = vault();
    pennywise_store::demo::fill(&mut d.v, today).unwrap();
    let list = |d: &V| pennywise_store::vehicle::list(&d.v.main).unwrap();
    let (scooter, car) = (list(&d).remove(0), list(&d).remove(1));
    assert_eq!((scooter.txns.len(), car.txns.len()), (4, 0));
    let newest = scooter.txns[0].clone();
    let since = |d: &V| {
        pennywise_store::bill::list(&d.v.main)
            .unwrap()
            .into_iter()
            .map(|b| serde_json::to_value(b).unwrap())
            .find(|b| b["txn"]["id"] == json!(newest) && b["details"]["kind"] == json!("petrol"))
            .unwrap()["facts"]["since"]
            .clone()
    };
    assert!(since(&d).is_object(), "{}", since(&d));
    // For the car: there is no fill of the car before it.
    let (c, _) = d
        .run(
            "vehicle.tag",
            json!({ "txn_ids": [newest], "vehicle_id": car.id }),
        )
        .unwrap();
    assert!(since(&d).is_null());
    assert_eq!(
        list(&d).iter().map(|x| x.txns.len()).collect::<Vec<_>>(),
        [3, 1]
    );
    d.run("undo", json!({ "target": c })).unwrap();
    assert!(since(&d).is_object());
    // No vehicle again, and a removed vehicle comes back with its payments.
    d.run(
        "vehicle.tag",
        json!({ "txn_ids": [newest], "vehicle_id": null }),
    )
    .unwrap();
    assert_eq!(list(&d)[0].txns.len(), 3);
    let (c, _) = d
        .run("vehicle.remove", json!({ "id": scooter.id }))
        .unwrap();
    assert_eq!(list(&d).len(), 1);
    d.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(list(&d)[0].txns.len(), 3);
    d.healthy();
    // Bad input.
    let third = v.txn_id(THIRD);
    for (cmd, a) in [
        ("vehicle.add", json!({ "name": " ", "kind": "car" })),
        ("vehicle.add", json!({ "name": "A", "kind": "boat" })),
        (
            "vehicle.tag",
            json!({ "txn_ids": [third], "vehicle_id": "nope" }),
        ),
        (
            "vehicle.tag",
            json!({ "txn_ids": ["nope"], "vehicle_id": null }),
        ),
    ] {
        assert!(v.run(cmd, a).is_err(), "{cmd}");
    }
    v.run("vehicle.add", json!({ "name": "Bike", "kind": "bike" }))
        .unwrap();
    assert!(
        v.run("vehicle.add", json!({ "name": "bike", "kind": "car" }))
            .is_err()
    );
    v.healthy();
}

/// A ticket's poster has its own picture number: it never touches the bill or an item's picture.
#[test]
fn the_poster_of_a_movie_ticket_is_kept_beside_the_bill() {
    let mut v = bill_vault();
    let id = add_bill(&mut v, None);
    v.run("bill.read", json!({ "id": id, "merchant": "Demo Cinemas", "date": "2026-12-09", "total": 402.0, "details": { "kind": "movie", "items": two_items() } })).unwrap();
    assert_eq!(
        pennywise_store::bill::uncropped(&v.v.main, 1).unwrap(),
        std::slice::from_ref(&id)
    );
    let row = |v: &V| -> String {
        v.v.main
            .query_row(
                "SELECT quote(details) || updated_at FROM bill WHERE id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap()
    };
    let before = row(&v);
    let png = b"\x89PNG\r\n\x1a\nposter";
    let blob = pennywise_store::bill::put_photo(&v.v.blobs, png, "image/png").unwrap();
    v.run("bill.item_photos", json!({ "id": id, "photos": [{ "line": 0, "poster": true, "blob_id": blob, "w": 10, "h": 15 }] })).unwrap();
    assert_eq!(row(&v), before);
    let b = pennywise_store::bill::list(&v.v.main).unwrap();
    let b = b.iter().find(|b| b.id == id).unwrap();
    assert_eq!(b.poster.as_deref(), Some(id.as_str()));
    assert!(b.items.iter().all(|i| i["photo"] == false));
    let got = pennywise_store::bill::item_photo(
        &v.v.main,
        &v.v.blobs,
        &id,
        pennywise_store::bill::POSTER,
    )
    .unwrap()
    .unwrap();
    assert_eq!(got.1, png);
    // Looked at once: not again.
    assert!(
        pennywise_store::bill::uncropped(&v.v.main, 1)
            .unwrap()
            .is_empty()
    );
}

fn refunded_bill(v: &mut V) -> (String, String) {
    let third = v.txn_id(THIRD);
    let id = add_bill(v, Some(&third));
    v.run("bill.read", json!({ "id": id, "date": "2026-12-10", "total": 150.0, "details": {
        "category": { "category": "Groceries" },
        "items": [
            { "description": "Rice", "amount": 100.0, "category": { "category": "Groceries" } },
            { "description": "Soap", "amount": 50.0, "category": { "category": "Personal Care" } } ] } })).unwrap();
    let account: String =
        v.v.main
            .query_row("SELECT account_id FROM txn WHERE id = ?1", [&third], |r| {
                r.get(0)
            })
            .unwrap();
    let (_, r) = v.run("txn.create", json!({ "account_id": account, "booked_on": "2026-12-11", "direction": "in", "amount": "150", "text": "MONEY BACK" })).unwrap();
    let back = r["id"].as_str().unwrap().to_string();
    v.run(
        "refund.link",
        json!({ "refund_txn_id": back, "purchase_txn_id": third }),
    )
    .unwrap();
    (third, back)
}
#[test]
fn a_refund_follows_a_new_split_of_its_purchase() {
    let mut v = bill_vault();
    let (third, back) = refunded_bill(&mut v);
    let c: String =
        v.v.main
            .query_row(
                "SELECT category_id FROM d_txn WHERE txn_id = ?1 ORDER BY line_no LIMIT 1",
                [&third],
                |r| r.get(0),
            )
            .unwrap();
    v.run("alloc.set", json!({ "txn_id": third, "lines": [{ "amount": "-100", "category_id": c }, { "amount": "-50", "category_id": c }] })).unwrap();
    assert_eq!(counted(&v, &back).len(), 1);
    assert_eq!(check::derived(&mut v.v.main).unwrap(), Vec::<String>::new());
    let mut v = bill_vault();
    let (third, _) = refunded_bill(&mut v);
    v.run(
        "split.set",
        json!({ "txn_id": third, "shares": [{ "name": "Asha", "amount_minor": 7500 }] }),
    )
    .unwrap();
    assert_eq!(check::derived(&mut v.v.main).unwrap(), Vec::<String>::new());
}
#[test]
fn a_refund_counts_whole_when_its_purchase_does() {
    let mut v = bill_vault();
    let (third, back) = refunded_bill(&mut v);
    v.run("txn.categorise", json!({ "id": third, "flow": "expense" }))
        .unwrap();
    assert_eq!(counted(&v, &third), [(Some("Groceries".into()), -150_00)]);
    assert_eq!(counted(&v, &back), [(Some("Groceries".into()), 150_00)]);
}
#[test]
fn an_undo_never_gives_two_vehicles_one_name() {
    let mut v = bill_vault();
    let (_, r) = v
        .run("vehicle.add", json!({ "name": "Bike", "kind": "bike" }))
        .unwrap();
    let long = v.run(
        "vehicle.add",
        json!({ "name": "B2", "kind": "bike", "model": "x".repeat(81) }),
    );
    assert!(format!("{:?}", long.err()).contains("up to 80 letters"));
    let (c, _) = v.run("vehicle.remove", json!({ "id": r["id"] })).unwrap();
    let (_, new) = v
        .run("vehicle.add", json!({ "name": "bike", "kind": "car" }))
        .unwrap();
    let said = format!("{:?}", v.run("undo", json!({ "target": c })).err());
    assert!(said.contains("another vehicle has this name"), "{said}");
    v.run(
        "vehicle.update",
        json!({ "id": new["id"], "name": "Car", "kind": "car" }),
    )
    .unwrap();
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(pennywise_store::vehicle::list(&v.v.main).unwrap().len(), 2);
}
#[test]
fn a_copy_with_a_vehicle_is_the_one_kept() {
    for (auto, tagged) in [(false, true), (true, true), (true, false)] {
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
                        "2026-11-12",
                        -300_00,
                        "HP PETROL PUMP PVT L -BANGALORE",
                        96_184_00,
                        0,
                    ),
                    line("2026-11-12", -300_00, "Hp Petrol Pump Pvt", 95_884_00, 1),
                ],
                95_884_00,
                "2026-11-12",
            ),
        )
        .unwrap();
        let (a, b) = (
            v.txn_id("HP PETROL PUMP PVT L -BANGALORE"),
            v.txn_id("Hp Petrol Pump Pvt"),
        );
        v.v.main.execute("INSERT INTO import_run (id, connector_id, started_at, lines, added, matched, held, created_at, updated_at) SELECT 'r2', connector_id, started_at, 0, 0, 0, 0, created_at, updated_at FROM import_run LIMIT 1", []).unwrap();
        v.v.main
            .execute(
                "UPDATE observation SET run_id = 'r2' WHERE text = 'Hp Petrol Pump Pvt'",
                [],
            )
            .unwrap();
        // Automatic: the bank's own balance proves the copy.
        v.v.main
            .execute(
                "UPDATE observation SET balance_minor = ?1",
                [auto.then_some(96_184_00)],
            )
            .unwrap();
        if tagged {
            let (_, r) = v
                .run("vehicle.add", json!({ "name": "Bike", "kind": "bike" }))
                .unwrap();
            v.run(
                "vehicle.tag",
                json!({ "txn_ids": [b], "vehicle_id": r["id"] }),
            )
            .unwrap();
        } else {
            v.run("txn.note", json!({ "id": b, "note": "mine" }))
                .unwrap();
        }
        let r = if auto {
            v.import(
                &conn,
                &read(
                    vec![line("2026-11-20", -10_00, "TEA STALL", 95_000_00, 0)],
                    95_000_00,
                    "2026-11-20",
                ),
            )
            .unwrap()
            .1
        } else {
            v.run("txn.merge_copies", json!({})).unwrap().1
        };
        let s = |id: &str| -> String {
            v.v.main
                .query_row("SELECT status FROM txn WHERE id = ?1", [id], |x| x.get(0))
                .unwrap()
        };
        assert_eq!(
            (s(&b).as_str(), s(&a) == "void"),
            ("settled", true),
            "auto {auto} tagged {tagged}: {r}"
        );
    }
}
#[test]
fn a_fill_with_no_vehicle_in_between_hides_the_km_per_litre() {
    let today = pennywise_core::calendar::Date::parse("2026-12-11").unwrap();
    let mut d = vault();
    pennywise_store::demo::fill(&mut d.v, today).unwrap();
    let sc = pennywise_store::vehicle::list(&d.v.main).unwrap().remove(0);
    let newest = sc.txns[0].clone();
    let since = |d: &V| {
        pennywise_store::bill::list(&d.v.main)
            .unwrap()
            .into_iter()
            .map(|b| serde_json::to_value(b).unwrap())
            .find(|b| b["txn"]["id"] == json!(newest) && b["details"]["kind"] == json!("petrol"))
            .unwrap()["facts"]["since"]
            .clone()
    };
    assert!(since(&d)["km_per_litre_tenths"].is_number());
    let account: String =
        d.v.main
            .query_row("SELECT account_id FROM txn WHERE id = ?1", [&newest], |r| {
                r.get(0)
            })
            .unwrap();
    let (_, r) = d.run("txn.create", json!({ "account_id": account, "booked_on": "2026-12-01", "direction": "out", "amount": "300", "text": "PUMP" })).unwrap();
    let t = r["id"].as_str().unwrap().to_string();
    let b = add_bill(&mut d, Some(&t));
    d.run("bill.read", json!({"id": b, "merchant": "Hilltop Fuels", "date": "2026-12-01", "total": 300.0, "details": {"kind": "bill", "fuel": {"pump": "6"}, "items": [{"description": "Petrol", "qty": 2.985, "unit": "L", "rate": 100.5, "amount": 300.0}]}})).unwrap();
    assert!(since(&d)["km_per_litre_tenths"].is_null(), "{}", since(&d));
}

/// One payment's history: every element, also in a change of many payments, and also what
/// was set on the bill before it had its payment.
#[test]
fn the_history_of_one_payment_shows_each_element() {
    use pennywise_store::activity::{list, one};
    let mut v = bill_vault();
    let kirana = v.txn_id(KIRANA);
    let id = add_bill(&mut v, None);
    let bill = |shop: &str, items: Value| {
        json!({ "id": id, "merchant": shop, "date": "2026-12-09", "total": 402.0,
                "details": { "manual": true, "items": items } })
    };
    let dal = json!({ "description": "Dal", "qty": 1, "amount": 200.0 });
    v.run(
        "bill.edit",
        bill(
            "Demo Kirana",
            json!([dal, { "description": "Soap", "qty": 1, "amount": 202.0 }]),
        ),
    )
    .unwrap();
    v.run("bill.link", json!({ "id": id, "txn_id": kirana }))
        .unwrap();
    let (c, _) = v
        .run(
            "bill.edit",
            bill(
                "Demo Stores",
                json!([dal, { "description": "Soap", "qty": 2, "amount": 202.0 }]),
            ),
        )
        .unwrap();
    let all: Vec<String> =
        v.v.main
            .prepare("SELECT id FROM txn ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
    let said = |e: &pennywise_store::activity::Entry| -> Vec<String> {
        e.items[0]
            .changes
            .iter()
            .map(|c| {
                format!(
                    "{}|{}|{}",
                    c.item.clone().unwrap_or_default(),
                    c.label,
                    c.text.clone().unwrap_or_else(|| format!(
                        "{} > {}",
                        c.from.clone().unwrap(),
                        c.to.clone().unwrap()
                    ))
                )
            })
            .collect()
    };
    let want = ["|Shop|Demo Kirana > Demo Stores", "Soap|Quantity|1 > 2"];
    let mine = list(&v.v.main, None, 50, Some(&kirana), "all", None).unwrap();
    assert_eq!(
        said(mine.iter().find(|e| e.cmd_id == c).unwrap()),
        want,
        "one payment"
    );
    assert_eq!(said(&one(&v.v.main, &c).unwrap().unwrap()), want, "opened");
    let short = list(&v.v.main, None, 50, None, "all", None).unwrap();
    assert!(
        said(short.iter().find(|e| e.cmd_id == c).unwrap())[0].contains("Items or split edited")
    );
    // typed before the link
    assert_eq!(mine.iter().filter(|e| e.name == "bill.edit").count(), 2);
    // the import made many payments: each one's history shows itself
    for t in &all {
        let h = list(&v.v.main, None, 50, Some(t), "all", None).unwrap();
        let first = h.last().unwrap();
        assert_eq!(first.title, "Came from the bank");
        assert_eq!((first.items.len(), first.more), (1, 0));
        assert_eq!(&first.items[0].txn_id, t);
        assert_eq!(first.total, all.len());
    }
}

/// A photo that is here twice goes by itself only when nothing is lost, one undo brings it back,
/// and then it stays.
#[test]
fn a_photo_that_is_here_twice_goes_once() {
    use pennywise_store::bill_copy::find;
    let mut v = bill_vault();
    let shot = |v: &mut V, bytes: &[u8]| {
        let blob = pennywise_store::bill::put_photo(&v.v.blobs, bytes, "image/jpeg").unwrap();
        let (_, r) = v
            .run("bill.add", json!({ "blob_id": blob, "mime": "image/jpeg" }))
            .unwrap();
        r["id"].as_str().unwrap().to_string()
    };
    let read = |v: &mut V, id: &str, order: &str, more: Value| {
        let mut d = json!({ "order_id": order, "items": [it("Rice", 200.0), it("Soap", 577.0)] });
        for (k, x) in more.as_object().unwrap() {
            d[k] = x.clone();
        }
        v.run("bill.read", json!({ "id": id, "merchant": "Demo Mart", "date": "2026-12-09", "total": 777.0, "details": d })).unwrap();
    };
    let drop = |v: &mut V| {
        let pairs: Vec<Value> = find(&v.v.main)
            .unwrap()
            .iter()
            .map(|(k, d)| json!({ "keep": k, "drop": d }))
            .collect();
        v.run("bill.drop_copies", json!({ "pairs": pairs }))
            .unwrap()
    };
    let live = |v: &V, id: &str| {
        v.v.main
            .query_row(
                "SELECT deleted_at IS NULL FROM bill WHERE id = ?1",
                [id],
                |r| r.get::<_, bool>(0),
            )
            .unwrap()
    };
    let first = shot(&mut v, b"one");
    // Not read yet: nothing is known.
    let same = shot(&mut v, b"one");
    assert!(find(&v.v.main).unwrap().is_empty());
    read(&mut v, &first, "ORDER-1001", json!({}));
    read(&mut v, &same, "ORDER-1001", json!({}));
    // Another photo of it, one of another order, one that knows more, and one the user changed.
    let again = shot(&mut v, b"two");
    read(&mut v, &again, "order 1001", json!({}));
    let other = shot(&mut v, b"three");
    read(&mut v, &other, "ORDER-1002", json!({}));
    let more = shot(&mut v, b"four");
    read(&mut v, &more, "ORDER-1001", json!({ "saved": 20.0 }));
    let mine = shot(&mut v, b"five");
    read(&mut v, &mine, "ORDER-1003", json!({}));
    v.run("bill.plan", json!({ "id": mine, "note": "for the trip" }))
        .unwrap();
    let mine_too = shot(&mut v, b"five");
    read(&mut v, &mine_too, "ORDER-1003", json!({}));
    let (c, r) = drop(&mut v);
    assert_eq!(r["n"], json!(3), "{r}");
    let left =
        |v: &V| [&first, &same, &again, &other, &more, &mine, &mine_too].map(|id| live(v, id));
    let once = [true, false, false, true, true, true, false];
    assert_eq!(left(&v), once);
    assert!(find(&v.v.main).unwrap().is_empty());
    v.run("undo", json!({ "target": c })).unwrap();
    assert_eq!(left(&v), [true; 7]);
    assert!(find(&v.v.main).unwrap().is_empty(), "taken back: it stays");
    assert_eq!(check::derived(&mut v.v.main).unwrap(), Vec::<String>::new());
}

/// The same picture in another file, read a little differently: it goes when the pixels say so,
/// and what the user wrote on a bill stays.
#[test]
fn a_picture_that_was_sent_again_goes() {
    use pennywise_store::bill_copy::{find, find_with};
    let mut v = bill_vault();
    let ids = [b"file one", b"file two"].map(|bytes| {
        let blob = pennywise_store::bill::put_photo(&v.v.blobs, bytes, "image/jpeg").unwrap();
        let (_, r) = v
            .run("bill.add", json!({ "blob_id": blob, "mime": "image/jpeg" }))
            .unwrap();
        r["id"].as_str().unwrap().to_string()
    });
    let [a, b] = &ids;
    for (id, name) in [(a, "Rice 1 kg"), (b, "Rlce 1kg")] {
        v.run("bill.read", json!({ "id": id, "merchant": "Demo Mart", "date": "2026-12-09", "total": 200.0, "details": { "items": [it(name, 200.0)] } })).unwrap();
    }
    assert!(find(&v.v.main).unwrap().is_empty(), "the readings differ");
    v.run("bill.plan", json!({ "id": b, "note": "for the trip" }))
        .unwrap();
    let alike = [pennywise_core::bill_join::pair_key(a, b)].into();
    assert_eq!(
        find_with(&v.v.main, &alike).unwrap(),
        vec![(b.clone(), a.clone())],
        "the one with a note stays"
    );
    let args = json!({ "pairs": [{ "keep": b, "drop": a }], "same_picture": true });
    let (c, r) = v.run("bill.drop_copies", args).unwrap();
    assert_eq!(r["n"], json!(1));
    v.run("undo", json!({ "target": c })).unwrap();
    assert!(
        find_with(&v.v.main, &alike).unwrap().is_empty(),
        "taken back: it stays"
    );
    assert_eq!(check::derived(&mut v.v.main).unwrap(), Vec::<String>::new());
}

/// The pixels can be wrong about small print, and a failed reading is no reason to lose a new photo.
#[test]
fn two_orders_that_look_alike_both_stay() {
    use pennywise_store::bill_copy::find_with;
    let mut v = bill_vault();
    let mut add = |bytes: &[u8]| {
        let blob = pennywise_store::bill::put_photo(&v.v.blobs, bytes, "image/jpeg").unwrap();
        let (_, r) = v
            .run("bill.add", json!({ "blob_id": blob, "mime": "image/jpeg" }))
            .unwrap();
        r["id"].as_str().unwrap().to_string()
    };
    let (a, b, failed, new) = (add(b"1"), add(b"2"), add(b"3"), add(b"4"));
    for (id, no, total) in [(&a, "A-1001", 200.0), (&b, "A-1007", 240.0)] {
        v.run("bill.read", json!({ "id": id, "merchant": "Demo Mart", "date": "2026-12-09", "total": total, "details": { "order_id": no, "items": [it("Rice", total)] } })).unwrap();
    }
    v.run("bill.failed", json!({ "id": failed, "error": "no" }))
        .unwrap();
    for (x, y) in [(&a, &b), (&failed, &new)] {
        let alike = [pennywise_core::bill_join::pair_key(x, y)].into();
        assert!(find_with(&v.v.main, &alike).unwrap().is_empty());
    }
    use pennywise_store::bill_copy::read_apart;
    assert!(read_apart(&v.v.main, &a, &b).unwrap(), "the user is asked");
    assert!(!read_apart(&v.v.main, &a, &new).unwrap());
    // Many pairs in one look: the same answers, in the same order.
    use pennywise_store::bill_copy::{all_read_apart, why_both};
    let pairs = [(&a, &new), (&a, &b)].map(|(x, y)| (x.clone(), y.clone()));
    assert_eq!(all_read_apart(&v.v.main, &pairs).unwrap(), [false, true]);
    assert_eq!(why_both(&v.v.main, &a, &b).unwrap(), "two orders");
}

/// The same photo on two payments is the user's choice; an unlinked copy of a linked one is not.
#[test]
fn a_copy_never_takes_a_payment_with_it() {
    use pennywise_store::bill_copy::find;
    let mut v = bill_vault();
    let (kirana, other) = (v.txn_id(KIRANA), other_txn(&v, KIRANA));
    let a = add_bill(&mut v, Some(&kirana));
    let b = add_bill(&mut v, Some(&other));
    let c = add_bill(&mut v, None);
    for id in [&a, &b, &c] {
        v.run("bill.failed", json!({ "id": id, "error": "no" }))
            .unwrap();
    }
    let found = find(&v.v.main).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, c);
    // A pair that is no copy (any more) is left alone.
    let (_, r) = v
        .run(
            "bill.drop_copies",
            json!({ "pairs": [{ "keep": a, "drop": b }] }),
        )
        .unwrap();
    assert_eq!(r["n"], json!(0));
}

fn other_txn(v: &V, not: &str) -> String {
    let not = v.txn_id(not);
    v.v.main
        .query_row(
            "SELECT id FROM txn WHERE id <> ?1 AND deleted_at IS NULL ORDER BY id LIMIT 1",
            [not],
            |r| r.get(0),
        )
        .unwrap()
}

/// Cases a bug hunt proved wrong once: a real bill is no copy.
mod copies {
    use super::*;
    use pennywise_store::bill_copy::find;
    fn shot(v: &mut V, bytes: &[u8]) -> String {
        let blob = pennywise_store::bill::put_photo(&v.v.blobs, bytes, "image/jpeg").unwrap();
        let (_, r) = v
            .run("bill.add", json!({ "blob_id": blob, "mime": "image/jpeg" }))
            .unwrap();
        r["id"].as_str().unwrap().to_string()
    }
    fn read(v: &mut V, id: &str, d: Value) {
        v.run("bill.read", json!({ "id": id, "merchant": "Demo Mart", "date": "2026-12-09", "total": 777.0, "details": d })).unwrap();
    }
    fn drop(v: &mut V) -> (String, Value) {
        let pairs: Vec<Value> = find(&v.v.main)
            .unwrap()
            .iter()
            .map(|(k, d)| json!({ "keep": k, "drop": d }))
            .collect();
        let (c, r) = v
            .run("bill.drop_copies", json!({ "pairs": pairs }))
            .unwrap();
        (c.to_string(), r)
    }
    #[test]
    fn two_invoices_of_one_order() {
        let mut v = bill_vault();
        for (n, inv) in [(b"a", "INV-00001"), (b"b", "INV-00002")] {
            let id = shot(&mut v, n);
            read(
                &mut v,
                &id,
                json!({ "order_id": "ORDER-1001", "invoice_no": inv, "items": [it("Lamp", 777.0)] }),
            );
        }
        assert!(
            find(&v.v.main).unwrap().is_empty(),
            "two invoices, one goes"
        );
    }
    #[test]
    fn two_seats_of_one_booking() {
        let mut v = bill_vault();
        for (n, seat) in [(b"a", "C1"), (b"b", "C2")] {
            let id = shot(&mut v, n);
            read(
                &mut v,
                &id,
                json!({ "kind": "movie", "ticket": { "film": "Demo", "booking_id": "BOOK123", "seats": seat }, "items": [it("Ticket", 777.0)] }),
            );
        }
        assert!(find(&v.v.main).unwrap().is_empty(), "two seats, one goes");
    }
    #[test]
    fn new_photo_goes_into_an_ignored_one() {
        let mut v = bill_vault();
        let d = || json!({ "order_id": "ORDER-1001", "items": [it("Lamp", 777.0)] });
        let k = shot(&mut v, b"a");
        read(&mut v, &k, d());
        v.run("bill.file", json!({ "id": k, "as": "ignored" }))
            .unwrap();
        let n = shot(&mut v, b"b");
        read(&mut v, &n, d());
        assert!(find(&v.v.main).unwrap().is_empty(), "the new one goes");
    }
    #[test]
    fn undo_then_link_drops_the_other() {
        let mut v = bill_vault();
        let d = || json!({ "order_id": "ORDER-1001", "items": [it("Lamp", 777.0)] });
        let (k, c) = (shot(&mut v, b"a"), shot(&mut v, b"b"));
        read(&mut v, &k, d());
        read(&mut v, &c, d());
        let (cmd, r) = drop(&mut v);
        assert_eq!(r["n"], json!(1));
        v.run("undo", json!({ "target": cmd })).unwrap();
        let t = v.txn_id(KIRANA);
        v.run("bill.link", json!({ "id": c, "txn_id": t })).unwrap();
        assert!(
            find(&v.v.main).unwrap().is_empty(),
            "{:?} k={k} c={c}",
            find(&v.v.main).unwrap()
        );
    }
}

#[test]
fn money_back_on_a_payment_split_by_hand_goes_to_each_category() {
    let mut v = bill_vault();
    let (third, back) = refunded_bill(&mut v);
    let two: Vec<(String, String)> =
        v.v.main
            .prepare("SELECT id, name FROM category WHERE deleted_at IS NULL AND flow_default = 'expense' ORDER BY id LIMIT 2")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
    let lines = json!([{ "amount": "-100", "category_id": two[0].0 }, { "amount": "-50", "category_id": two[1].0 }]);
    v.run("alloc.set", json!({ "txn_id": third, "lines": lines }))
        .unwrap();
    assert_eq!(
        counted(&v, &back),
        [
            (Some(two[0].1.clone()), 100_00),
            (Some(two[1].1.clone()), 50_00)
        ]
    );
    assert_eq!(check::derived(&mut v.v.main).unwrap(), Vec::<String>::new());
}

/// The refund is the whole purchase, so each category comes to 0.
#[test]
fn a_whole_refund_of_a_hand_split_leaves_nothing_in_any_category() {
    for what in ["signs", "nocat", "flow", "one"] {
        let mut v = bill_vault();
        let (third, back) = refunded_bill(&mut v);
        let c: Vec<String> =
            v.v.main
                .prepare("SELECT id FROM category WHERE deleted_at IS NULL AND flow_default = 'expense' ORDER BY id LIMIT 3")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
        let two = |a: &str, x: Option<&String>, b: &str, y: Option<&String>| json!([{ "amount": a, "category_id": x }, { "amount": b, "category_id": y }]);
        let lines = match what {
            "signs" => two("-180", Some(&c[0]), "30", Some(&c[1])),
            "nocat" => two("-100", Some(&c[0]), "-50", None),
            "one" => two("-100", Some(&c[0]), "-50", Some(&c[0])),
            _ => two("-100", Some(&c[0]), "-50", Some(&c[1])),
        };
        if what == "nocat" {
            v.run(
                "txn.categorise",
                json!({ "id": third, "category_id": c[2] }),
            )
            .unwrap();
        }
        if what == "flow" {
            v.run(
                "txn.categorise",
                json!({ "id": third, "category_id": c[2], "flow": "expense" }),
            )
            .unwrap();
        }
        v.run("alloc.set", json!({ "txn_id": third, "lines": lines }))
            .unwrap();
        let left: i64 =
            v.v.main
                .query_row(
                    "SELECT coalesce(sum(abs(s)), 0) FROM (SELECT sum(amount_minor) s FROM d_txn \
                     WHERE txn_id IN (?1, ?2) GROUP BY category_id)",
                    [&third, &back],
                    |r| r.get(0),
                )
                .unwrap();
        assert_eq!(left, 0, "{what}");
        assert_eq!(check::derived(&mut v.v.main).unwrap(), Vec::<String>::new());
    }
}

/// A pump's slip of ₹300: 3 litres, and the card number printed on it.
fn slip_of(card: Option<&str>) -> Value {
    json!({ "kind": "bill", "fuel": { "pump": "6", "nozzle": "11", "card": card },
        "items": [{ "description": "Petrol", "qty": 3.0, "unit": "L", "rate": 100.0, "amount": 300.0 }] })
}

/// The dashboard, the slip and the user's own changes come in any order: one payment holds both.
#[test]
fn a_slip_and_a_dashboard_find_one_payment_in_any_order() {
    let dash = json!({ "kind": "petrol", "trip": { "trip_tenths": 51_500, "trip_sure": true, "time": null } });
    for slip_first in [true, false] {
        // The bank books it a day later, and its words say nothing of petrol.
        let (mut v, _) = bank_with(&[
            ("2026-12-09", -300_00, "UPI/DEMO HILLTOP/a"),
            ("2026-12-09", -95_00, "UPI/DEMO SHOP/c"),
        ]);
        let hill = Some(v.txn_id("UPI/DEMO HILLTOP/a"));
        let add = |v: &mut V, slip: bool| match slip {
            true => kind(v, Some(300.0), Some("2026-12-08"), slip_of(None)),
            false => kind(v, None, Some("2026-12-08"), dash.clone()),
        };
        let (first, second) = (add(&mut v, slip_first), add(&mut v, !slip_first));
        for id in [&first, &second] {
            assert_eq!(bill_state(&v, id).1, hill, "slip first: {slip_first}");
        }
        let slip = if slip_first { &first } else { &second };
        let (cmd, _) = v.run("bill.unlink", json!({ "id": slip })).unwrap();
        assert_eq!(bill_state(&v, slip).0, "rejected");
        v.run("undo", json!({ "target": cmd })).unwrap();
        assert_eq!(bill_state(&v, slip), ("linked".into(), hill.clone()));
        v.healthy();
    }
}

#[test]
fn an_empty_dashboard_has_no_payment_and_is_looked_at_once_more() {
    let (mut v, _) = bank_with(&[("2026-12-09", -300_00, "UPI/DEMO FUELS/b")]);
    let waits = |v: &V| pennywise_store::bill_kind::empty_dashboards(&v.v.main).unwrap();
    let empty = |more: Value| {
        let mut t =
            json!({ "trip_tenths": null, "odometer_km": null, "fuel_bars": null, "time": "12:21" });
        t.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        json!({ "kind": "petrol", "trip": t })
    };
    let a = kind(&mut v, None, Some("2026-12-09"), empty(json!({})));
    assert_eq!(bill_state(&v, &a), ("none".into(), None));
    assert_eq!(waits(&v), std::slice::from_ref(&a));
    // Looked at as a bill too, or something was read, or the user said what it is: not again.
    kind(
        &mut v,
        None,
        Some("2026-12-09"),
        empty(json!({ "paper": false })),
    );
    kind(
        &mut v,
        None,
        Some("2026-12-09"),
        empty(json!({ "fuel_bars": 3 })),
    );
    let own = kind(&mut v, None, Some("2026-12-09"), empty(json!({})));
    v.run("bill.kind", json!({ "id": own, "kind": "petrol" }))
        .unwrap();
    assert_eq!(waits(&v), std::slice::from_ref(&a));
    v.run("bill.read", json!({ "id": a, "merchant": "Demo Fuels", "date": "2026-12-09", "total": 300.0, "details": slip_of(None) })).unwrap();
    assert_eq!(
        bill_state(&v, &a),
        ("linked".into(), Some(v.txn_id("UPI/DEMO FUELS/b")))
    );
    assert_eq!(waits(&v), Vec::<String>::new());
    v.healthy();
}

/// The app had put a "dashboard" on a payment by its day. It is a bill of another amount.
#[test]
fn a_dashboard_that_is_a_bill_gives_a_guessed_payment_back() {
    for by_hand in [false, true] {
        let (mut v, _) = bank_with(&[
            ("2026-12-09", -450_00, "UPI/DEMO FUELS/b"),
            ("2026-12-10", -300_00, "UPI/DEMO FUELS/c"),
        ]);
        let trip = json!({ "kind": "petrol", "trip": { "trip_tenths": 10, "trip_sure": true } });
        let a = kind(&mut v, None, Some("2026-12-09"), trip);
        let wrong = v.txn_id("UPI/DEMO FUELS/b");
        assert_eq!(bill_state(&v, &a), ("linked".into(), Some(wrong.clone())));
        if by_hand {
            v.run("bill.link", json!({ "id": a, "txn_id": wrong }))
                .unwrap();
        }
        v.run("bill.read", json!({ "id": a, "merchant": "Demo Fuels", "date": "2026-12-10", "total": 300.0, "details": slip_of(None) })).unwrap();
        let want = if by_hand {
            wrong
        } else {
            v.txn_id("UPI/DEMO FUELS/c")
        };
        assert_eq!(
            bill_state(&v, &a),
            ("linked".into(), Some(want)),
            "by hand: {by_hand}"
        );
    }
}

/// Only the printed amount and the printed card: no other amount, no other card, no far day.
#[test]
fn a_slip_never_asks_about_another_payment() {
    let (mut v, _) = bank_with(&[
        ("2026-12-09", -302_00, "UPI/DEMO FUELS/near"),
        ("2026-11-02", -300_00, "UPI/DEMO FUELS/far"),
    ]);
    let a = kind(&mut v, Some(300.0), Some("2026-12-09"), slip_of(None));
    assert_eq!(bill_state(&v, &a), ("none".into(), None));
    let (mut v, _) = bank_with(&[("2026-12-09", -300_00, "UPI/DEMO FUELS/b")]);
    // The other account of the user, this one, and a card that the app does not know.
    for (card, state) in [("5678", "none"), ("1234", "linked"), ("4444", "linked")] {
        let a = kind(&mut v, Some(300.0), Some("2026-12-09"), slip_of(Some(card)));
        assert_eq!(bill_state(&v, &a).0, state, "{card}");
        v.run("bill.remove", json!({ "id": a })).unwrap();
    }
}

/// The photo was made days later. The slip's own day finds the payment, but a day the user typed wins.
#[test]
fn a_slip_goes_by_the_day_printed_on_it() {
    let (mut v, _) = bank_with(&[
        ("2026-12-01", -300_00, "UPI/DEMO FUELS/a"),
        ("2026-12-09", -300_00, "UPI/DEMO FUELS/b"),
    ]);
    let mut d = slip_of(None);
    d["printed_on"] = json!("2026-12-01");
    let a = kind(&mut v, Some(300.0), Some("2026-12-09"), d.clone());
    assert_eq!(bill_state(&v, &a).1, Some(v.txn_id("UPI/DEMO FUELS/a")));
}

/// The slip, the dashboard and the card's 1% back belong to one petrol payment, in whatever order they
/// come, and also when the bank tells the payment last. Each can be taken off and put back alone.
#[test]
fn slip_dashboard_and_money_back_share_one_payment_in_every_order() {
    const PUMP: &str = "HP PETROL PUMP";
    const BACK: &str = "PETRO SURCHARGE WAIVER";
    let pay = ("2026-12-01", -505_90, PUMP);
    let back = ("2026-12-09", 5_00, BACK);
    for order in [
        "PSDR", "PSRD", "PDSR", "PDRS", "PRSD", "PRDS", "SPDR", "DPSR", "SDPR", "DSPR",
    ] {
        let mut v = vault();
        let (_, r) = v
            .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
            .unwrap();
        let conn = r["id"].as_str().unwrap().to_string();
        let (mut slip, mut dash) = (String::new(), String::new());
        for step in order.chars() {
            match step {
                'P' => more(&mut v, &conn, &[pay]),
                'R' => more(&mut v, &conn, &[pay, back]),
                'S' => {
                    let d = json!({ "kind": "bill", "fuel": { "pump": "6", "nozzle": "11", "card": null },
                        "items": [{ "description": "Petrol", "qty": 5.0, "unit": "L", "rate": 101.18, "amount": 505.9 }] });
                    slip = kind(&mut v, Some(505.9), Some("2026-12-01"), d);
                }
                _ => {
                    let d = json!({ "kind": "petrol", "trip": { "trip_tenths": 51_500, "trip_sure": true, "time": null } });
                    dash = kind(&mut v, None, Some("2026-12-01"), d);
                }
            }
        }
        let pump = v.txn_id(PUMP);
        let refund = |v: &V| -> (String, String, String) {
            let sql = "SELECT id, purchase_txn_id, state FROM refund_link WHERE deleted_at IS NULL";
            v.v.main
                .query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
        };
        // What the payment holds: slip, dashboard, money back.
        let held = |v: &V| {
            let on = |id: &str| bill_state(v, id) == ("linked".into(), Some(pump.clone()));
            let r = refund(v);
            (on(&slip), on(&dash), r.1 == pump && r.2 == "linked")
        };
        assert_eq!(held(&v), (true, true, true), "{order}");
        v.healthy();
        let link = refund(&v).0;
        for (name, id, left) in [
            ("bill.unlink", &slip, (false, true, true)),
            ("bill.unlink", &dash, (true, false, true)),
            ("refund.reject", &link, (true, true, false)),
        ] {
            let (cmd, _) = v.run(name, json!({ "id": id })).unwrap();
            assert_eq!(held(&v), left, "{order}: {name}");
            v.healthy();
            v.run("undo", json!({ "target": cmd })).unwrap();
            assert_eq!(held(&v), (true, true, true), "{order}: {name} undone");
            v.healthy();
        }
        // The next fetch brings the same lines and moves nothing.
        more(&mut v, &conn, &[pay, back]);
        assert_eq!(held(&v), (true, true, true), "{order}: after a fetch");
    }
}

/// Old imports saved each waiting bill again as it was, with its pictures inside. The log says nothing
/// about such a save, tells a real change as before, and knows what changed later.
#[test]
fn the_activity_log_passes_over_large_bills_that_did_not_change() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let id = add_bill(&mut v, Some(&t));
    let read = |v: &mut V, item: &str| {
        let pic = "A".repeat(300_000);
        let items = json!([{ "description": item, "amount": 402.0, "photo_png_b64": pic }]);
        let args = json!({ "id": id, "merchant": "Demo Kirana", "bill_on": "2026-12-09", "total": 402.0,
                           "details": { "items": items } });
        v.run("bill.read", args).unwrap().0
    };
    let a = read(&mut v, "Dal");
    let entry = |v: &V, cmd: &str| {
        pennywise_store::activity::list(&v.v.main, None, 200, None, "all", None)
            .unwrap()
            .into_iter()
            .find(|e| e.cmd_id == cmd)
    };
    let first = entry(&v, &a).unwrap();
    assert_eq!(first.items[0].txn_id, t);
    // The same again: only the time of the row moves.
    let noted = v
        .run("txn.note", json!({ "id": t, "note": "one" }))
        .unwrap()
        .0;
    v.v.main
        .execute("UPDATE _ctx SET cmd_id = ?1 WHERE id = 1", [&noted])
        .unwrap();
    v.v.main
        .execute(
            "UPDATE bill SET updated_at = '2026-12-31T00:00:00.000Z' WHERE id = ?1",
            [&id],
        )
        .unwrap();
    v.v.main
        .execute_batch(
            "UPDATE _ctx SET cmd_id = NULL WHERE id = 1; \
             UPDATE command_log SET seq_to = (SELECT max(seq) FROM history) \
             WHERE seq_to = (SELECT max(seq_to) FROM command_log)",
        )
        .unwrap();
    let both = entry(&v, &noted).unwrap();
    let labels = |e: &pennywise_store::activity::Entry| -> Vec<String> {
        let all = e.items.iter().flat_map(|i| &i.changes);
        all.map(|c| c.label.clone()).collect()
    };
    assert_eq!(labels(&both), ["Note"]);
    // A reading with other items is told, and the first one then says that it changed later.
    let b = read(&mut v, "Rice");
    assert_eq!(labels(&entry(&v, &b).unwrap()), ["Bill"]);
    assert!(!entry(&v, &b).unwrap().changed_later);
    v.run("txn.note", json!({ "id": t, "note": "two" }))
        .unwrap();
    assert!(entry(&v, &noted).unwrap().changed_later);
}

/// The scan after an unlock says when it worked nothing out anew: the open pages keep their lists.
#[test]
fn the_category_scan_says_whether_it_changed_a_payment() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let id = add_bill(&mut v, Some(&t));
    let args = json!({ "id": id, "merchant": "Demo Kirana", "bill_on": "2026-12-09", "total": 402.0,
        "details": { "category": { "category": "Groceries", "subcategory": "" },
                     "items": [{ "description": "Dal", "amount": 402.0 }] } });
    v.run("bill.read", args).unwrap();
    let scan = |v: &mut V| v.run("bill.guess_scan", json!({})).unwrap().1;
    // A second bill with no category at all: its payment is worked out each time, to the same.
    let other = v.txn_id(OTHER);
    let plain = add_bill(&mut v, Some(&other));
    v.run(
        "bill.read",
        json!({ "id": plain, "merchant": "Demo", "total": 402.0, "details": {} }),
    )
    .unwrap();
    assert_eq!(scan(&mut v), json!({ "payments": 1, "changed": false }));
    // As an older version of the program left it.
    v.v.main
        .execute(
            "UPDATE d_txn SET category_id = NULL WHERE txn_id = ?1",
            [&t],
        )
        .unwrap();
    assert_eq!(scan(&mut v)["changed"], true);
    assert_eq!(scan(&mut v)["changed"], false);
}

/// Hunt 17: a slip and a dashboard never take a payment of another day by themselves, and the
/// dashboard goes with the slip that brought it.
#[test]
fn a_slip_of_another_day_only_asks_and_its_dashboard_goes_with_it() {
    const NEXT: &str = "UPI/DEMO FUELS/next";
    const OWN: &str = "UPI/DEMO HILLTOP/own";
    let next = ("2026-12-09", -300_00, NEXT);
    let own = ("2026-12-01", -300_00, OWN);
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    more(&mut v, &conn, &[next]);
    // Printed on the 1st, the photo is of the 9th, and only the next fill is there.
    let mut d = slip_of(None);
    d["printed_on"] = json!("2026-12-01");
    let slip = kind(&mut v, Some(300.0), Some("2026-12-09"), d);
    assert_eq!(bill_state(&v, &slip).0, "suggested");
    more(&mut v, &conn, &[own, next]);
    let (own, next) = (v.txn_id(OWN), v.txn_id(NEXT));
    assert_eq!(bill_state(&v, &slip), ("linked".into(), Some(own.clone())));
    // A dashboard of the photo's day is not of that slip; one of the slip's own day is.
    let dash = json!({ "kind": "petrol", "trip": { "trip_tenths": 51_500, "trip_sure": true, "time": null } });
    let ninth = kind(&mut v, None, Some("2026-12-09"), dash.clone());
    assert_eq!(bill_state(&v, &ninth).1, Some(next.clone()));
    let first = kind(&mut v, None, Some("2026-12-01"), dash);
    let on_own = ("linked".to_string(), Some(own.clone()));
    assert_eq!(bill_state(&v, &first), on_own);
    // The payment's words say nothing of petrol: only the slip did.
    let link = json!({ "id": slip, "txn_id": next });
    for (name, args) in [
        ("bill.unlink", json!({ "id": slip })),
        ("bill.remove", json!({ "id": slip })),
        ("bill.link", link),
    ] {
        let (cmd, _) = v.run(name, args).unwrap();
        assert_ne!(bill_state(&v, &first).1, Some(own.clone()), "{name}");
        v.healthy();
        v.run("undo", json!({ "target": cmd })).unwrap();
        assert_eq!(bill_state(&v, &first), on_own, "{name} undone");
        assert_eq!(bill_state(&v, &slip), on_own, "{name} undone");
        v.healthy();
    }
}

/// "Read it as a bill" finds no total: the payment stays. And a reader that was off is asked again.
#[test]
fn a_poor_second_reading_loses_nothing() {
    let (mut v, _) = bank_with(&[("2026-12-09", -450_00, "UPI/DEMO FUELS/b")]);
    let trip = json!({ "kind": "petrol", "trip": { "trip_tenths": 10, "trip_sure": true } });
    let a = kind(&mut v, None, Some("2026-12-09"), trip);
    let on = ("linked".to_string(), Some(v.txn_id("UPI/DEMO FUELS/b")));
    assert_eq!(bill_state(&v, &a), on);
    v.run("bill.kind", json!({ "id": a, "kind": "bill" }))
        .unwrap();
    v.run(
        "bill.read",
        json!({ "id": a, "details": { "kind": "bill" } }),
    )
    .unwrap();
    assert_eq!(bill_state(&v, &a), on);
    let none = json!({ "kind": "petrol", "trip": { "trip_tenths": null, "odometer_km": null, "fuel_bars": null } });
    let b = kind(&mut v, None, Some("2026-12-09"), none);
    v.run("bill.failed", json!({ "id": b, "error": "no model" }))
        .unwrap();
    let waits = pennywise_store::bill_kind::empty_dashboards(&v.v.main).unwrap();
    assert_eq!(waits, [b]);
}

/// A photo from before its data was kept says "not read yet"; then it is kept, once, with the bill's own facts.
#[test]
fn the_info_of_an_older_photo_is_read_when_it_opens() {
    use pennywise_store::photo_fact::{Came, keep, read, view};
    let mut v = vault();
    let id = add_bill(&mut v, None);
    let (blob, info) = view(&v.v.main, &v.v.blobs, &id).unwrap().unwrap();
    assert!(info["photo"].is_null() && info["read"].is_null() && info["name"].is_null());
    assert!(info["added"].as_str().is_some() && info["bytes"].as_i64().unwrap() > 0);
    keep(&v.v.blobs, &blob, &read(b"junk"), Came::default()).unwrap();
    for (model, ok) in [("m:1", true), ("m:2", false)] {
        let m = json!({ "job": "read", "model": model, "seconds": 12.5, "ok": ok });
        pennywise_store::model_time::add(&v.v.main, &m, Some(&id)).unwrap();
    }
    let (_, info) = view(&v.v.main, &v.v.blobs, &id).unwrap().unwrap();
    assert!(info["photo"].is_object() && info["photo"]["place"].is_null());
    assert_eq!(info["read"]["model"], json!("m:1"));
    assert!(
        view(&v.v.main, &v.v.blobs, "no-such-bill")
            .unwrap()
            .is_none()
    );
}

/// Tax on top of the items, in equal parts or by the prices; also for picks that wait for the payment.
#[test]
fn tax_on_top_goes_as_the_user_chose() {
    for (how, waits, asha) in [
        ("equal", false, 25_100),
        ("percent", false, 0),
        ("equal", true, 25_100),
    ] {
        let mut v = bill_vault();
        let t = v.txn_id(KIRANA);
        let id = add_bill(&mut v, (!waits).then_some(t.as_str()));
        // 300 of items, 402 paid.
        v.run("bill.edit", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 402.0,
            "details": { "manual": true, "items": [{ "description": "Dal", "qty": 1, "amount": 100.0 }, { "description": "Soap", "qty": 1, "amount": 200.0 }] } })).unwrap();
        v.run("bill.assign", json!({ "id": id, "extras": how, "items": [{ "line": 0, "category_id": null, "people": [], "me": true }, { "line": 1, "category_id": null, "people": ["Asha"], "me": false }] })).unwrap();
        if waits {
            v.run("bill.link", json!({ "id": id, "txn_id": t }))
                .unwrap();
        }
        let owed: i64 = v.v.main.query_row("SELECT s.amount_minor FROM split_share s JOIN split x ON x.id = s.split_id WHERE x.deleted_at IS NULL AND s.deleted_at IS NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(owed, if asha == 0 { 26_800 } else { asha }, "{how} {waits}");
    }
}

/// The screen of a UPI app has no items: the whole payment is split, also before the bank sends it.
#[test]
fn a_upi_screen_is_split_as_a_whole_and_the_split_waits_for_its_payment() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    // Another total than the payment: it waits, and the user links it by hand.
    let id = add_bill(&mut v, None);
    v.run("bill.edit", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 999.0, "details": { "manual": true, "kind": "upi", "items": [] } })).unwrap();
    let whole = json!({ "mode": "percent", "people": ["Asha"], "values": { "Asha": 25.0 } });
    let ask = |w: &Value| json!({ "id": id, "items": [], "whole": w });
    v.run("bill.assign", ask(&whole)).unwrap();
    // Taken back, and made again.
    v.run("bill.assign", json!({ "id": id, "items": [] }))
        .unwrap();
    let kept = |v: &V| -> Option<String> {
        v.v.main
            .query_row(
                "SELECT json_extract(details, '$.assign_whole.mode') FROM bill WHERE id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert_eq!(kept(&v), None);
    v.run("bill.assign", ask(&whole)).unwrap();
    assert_eq!(kept(&v).as_deref(), Some("percent"));
    v.run("bill.link", json!({ "id": id, "txn_id": t }))
        .unwrap();
    let owed: i64 = v.v.main.query_row("SELECT s.amount_minor FROM split_share s JOIN split x ON x.id = s.split_id WHERE x.deleted_at IS NULL AND s.deleted_at IS NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(owed, 10_050);
}

/// The category set on a UPI screen stays on my part when the screen is split too.
#[test]
fn a_split_upi_screen_keeps_its_category_for_my_part() {
    let mut v = bill_vault();
    let t = v.txn_id(KIRANA);
    let id = add_bill(&mut v, None);
    v.run("bill.edit", json!({ "id": id, "merchant": "Demo Kirana", "date": "2026-12-09", "total": 999.0, "details": { "manual": true, "kind": "upi", "items": [] } })).unwrap();
    let g = cat_id(&v, "shopping");
    v.run("bill.plan", json!({ "id": id, "category_id": g }))
        .unwrap();
    v.run("bill.assign", json!({ "id": id, "items": [], "whole": { "mode": "equal", "people": ["Asha"], "values": {} } })).unwrap();
    v.run("bill.link", json!({ "id": id, "txn_id": t }))
        .unwrap();
    let l = lines(&v, &t);
    assert!(
        l.iter()
            .any(|(_, c, f)| f.is_none() && c.as_deref() == Some(g.as_str())),
        "{l:?}"
    );
}

/// Two photos of one UPI payment, each split: the one that is kept keeps its own split.
#[test]
fn the_kept_upi_screen_keeps_its_own_split() {
    let mut v = bill_vault();
    let mut ids = vec![];
    for (who, n) in [("Asha", 0), ("Ravi", 1)] {
        let id = add_bill(&mut v, None);
        v.run("bill.edit", json!({ "id": id, "merchant": format!("Demo {n}"), "date": "2026-12-09", "total": 999.0, "details": { "manual": true, "kind": "upi", "items": [] } })).unwrap();
        v.run("bill.assign", json!({ "id": id, "items": [], "whole": { "mode": "equal", "people": [who], "values": {} } })).unwrap();
        ids.push(id);
    }
    v.run("bill.keep_one", json!({ "id": ids[0], "drop": ids[1] }))
        .unwrap();
    let k: Option<String> =
        v.v.main
            .query_row(
                "SELECT json_extract(details, '$.assign_whole.people') FROM bill WHERE id = ?1",
                [&ids[0]],
                |r| r.get(0),
            )
            .unwrap();
    assert_eq!(k.as_deref(), Some(r#"["Asha"]"#));
}

/// A payment that a rule filed before its salary slip came: the scan at unlock files it by the slip.
#[test]
fn the_unlock_scan_files_an_old_payment_by_its_slip() {
    let slip = json!({ "kind": "salary", "salary": { "month": "2026-11", "net": 38_200_00,
        "gross": 38_200_00, "total_deductions": 0, "earnings": [], "deductions": [] } });
    let (mut v, conn) = bank_with(&[("2026-11-28", -38_200_00, "NEFT RENT")]);
    let id = kind(&mut v, None, None, slip);
    more(
        &mut v,
        &conn,
        &[("2026-11-30", 38_200_00, "NEFT DEMO WORKS SALARY")],
    );
    let pay = v.txn_id("NEFT DEMO WORKS SALARY");
    assert_eq!(bill_state(&v, &id).1, Some(pay.clone()));
    // As an older version left it: a rule's category on the row.
    v.v.main.execute("UPDATE d_txn SET cat_source = 'custom', category_id = (SELECT id FROM category WHERE name = 'Friend Settlement' LIMIT 1) WHERE txn_id = ?1", [&pay]).unwrap();
    v.run("bill.guess_scan", json!({})).unwrap();
    let cat: Option<String> = v.v.main.query_row("SELECT c.name FROM d_txn d JOIN category c ON c.id = d.category_id WHERE d.txn_id = ?1", [&pay], |r| r.get(0)).unwrap();
    assert_eq!(cat.as_deref(), Some("Salary"));
}
