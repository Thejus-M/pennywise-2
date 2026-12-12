//! Made-up data for the demo login (R14): three months of a believable
//! Indian household budget, so every screen has something to show. Nothing
//! here is real. It goes through the same commands a user would send, so it
//! is undoable and the derive tables are built the normal way.

use pennywise_core::calendar::Date;
use serde_json::{Value, json};

use crate::cmd::{self, Command};
use crate::command::CmdMeta;
use crate::db::Db;

struct Filler<'a> {
    db: &'a mut Db,
    n: u32,
}

impl Filler<'_> {
    fn run(&mut self, name: &str, args: Value) -> crate::Result<Value> {
        self.n += 1;
        let id = format!("demo-{}", self.n);
        let c = Command::parse(name, &args).map_err(|e| crate::Error::Invalid(e.to_string()))?;
        let meta = CmdMeta {
            cmd_id: &id,
            name,
            args: &args,
            client: "demo",
        };
        cmd::run(self.db, &meta, c)
            .map(|o| o.result)
            .map_err(|e| crate::Error::Invalid(e.to_string()))
    }

    fn cat(&self, key: &str) -> Option<String> {
        self.db
            .query_row(
                "SELECT id FROM category WHERE key = ?1 AND deleted_at IS NULL",
                [key],
                |r| r.get(0),
            )
            .ok()
    }

    fn id(v: &Value) -> String {
        v["id"].as_str().unwrap_or_default().to_string()
    }

    #[allow(clippy::too_many_arguments)]
    fn pay(
        &mut self,
        acc: &str,
        day: Date,
        out: bool,
        rupees: i64,
        text: &str,
        cat: Option<&str>,
        rail: &str,
    ) -> crate::Result<String> {
        let text = bank_text(out, text);
        let mut a = json!({
            "account_id": acc,
            "booked_on": day.to_string(),
            "direction": if out { "out" } else { "in" },
            "amount": rupees.to_string(),
            "text": text,
            "rail": rail,
        });
        if let Some(c) = cat.and_then(|k| self.cat(k)) {
            a["category_id"] = json!(c);
        }
        let r = self.run("txn.create", a)?;
        Ok(Self::id(&r))
    }
}

/// A short demo narration ("UPI/<name>/<remark>") written the way SBI prints
/// a UPI line, so the demo shows names and remarks as real rows do.
fn bank_text(out: bool, text: &str) -> String {
    let Some(rest) = text.strip_prefix("UPI/") else {
        return text.to_string();
    };
    let (name, remark) = rest.split_once('/').unwrap_or((rest, ""));
    let (way, dc) = if out { ("TO", "DR") } else { ("FROM", "CR") };
    format!("UPI- TRANSFER {way} 40123456789 UPI/{dc}/412345678901/{name}/SBIN/demo@ybl/{remark}")
}

/// Made-up receipt photos (crates/store/demo), drawn for the demo.
const CAFE_JPG: &[u8] = include_bytes!("../demo/demo-cafe.jpg");
const GROCER_JPG: &[u8] = include_bytes!("../demo/demo-grocer.jpg");
const DINNER_JPG: &[u8] = include_bytes!("../demo/demo-dinner.jpg");

/// Fill a new, seeded vault with demo data ending on `today`.
pub fn fill(v: &mut crate::vault::Vault, today: Date) -> crate::Result<()> {
    let photos = [
        crate::bill::put_photo(&v.blobs, CAFE_JPG, "image/jpeg")?,
        crate::bill::put_photo(&v.blobs, GROCER_JPG, "image/jpeg")?,
        crate::bill::put_photo(&v.blobs, DINNER_JPG, "image/jpeg")?,
    ];
    let mut f = Filler {
        db: &mut v.main,
        n: 0,
    };
    let day = |n: i64| today.add_days(-n).unwrap_or(today);
    let start = day(95);
    let bank = Filler::id(&f.run(
        "account.create",
        json!({"name": "SBI savings", "kind": "savings", "last4": "4321", "institution": "SBI",
               "opening": "84,500", "opening_date": start.to_string(), "min_balance": "10,000"}),
    )?);
    let card = Filler::id(&f.run(
        "account.create",
        json!({"name": "HDFC Millennia", "kind": "credit_card", "last4": "9876", "opening": "0", "institution": "HDFC",
               "opening_date": start.to_string(),
               "card": {"limit": "1.5l", "statement_day": 15, "due_day": 5}}),
    )?);

    f.run("account.update", json!({"id": card, "network": "rupay"}))?;

    let rainy = Filler::id(&f.run(
        "account.create",
        json!({"name": "ICICI emergency fund", "kind": "savings", "purpose": "emergency", "last4": "5555", "institution": "ICICI",
               "opening": "1,20,000", "opening_date": start.to_string()}),
    )?);

    // A small fixed list of shops, picked in turn: the same demo every start.
    let food = [
        ("UPI/Swiggy/order", 412, "food_out.delivery"),
        ("UPI/Chai Point", 120, "food_out.cafes"),
        ("UPI/Udupi Grand/lunch", 260, "food_out.lunch"),
        ("UPI/Zomato/order", 538, "food_out.delivery"),
        ("UPI/Third Wave Coffee", 340, "food_out.cafes"),
    ];
    let shop = [
        ("UPI/BigBasket", 2_140, "groceries.provisions"),
        ("UPI/Fresh veg cart", 310, "groceries.produce"),
        ("UPI/Nandini milk", 540, "groceries.dairy"),
        ("UPI/DMart", 1_870, "groceries.household"),
    ];
    let go = [
        ("UPI/Uber/trip", 286, "transport.cab"),
        ("UPI/Namma Metro recharge", 500, "transport.public"),
        ("UPI/HP petrol pump", 1_200, "transport.fuel"),
    ];
    let mut i = 0usize;
    let mut n = 95i64;
    while n >= 0 {
        let d = day(n);
        let dom = d.day();
        if dom == 1 {
            f.pay(
                &bank,
                d,
                false,
                72_000,
                "NEFT/ACME SOFTWARE PVT LTD/SALARY",
                Some("salary.monthly"),
                "neft",
            )?;
        }
        if dom == 2 {
            let out = f.pay(
                &bank,
                d,
                true,
                10_000,
                "UPI/Self/to emergency fund",
                None,
                "upi",
            )?;
            let inn = f.pay(
                &rainy,
                d,
                false,
                10_000,
                "UPI/Self/from savings",
                None,
                "upi",
            )?;
            f.run(
                "transfer.link",
                json!({"out_txn_id": out, "in_txn_id": inn, "kind": "own"}),
            )?;
        }
        if dom == 5 && n > 20 {
            let out = f.pay(
                &bank,
                d,
                true,
                11_480,
                "CRED/CREDIT CARD BILL/9876",
                None,
                "upi",
            )?;
            f.run(
                "transfer.link",
                json!({"out_txn_id": out, "kind": "card_bill"}),
            )?;
        }
        if dom == 3 {
            f.pay(
                &bank,
                d,
                true,
                18_000,
                "UPI/Landlord Rao/rent",
                Some("housing.rent"),
                "upi",
            )?;
        }
        if dom == 7 {
            f.pay(
                &bank,
                d,
                true,
                1_340,
                "BESCOM electricity bill",
                Some("bills.electricity"),
                "upi",
            )?;
            f.pay(
                &card,
                d,
                true,
                649,
                "NETFLIX.COM",
                Some("subscriptions.streaming"),
                "card_online",
            )?;
        }
        if dom == 12 {
            f.pay(
                &bank,
                d,
                true,
                299,
                "UPI/Jio prepaid recharge",
                Some("bills.mobile"),
                "upi",
            )?;
            f.pay(
                &card,
                d,
                true,
                1_950,
                "CLAUDE.AI SUBSCRIPTION",
                Some("subscriptions.ai"),
                "card_online",
            )?;
        }
        if dom == 20 {
            f.pay(
                &bank,
                d,
                true,
                5_000,
                "SIP/Demo Index Fund",
                Some("invest.mutual_funds"),
                "nach",
            )?;
        }
        if n % 2 == 0 {
            let (t, a, c) = food[i % food.len()];
            f.pay(&bank, d, true, a + (i as i64 % 5) * 20, t, Some(c), "upi")?;
        }
        if n % 4 == 1 {
            let (t, a, c) = shop[i % shop.len()];
            f.pay(&bank, d, true, a + (i as i64 % 3) * 45, t, Some(c), "upi")?;
        }
        if n % 3 == 2 {
            let (t, a, c) = go[i % go.len()];
            f.pay(&card, d, true, a, t, Some(c), "card_online")?;
        }
        i += 1;
        n -= 1;
    }
    // Lines still to sort: the review run and "to review" have work.
    f.pay(&bank, day(2), true, 780, "UPI/9876543210@ybl", None, "upi")?;
    f.pay(
        &bank,
        day(1),
        false,
        1_500,
        "UPI/Asha K/payment",
        None,
        "upi",
    )?;
    // Rohan's part came in but is not marked yet: the stub offers it.
    f.pay(
        &bank,
        day(0),
        false,
        1_500,
        "UPI/Rohan M/dinner share",
        None,
        "upi",
    )?;
    f.pay(
        &card,
        day(0),
        true,
        3_499,
        "AMAZON PAY INDIA",
        None,
        "card_online",
    )?;

    // A refund: shoes sent back.
    let shoes = f.pay(
        &card,
        day(24),
        true,
        2_499,
        "AMAZON/Running shoes",
        Some("shopping.footwear"),
        "card_online",
    )?;
    let back = f.pay(
        &card,
        day(17),
        false,
        2_499,
        "AMAZON REFUND/Running shoes",
        None,
        "card_online",
    )?;
    f.run(
        "refund.link",
        json!({"refund_txn_id": back, "purchase_txn_id": shoes}),
    )?;

    // Your own category, with its own icon.
    if let Some(fo) = f.cat("food_out") {
        let c = f.run(
            "category.create",
            json!({"name": "Late-night snacks", "parent_id": fo, "icon": "moon"}),
        )?;
        let cid = Filler::id(&c);
        for k in [30, 16, 6] {
            let t = f.pay(&bank, day(k), true, 180, "UPI/Midnight Maggi", None, "upi")?;
            f.run("txn.categorise", json!({"id": t, "category_id": cid}))?;
        }
    }

    // A dinner split three ways; Asha paid back (the line above), Rohan has not.
    let dinner = f.pay(
        &bank,
        day(9),
        true,
        4_500,
        "UPI/Toit Brewpub/dinner",
        Some("food_out.dinner"),
        "upi",
    )?;
    f.run(
        "split.set",
        json!({"txn_id": dinner, "shares": [
            {"name": "Asha", "amount_minor": 150_000},
            {"name": "Rohan", "amount_minor": 150_000}],
            // by line, as the splitter saves it: who had what, then each one's part fixed at ₹1,500
            "detail": {
                "people": ["Asha", "Rohan"],
                "items": (1..=8).map(|line| match line {
                    2 => json!({"line": line, "people": ["You", "Rohan"], "mode": "even", "values": {}}),
                    6 => json!({"line": line, "people": ["You", "Asha"], "mode": "shares", "values": {"You": 2, "Asha": 1}}),
                    _ => json!({"line": line, "people": ["You", "Asha", "Rohan"], "mode": "even", "values": {}}),
                }).collect::<Vec<_>>(),
                "overrides": {"Asha": 1500, "Rohan": 1500}
            }}),
    )?;
    f.run(
        "txn.note",
        json!({"id": dinner, "note": "Asha's birthday dinner"}),
    )?;
    let asha: Option<String> = f.db.query_row(
        "SELECT s.id FROM split_share s JOIN person p ON p.id = s.person_id WHERE p.name = 'Asha'",
        [],
        |r| r.get(0),
    ).ok();
    let asha_paid: Option<String> =
        f.db.query_row("SELECT id FROM txn WHERE text LIKE '%/Asha K/%'", [], |r| {
            r.get(0)
        })
        .ok();
    if let (Some(s), Some(t)) = (asha, asha_paid) {
        f.run("split.settle", json!({"id": s, "txn_id": t}))?;
    }
    // Groceries shared with a flatmate, half each.
    let grocer = f.pay(
        &bank,
        day(4),
        true,
        2_095,
        "UPI/Fresh Mart",
        Some("groceries.provisions"),
        "upi",
    )?;
    f.run(
        "split.set",
        json!({"txn_id": grocer, "shares": [{"name": "Karan (flatmate)", "amount_minor": 104_750}]}),
    )?;
    let cafe = f.pay(
        &bank,
        day(3),
        true,
        340,
        "UPI/Third Wave Coffee/Indiranagar",
        Some("food_out.cafes"),
        "upi",
    )?;

    // Bill photos, already read, each linked to its payment.
    let bills = [
        (
            &photos[0],
            &cafe,
            "Third Wave Coffee",
            day(3),
            340.0,
            16.19,
            json!([["Cappuccino", 220.0], ["Banana bread", 120.0]]),
        ),
        (
            &photos[1],
            &grocer,
            "Fresh Mart",
            day(4),
            2095.0,
            45.70,
            json!([
                ["Toor dal 1kg", 168.0],
                ["Basmati rice 5kg", 785.0],
                ["Sunflower oil 1L", 172.0],
                ["Atta 5kg", 295.0],
                ["Onions 2kg", 90.0],
                ["Detergent", 335.0],
                ["Biscuits x3", 150.0],
                ["Paneer 200g", 100.0]
            ]),
        ),
        (
            &photos[2],
            &dinner,
            "Toit Brewpub",
            day(9),
            4500.0,
            214.29,
            json!([
                ["Paneer tikka", 420.0],
                ["Butter chicken", 560.0],
                ["Garlic naan x4", 360.0],
                ["Dal makhani", 380.0],
                ["Fresh lime soda x3", 450.0],
                ["Gulab jamun x3", 330.0],
                ["Service charge", 750.0],
                ["Mocktails x3", 1035.0]
            ]),
        ),
    ];
    for (blob, txn, shop, d, total, tax, items) in bills {
        let b = Filler::id(&f.run(
            "bill.add",
            json!({"blob_id": blob, "mime": "image/jpeg", "txn_id": txn}),
        )?);
        let items: Vec<Value> = items
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, x)| {
                // Made-up reads: one item has its own category, one an MRP above its price.
                let mut it = json!({"description": x[0], "amount": x[1],
                    "category": {"category": "Groceries", "subcategory": "Provisions", "from": "bill"}});
                if i == 5 {
                    it["category"] = json!({"category": "Personal Care", "subcategory": "Toiletries", "from": "item"});
                }
                if i == 1 {
                    it["original"] = json!(x[1].as_f64().unwrap_or(0.0) + 40.0);
                }
                it
            })
            .collect();
        f.run(
            "bill.read",
            json!({"id": b, "merchant": shop, "date": d.to_string(), "total": total, "tax_total": tax,
                   "details": {"items": items, "confidence": 0.94,
                   "category": {"category": "Groceries", "subcategory": "Provisions"}}}),
        )?;
    }
    // One more bill, not linked yet: the "to link" list has work.
    f.run(
        "bill.add",
        json!({"blob_id": photos[0], "mime": "image/jpeg"}),
    )
    .and_then(|b| {
        let id = Filler::id(&b);
        f.run(
            "bill.failed",
            json!({"id": id, "error": "demo: this one could not be read"}),
        )
    })?;

    for (name, rupees, cadence, start_on, key) in [
        ("Rent", 18_000, "monthly", 3, "housing.rent"),
        ("Netflix", 649, "monthly", 7, "subscriptions.streaming"),
        ("Jio recharge", 299, "monthly", 12, "bills.mobile"),
        ("Claude Pro", 1_950, "monthly", 12, "subscriptions.ai"),
    ] {
        let first = Date::new(start.year(), start.month(), start_on).unwrap_or(start);
        let mut a = json!({"name": name, "amount_minor": -rupees * 100, "cadence": cadence,
                           "start_on": first.to_string()});
        if let Some(c) = f.cat(key) {
            a["category_id"] = json!(c);
        }
        f.run("recurring.add", a)?;
    }

    // The card's last bill, closed on the 15th, due on the 5th.
    let m = today.month_of();
    let closes = if today.day() > 15 {
        m.first()
    } else {
        m.prev().unwrap_or(m).first()
    };
    let closes = Date::new(closes.year(), closes.month(), 15).unwrap_or(today);
    let due = closes.add_days(21).unwrap_or(today);
    f.run(
        "card.statement_set",
        json!({"account_id": card, "closes_on": closes.to_string(), "due_on": due.to_string(),
               "amount_minor": 1_284_600, "min_due_minor": 64_200}),
    )?;

    // Goals: one in the emergency-fund account, one counted by hand.
    f.run(
        "goal.add",
        json!({"name": "Emergency fund: 6 months", "target_minor": 18_000_000, "account_id": rainy, "icon": "umbrella"}),
    )?;
    let goa = Date::new(
        today.year() + i32::from(today.month() > 6),
        (today.month() + 6 - 1) % 12 + 1,
        1,
    )
    .unwrap_or(today);
    f.run(
        "goal.add",
        json!({"name": "Goa trip", "target_minor": 3_000_000, "saved_minor": 1_200_000, "by_on": goa.to_string(), "icon": "plane"}),
    )?;

    // Payments no rule knows, with what the local model guessed (the demo has
    // no model: these guesses are written as a run would leave them).
    for (d, rupees, text, key) in [
        (3, 340, "UPI/Rapido Bike/ride", "transport.cab"),
        (4, 1_290, "UPI/Cult Fit/monthly", "health.fitness"),
        (6, 260, "POS/Third Wave Coffee", "food_out.cafes"),
    ] {
        let id = f.pay(&bank, day(d), true, rupees, text, None, "upi")?;
        f.db.execute(
            "INSERT INTO category_guess (txn_id, category_id, model, created_at) \
             SELECT ?1, coalesce((SELECT id FROM category WHERE key = ?2), \
              (SELECT id FROM category WHERE key = substr(?2, 1, instr(?2, '.') - 1))), 'gemma4:e2b', \
              strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
             WHERE coalesce((SELECT id FROM category WHERE key = ?2), \
              (SELECT id FROM category WHERE key = substr(?2, 1, instr(?2, '.') - 1))) IS NOT NULL",
            rusqlite::params![id, key],
        )?;
        crate::derive::refresh_txns(f.db, std::slice::from_ref(&id))?;
    }

    // What the owner has and owes outside the bank (step 19), and the tax facts
    // the bank lines cannot show.
    let as_of = today.to_string();
    for (name, kind, rupees, rate) in [
        ("EPF (employer)", "epf", 324_000, Some(825)),
        ("PPF", "ppf", 186_500, Some(710)),
        ("SBI fixed deposit", "fd", 100_000, Some(680)),
        ("Index fund SIP", "mutual_fund", 242_300, None),
        ("Gold coins", "gold", 61_000, None),
        ("Car loan", "car_loan", 278_000, Some(920)),
        ("Personal loan", "personal_loan", 45_000, Some(1450)),
    ] {
        f.run(
            "holding.add",
            json!({"name": name, "kind": kind, "value_minor": rupees * 100, "as_of": as_of, "rate_bps": rate}),
        )?;
    }
    f.run(
        "setting.set",
        json!({"key": "tax.profile", "value": {
            "salaried": true, "c80_minor": 9_000_000, "d80_minor": 2_500_000,
            "nps_minor": 0, "home_interest_minor": 0, "hra_minor": 12_000_000, "other_income_minor": 60_000_000
        }}),
    )?;

    // The savings account is checked against the bank up to last month's end.
    let up_to = today.month_of().prev().map(|m| m.last()).unwrap_or(today);
    let bal = crate::lock::balance_at(f.db, &bank, &up_to.to_string())?;
    f.run(
        "account.reconcile",
        json!({"account_id": bank, "up_to": up_to.to_string(), "balance_minor": bal}),
    )?;
    Ok(())
}
