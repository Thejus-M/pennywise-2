//! People: merge, rename, other names, paying back several parts. Made-up names only.

#![allow(clippy::inconsistent_digit_grouping, dead_code)] // amounts are written as rupees_paise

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
        accounts: vec![ReadAccount {
            ext_ref: SAV.into(),
            kind: "savings".into(),
            last4: Some("1234".into()),
            name: "SBI savings ••1234".into(),
            network: None,
            quiet: false,
        }],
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

/// Payments of ₹900 to a shop, one a day, and one credit at the end.
fn with(n: usize) -> (V, Vec<String>) {
    let mut v = vault();
    let (_, r) = v
        .run("bank.add", json!({ "bank": "sbi", "label": "SBI" }))
        .unwrap();
    let conn = r["id"].as_str().unwrap().to_string();
    let mut bal = 10_000_000_00;
    let mut lines = Vec::new();
    for i in 0..n {
        bal -= 900_00;
        let day = format!("2026-{:02}-{:02}", 1 + i / 28, 1 + i % 28);
        lines.push(line(
            &day,
            -900_00,
            &format!("UPI/DR/{i:012}/DEMO STORES/YESB/demo@ybl/x"),
            bal,
            i as i64,
        ));
    }
    bal += 600_00;
    lines.push(line(
        "2026-12-09",
        600_00,
        "UPI- TRANSFER FROM 40123456789 UPI/CR/412345678901/ASHA K/SBIN/demo@ybl/x",
        bal,
        n as i64,
    ));
    v.import(&conn, &read(lines, bal, "2026-12-10")).unwrap();
    let ids =
        v.v.main
            .prepare("SELECT id FROM txn WHERE amount_minor < 0 ORDER BY booked_on")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<Vec<String>, _>>()
            .unwrap();
    assert_eq!(ids.len(), n);
    (v, ids)
}

fn split(v: &mut V, txn: &str, names: &[&str]) {
    let shares: Vec<Value> = names
        .iter()
        .map(|n| json!({ "name": n, "amount_minor": 300_00 }))
        .collect();
    let values: serde_json::Map<String, Value> =
        names.iter().map(|n| (n.to_string(), json!(300))).collect();
    v.run(
        "split.set",
        json!({ "txn_id": txn, "shares": shares,
            "detail": { "people": names, "overrides": values, "items": [{ "line": 1, "people": names }] } }),
    )
    .unwrap();
}

fn people(v: &V) -> Vec<pennywise_store::split::PersonView> {
    pennywise_store::split::people(&v.v.main).unwrap()
}

fn id(v: &V, name: &str) -> String {
    people(v)
        .into_iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

/// Everything a merge may touch, to compare before and after.
fn all(v: &V) -> String {
    let groups: Option<String> =
        v.v.main
            .query_row(
                "SELECT value FROM setting WHERE key = 'split.groups' AND deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .ok();
    let notes: Vec<String> =
        v.v.main
            .prepare(
                "SELECT note FROM txn_alloc WHERE deleted_at IS NULL AND flow = 'lent' ORDER BY id",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
    format!(
        "{}{groups:?}{notes:?}",
        serde_json::to_string(&people(v)).unwrap()
    )
}

#[test]
fn a_merge_moves_everything_and_undo_brings_it_back() {
    let (mut v, t) = with(3);
    split(&mut v, &t[0], &["Asha"]);
    split(&mut v, &t[1], &["ASHA K", "Ravi"]);
    v.run(
        "setting.set",
        json!({ "key": "split.groups", "value": [{ "name": "Home", "members": ["Asha K", "Ravi"] }] }),
    )
    .unwrap();
    let before = all(&v);
    let (from, into) = (id(&v, "ASHA K"), id(&v, "Asha"));
    let (cmd, _) = v
        .run("person.merge", json!({ "from_id": from, "into_id": into }))
        .unwrap();
    let p = people(&v);
    assert_eq!(p.len(), 2);
    let asha = p.iter().find(|p| p.name == "Asha").unwrap();
    assert_eq!((asha.owes_minor, asha.shares.len()), (600_00, 2));
    assert_eq!(asha.also, ["ASHA K"]);
    let after = all(&v);
    assert_eq!(
        after.matches("ASHA K").count(),
        1,
        "only as the other name: {after}"
    );
    assert!(!after.contains("Asha K"), "{after}");
    // The old name still finds her, in a new split too.
    split(&mut v, &t[2], &["asha k"]);
    assert_eq!(people(&v).len(), 2);
    let c = pennywise_store::views::contacts(&v.v.main).unwrap();
    assert_eq!(c[0].person_id.as_deref(), Some(into.as_str()));
    v.healthy();
    v.run("split.remove", json!({ "txn_id": t[2] })).unwrap();
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(all(&v), before);
    v.healthy();
}

#[test]
fn two_people_in_one_split_are_not_merged() {
    let (mut v, t) = with(1);
    split(&mut v, &t[0], &["Asha", "Ravi"]);
    let e = v
        .run(
            "person.merge",
            json!({ "from_id": id(&v, "Asha"), "into_id": id(&v, "Ravi") }),
        )
        .unwrap_err();
    assert!(format!("{e:?}").contains("two people"), "{e:?}");
    assert_eq!(people(&v).len(), 2);
}

#[test]
fn a_new_name_is_in_the_saved_split_and_the_old_one_still_works() {
    let (mut v, t) = with(2);
    split(&mut v, &t[0], &["Asha", "Ravi"]);
    let a = id(&v, "Asha");
    v.run("person.rename", json!({ "id": a, "name": "Asha N" }))
        .unwrap();
    assert!(!all(&v).contains("\"Asha\":"), "{}", all(&v));
    // What the split page saves again: no second person.
    split(&mut v, &t[0], &["Asha N", "Ravi"]);
    split(&mut v, &t[1], &["Asha"]);
    assert_eq!(people(&v).len(), 2);
    // Back to the old name.
    v.run("person.rename", json!({ "id": a, "name": "Asha" }))
        .unwrap();
    let p = people(&v);
    let asha = p.iter().find(|p| p.id == a).unwrap();
    assert_eq!(
        (asha.name.as_str(), asha.also.clone()),
        ("Asha", vec!["Asha N".to_string()])
    );
    assert!(
        v.run("person.rename", json!({ "id": a, "name": "ravi" }))
            .is_err()
    );
}

#[test]
fn another_name_is_given_and_taken_away() {
    let (mut v, t) = with(1);
    split(&mut v, &t[0], &["Asha", "Ravi"]);
    let (a, r) = (id(&v, "Asha"), id(&v, "Ravi"));
    v.run("person.name_add", json!({ "id": a, "name": "ASHA K" }))
        .unwrap();
    assert!(
        v.run("person.name_add", json!({ "id": r, "name": "asha k" }))
            .is_err()
    );
    let c = pennywise_store::views::contacts(&v.v.main).unwrap();
    assert_eq!(c[0].person_id.as_deref(), Some(a.as_str()));
    v.run("person.name_remove", json!({ "id": a, "name": "ASHA K" }))
        .unwrap();
    assert!(
        pennywise_store::views::contacts(&v.v.main).unwrap()[0]
            .person_id
            .is_none()
    );
}

#[test]
fn all_parts_count_and_are_paid_back_in_one_step() {
    let (mut v, t) = with(210);
    for x in &t {
        split(&mut v, x, &["Asha"]);
    }
    let p = people(&v);
    assert_eq!(
        p[0].owes_minor,
        210 * 300_00,
        "every part, not the first 200"
    );
    let ids: Vec<&str> = p[0].shares.iter().map(|s| s.id.as_str()).collect();
    let credit: String =
        v.v.main
            .query_row("SELECT id FROM txn WHERE amount_minor > 0", [], |r| {
                r.get(0)
            })
            .unwrap();
    let (cmd, _) = v
        .run("split.settle_many", json!({ "ids": ids, "txn_id": credit }))
        .unwrap();
    let p = people(&v);
    assert_eq!(p[0].owes_minor, 0);
    assert!(
        p[0].shares
            .iter()
            .all(|s| s.settled_txn_id.as_deref() == Some(credit.as_str()))
    );
    v.run("undo", json!({ "target": cmd })).unwrap();
    assert_eq!(people(&v)[0].owes_minor, 210 * 300_00);
    v.healthy();
}
