//! A bill's items and charges as rows: projected from the JSON, kept equal to it.

use pennywise_crypto::Dek;
use pennywise_store::items;
use pennywise_store::ledger;
use pennywise_store::vault::Vault;
use serde_json::json;

fn vault() -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::now_v7().to_string();
    let mut v = Vault::create(dir.path(), &id, &Dek::generate().unwrap()).unwrap();
    ledger::seed(&mut v.main).unwrap();
    (dir, v)
}

fn add_bill(v: &Vault, id: &str, details: serde_json::Value) {
    v.main
        .execute(
            "INSERT INTO bill (id, blob_id, mime, state, link_state, details, created_at, updated_at) \
             VALUES (?1, ?2, 'image/png', 'read', 'none', ?3, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z')",
            rusqlite::params![id, "a".repeat(64), details.to_string()],
        )
        .unwrap();
}

fn grand() -> serde_json::Value {
    json!({
        "items": [
            {"description": "Sample Rice Dish (Quarter)", "qty": 1, "rate": 271.5, "amount": 271.5, "category": {"category": "Food Out", "subcategory": "Dinner"}},
            {"description": "Sample Rice Dish (Half)", "qty": 1, "rate": 542.9, "amount": 542.9},
            {"name": "Other Rice Dish (Quarter)", "qty": 1, "amount": 248.6}
        ],
        "fees": [{"label": "Packing", "amount": 10.0}, {"label": "Delivery", "waived": true}],
        "taxes": [{"rate": 5.0, "cgst": 26.58, "sgst": 26.58}],
        "discount": 20.0,
        "roundOff": -0.5
    })
}

#[test]
fn parse_reads_items_and_charges() {
    let (items, charges) = items::parse(&grand());
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].1, "Sample Rice Dish (Quarter)");
    assert_eq!(items[0].2, Some(1_000_000));
    assert_eq!(items[0].3, Some(27_150));
    assert_eq!(items[0].6.as_deref(), Some("Food Out"));
    assert_eq!(items[2].1, "Other Rice Dish (Quarter)");
    let kinds: Vec<_> = charges.iter().map(|c| c.0).collect();
    assert_eq!(kinds, ["discount", "fee", "fee", "tax", "tax", "round"]);
    assert_eq!(charges[0].3, -2_000);
    assert!(charges[2].4, "free delivery is kept as waived");
    assert_eq!(charges[3].2, Some(500));
}

#[test]
fn project_equals_json_and_follows_edits() {
    let (_d, v) = vault();
    add_bill(&v, "b1", grand());
    items::project(&v.main, "b1").unwrap();
    assert!(items::mismatches(&v.main).unwrap().is_empty());
    let n: i64 = v
        .main
        .query_row("SELECT count(*) FROM d_bill_item", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 3);
    // an edit that drops an item
    let mut d = grand();
    d["items"].as_array_mut().unwrap().pop();
    v.main
        .execute(
            "UPDATE bill SET details = ?1 WHERE id = 'b1'",
            [d.to_string()],
        )
        .unwrap();
    assert_eq!(items::mismatches(&v.main).unwrap(), ["b1"]);
    items::project(&v.main, "b1").unwrap();
    assert!(items::mismatches(&v.main).unwrap().is_empty());
}

#[test]
fn backfill_fills_old_bills_once() {
    let (_d, v) = vault();
    add_bill(&v, "old", grand());
    add_bill(&v, "plain", json!({"confidence": 0.9}));
    assert_eq!(items::backfill(&v.main).unwrap(), 2);
    assert!(items::mismatches(&v.main).unwrap().is_empty());
    assert_eq!(
        items::backfill(&v.main).unwrap(),
        1,
        "a bill with no rows at all is tried again, harmlessly"
    );
}
