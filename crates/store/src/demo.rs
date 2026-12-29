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
    /// The credit card: its rows print the shop's name, not a UPI line.
    card: String,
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

    /// The payee the payments with this bank text were filed under.
    fn payee_of(&self, text: &str) -> Option<String> {
        self.db
            .query_row(
                "SELECT d.payee_id FROM d_txn d JOIN txn t ON t.id = d.txn_id \
                 WHERE t.text = ?1 AND d.payee_id IS NOT NULL LIMIT 1",
                [text],
                |r| r.get(0),
            )
            .ok()
    }

    fn id(v: &Value) -> String {
        v["id"].as_str().unwrap_or_default().to_string()
    }

    /// Write a made-up read of a bill photo: its shop, day, total and items.
    #[allow(clippy::too_many_arguments)]
    fn read_bill(
        &mut self,
        id: &str,
        shop: &str,
        d: Date,
        total: f64,
        tax: f64,
        items: &Value,
        cat: &str,
        sub: &str,
    ) -> crate::Result<()> {
        let items: Vec<Value> = items
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, x)| {
                // Made-up reads: one item has its own category, one an MRP above its price.
                let amount = x[1].as_f64().unwrap_or(0.0);
                let (qty, unit) = pack(x[0].as_str().unwrap_or_default());
                let mut it = json!({"description": x[0], "amount": x[1], "qty": qty, "unit": unit,
                    "rate": (amount / qty * 100.0).round() / 100.0,
                    "category": {"category": cat, "subcategory": sub, "from": "bill"}});
                if i == 5 {
                    it["category"] = json!({"category": "Personal Care", "subcategory": "Grooming Products", "from": "item"});
                }
                if i == 1 {
                    it["original"] = json!(x[1].as_f64().unwrap_or(0.0) + 40.0);
                }
                it
            })
            .collect();
        self.run(
            "bill.read",
            json!({"id": id, "merchant": shop, "date": d.to_string(), "total": total, "tax_total": tax,
                   "details": {"items": items, "confidence": 0.94,
                   "category": {"category": cat, "subcategory": sub}}}),
        )?;
        Ok(())
    }

    /// Someone's share on a split payment, by their name.
    fn share(&self, txn: &str, name: &str) -> Option<String> {
        self.db
            .query_row(
                "SELECT s.id FROM split_share s JOIN person p ON p.id = s.person_id \
                 JOIN split sp ON sp.id = s.split_id \
                 WHERE sp.txn_id = ?1 AND p.name = ?2 AND s.deleted_at IS NULL",
                [txn, name],
                |r| r.get(0),
            )
            .ok()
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
        let text = if acc == self.card {
            card_text(text)
        } else {
            bank_text(out, text)
        };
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

/// A card row: the shop's name as a card statement prints it ("SWIGGY").
fn card_text(text: &str) -> String {
    match text.strip_prefix("UPI/") {
        Some(rest) => rest.split('/').next().unwrap_or(rest).to_uppercase(),
        None => text.to_string(),
    }
}

/// How much of an item a bill line is, from its printed name: "Atta 5kg" is
/// 5 kg, "Garlic naan x4" is 4 pieces, anything else is one piece.
fn pack(name: &str) -> (f64, &'static str) {
    let last = name.rsplit(' ').next().unwrap_or_default().to_lowercase();
    if let Some(n) = last.strip_prefix('x').and_then(|n| n.parse::<f64>().ok()) {
        return (n, "pcs");
    }
    let digits: String = last
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let unit = &last[digits.len()..];
    let unit = match unit {
        "kg" => "kg",
        "g" => "g",
        "l" => "l",
        "ml" => "ml",
        _ => return (1.0, "pcs"),
    };
    match digits.parse::<f64>() {
        Ok(n) if n > 0.0 => (n, unit),
        _ => (1.0, "pcs"),
    }
}

/// Made-up receipt photos (crates/store/demo), drawn for the demo.
const CAFE_JPG: &[u8] = include_bytes!("../demo/demo-cafe.jpg");
const GROCER_JPG: &[u8] = include_bytes!("../demo/demo-grocer.jpg");
const DINNER_JPG: &[u8] = include_bytes!("../demo/demo-dinner.jpg");
/// One photo for each of the other demo bills, so a bill never shows another shop's photo.
const MORE_JPG: [&[u8]; 6] = [
    include_bytes!("../demo/demo-basket.jpg"),
    include_bytes!("../demo/demo-raintree.jpg"),
    include_bytes!("../demo/demo-pharmacy.jpg"),
    include_bytes!("../demo/demo-homestay.jpg"),
    include_bytes!("../demo/demo-chai.jpg"),
    include_bytes!("../demo/demo-books.jpg"),
];

/// One photo for each kind that is not a shop bill.
const KIND_JPG: [&[u8]; 6] = [
    include_bytes!("../demo/demo-upi.jpg"),
    include_bytes!("../demo/demo-salary.jpg"),
    include_bytes!("../demo/demo-train.jpg"),
    include_bytes!("../demo/demo-movie.jpg"),
    include_bytes!("../demo/demo-petrol.jpg"),
    include_bytes!("../demo/demo-poster.jpg"),
];

/// How far back the demo goes.
const DAYS: i64 = 395;

/// Fill a new, seeded vault with demo data ending on `today`.
pub fn fill(v: &mut crate::vault::Vault, today: Date) -> crate::Result<()> {
    let photos = [
        crate::bill::put_photo(&v.blobs, CAFE_JPG, "image/jpeg")?,
        crate::bill::put_photo(&v.blobs, GROCER_JPG, "image/jpeg")?,
        crate::bill::put_photo(&v.blobs, DINNER_JPG, "image/jpeg")?,
    ];
    let more_photos = MORE_JPG
        .iter()
        .map(|b| crate::bill::put_photo(&v.blobs, b, "image/jpeg"))
        .collect::<crate::Result<Vec<_>>>()?;
    let kind_photos = KIND_JPG
        .iter()
        .map(|b| crate::bill::put_photo(&v.blobs, b, "image/jpeg"))
        .collect::<crate::Result<Vec<_>>>()?;
    let mut f = Filler {
        db: &mut v.main,
        n: 0,
        card: String::new(),
    };
    let day = |n: i64| today.add_days(-n).unwrap_or(today);
    // Over a year, as a real user has: a strip of many months must fit on a phone.
    // 300 days more is a whole number of rounds of the shops below, so the last months stay the same.
    let start = day(DAYS);
    let bank = Filler::id(&f.run(
        "account.create",
        json!({"name": "SBI savings", "kind": "savings", "last4": "4321", "institution": "SBI",
               "opening": "84,500", "opening_date": start.to_string(), "min_balance": "10,000"}),
    )?);
    let card = Filler::id(&f.run(
        "account.create",
        json!({"name": "HDFC Platinum", "kind": "credit_card", "last4": "9876", "opening": "0", "institution": "HDFC",
               "opening_date": start.to_string(),
               "card": {"limit": "1.5l", "statement_day": 15, "due_day": 5}}),
    )?);

    f.run("account.update", json!({"id": card, "network": "rupay"}))?;
    f.card = card.clone();

    let rainy = Filler::id(&f.run(
        "account.create",
        json!({"name": "ICICI emergency fund", "kind": "savings", "purpose": "emergency", "last4": "5555", "institution": "ICICI",
               "opening": "1,20,000", "opening_date": start.to_string()}),
    )?);

    // A small fixed list of shops, picked in turn: the same demo every start.
    let food = [
        ("UPI/Swiggy/order", 412, "food_out.delivery"),
        ("UPI/Chai Point", 120, "food_out.restaurants"),
        ("UPI/Udupi Grand/lunch", 260, "food_out.lunch"),
        ("UPI/Zomato/order", 538, "food_out.delivery"),
        ("UPI/Third Wave Coffee", 340, "food_out.restaurants"),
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
    let mut n = DAYS;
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
                Some("subscriptions.apps"),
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
    f.pay(&bank, day(0), true, 780, "UPI/9876543210@ybl", None, "upi")?;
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

    // A part of the card's bill, paid through an app: the note says what it was.
    let part = f.pay(
        &bank,
        day(1),
        true,
        3_000,
        "UPI/Amazon Pay/bill",
        None,
        "upi",
    )?;
    f.run("txn.note", json!({"id": part, "note": "HDFC card bill"}))?;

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

    // Late-night snacks, three nights.
    for k in [30, 16, 6] {
        f.pay(
            &bank,
            day(k),
            true,
            180,
            "UPI/Midnight Maggi",
            Some("food_out.restaurants"),
            "upi",
        )?;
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
    // Groceries, with their bill.
    let grocer = f.pay(
        &bank,
        day(4),
        true,
        2_095,
        "UPI/Fresh Mart",
        Some("groceries.provisions"),
        "upi",
    )?;
    let cafe = f.pay(
        &bank,
        day(0),
        true,
        340,
        "UPI/Third Wave Coffee/Indiranagar",
        Some("food_out.restaurants"),
        "upi",
    )?;
    f.run(
        "txn.note",
        json!({"id": cafe, "note": "Coffee with Asha after work"}),
    )?;

    // Bill photos, already read, each linked to its payment.
    let bills = [
        (
            &photos[0],
            &cafe,
            "Third Wave Coffee",
            day(0),
            340.0,
            16.19,
            json!([["Cappuccino", 220.0], ["Banana bread", 120.0]]),
            ("Food Out", "Others"),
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
            ("Groceries", "Provisions"),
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
            ("Food Out", "Dinner"),
        ),
    ];
    for (blob, txn, shop, d, total, tax, items, (cat, sub)) in bills {
        let b = Filler::id(&f.run(
            "bill.add",
            json!({"blob_id": blob, "mime": "image/jpeg", "txn_id": txn}),
        )?);
        f.read_bill(&b, shop, d, total, tax, &items, cat, sub)?;
        // The detergent is filed as household. Nobody shares this one: the public
        // demo's guide shows how to split it.
        if txn == &grocer {
            let household = f.cat("groceries.household");
            let dairy = f.cat("groceries.dairy");
            f.run(
                "bill.assign",
                json!({"id": b, "items": [
                    {"line": 5, "category_id": household},
                    {"line": 7, "category_id": dairy}]}),
            )?;
        }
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

    more(&mut f, &more_photos, today, &bank, &card)?;
    kinds(&mut f, &kind_photos, today, &bank, &card)?;

    // Each series follows its payee, so its payments are seen whatever the
    // series is called.
    for (name, rupees, cadence, start_on, key, text) in [
        (
            "Rent",
            18_000,
            "monthly",
            3,
            "housing.rent",
            bank_text(true, "UPI/Landlord Rao/rent"),
        ),
        (
            "Netflix",
            649,
            "monthly",
            7,
            "subscriptions.apps",
            "NETFLIX.COM".to_string(),
        ),
        (
            "Jio recharge",
            299,
            "monthly",
            12,
            "bills.mobile",
            bank_text(true, "UPI/Jio prepaid recharge"),
        ),
        (
            "Claude Pro",
            1_950,
            "monthly",
            12,
            "subscriptions.ai",
            "CLAUDE.AI SUBSCRIPTION".to_string(),
        ),
    ] {
        let first = Date::new(start.year(), start.month(), start_on).unwrap_or(start);
        let mut a = json!({"name": name, "amount_minor": -rupees * 100, "cadence": cadence,
                           "start_on": first.to_string()});
        if let Some(c) = f.cat(key) {
            a["category_id"] = json!(c);
        }
        if let Some(p) = f.payee_of(&text) {
            a["payee_id"] = json!(p);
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
    for (d, rupees, text, key, note, why) in [
        (
            3,
            340,
            "UPI/Rapido Bike/ride",
            "transport.cab",
            "",
            "Rapido is a bike taxi app.",
        ),
        (
            4,
            1_290,
            "UPI/Cult Fit/monthly",
            "fitness.gym",
            "",
            "Cult Fit is a gym, paid every month.",
        ),
        (
            6,
            260,
            "POS/Third Wave Coffee",
            "food_out.restaurants",
            "",
            "A coffee shop, paid by card.",
        ),
        // A rule files this one; the note says otherwise, so the guess asks.
        (
            5,
            640,
            "UPI/Swiggy Instamart/order",
            "transport.cab",
            "Parcel to Kochi, sent by Swiggy Genie",
            "Your note says a parcel was sent, not food.",
        ),
    ] {
        let id = f.pay(&bank, day(d), true, rupees, text, None, "upi")?;
        if !note.is_empty() {
            f.run("txn.note", json!({"id": id, "note": note}))?;
        }
        // The note the model read: the owner's own, else the UPI remark.
        let seen = match (note, text.strip_prefix("UPI/")) {
            ("", Some(upi)) => upi.rsplit('/').next().unwrap_or(""),
            _ => note,
        };
        f.db.execute(
            "INSERT OR REPLACE INTO category_guess (txn_id, category_id, model, reason, note_seen, over, created_at) \
             SELECT ?1, coalesce((SELECT id FROM category WHERE key = ?2), \
              (SELECT id FROM category WHERE key = substr(?2, 1, instr(?2, '.') - 1))), 'gemma4:e2b', ?3, ?4, \
              (SELECT category_id || ':' || cat_source FROM d_txn WHERE txn_id = ?1 AND line_no = 0 AND category_id IS NOT NULL), \
              strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
             WHERE coalesce((SELECT id FROM category WHERE key = ?2), \
              (SELECT id FROM category WHERE key = substr(?2, 1, instr(?2, '.') - 1))) IS NOT NULL",
            rusqlite::params![id, key, why, seen],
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
        json!({"key": "split.groups", "value": [
            {"name": "Flatmates", "members": ["Asha", "Rohan"]},
            {"name": "Office lunch", "members": ["Karan", "Meera", "Asha"]}
        ]}),
    )?;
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
    crate::card::demo_page(f.db, &card, today, closes, due)?;
    Ok(())
}

/// Photos that are not a shop bill: a UPI screen, a salary slip, a train and a
/// movie ticket, and three petrol dashboards. Each finds its own payment.
fn kinds(
    f: &mut Filler,
    photos: &[String],
    today: Date,
    bank: &str,
    card: &str,
) -> crate::Result<()> {
    let day = |n: i64| today.add_days(-n).unwrap_or(today);
    f.pay(
        bank,
        day(2),
        true,
        240,
        "UPI/Demo Poultry/1kg chicken",
        Some("groceries.provisions"),
        "upi",
    )?;
    f.pay(
        card,
        day(1),
        true,
        748,
        "UPI/Galaxy Cinemas/tickets",
        Some("entertainment.movies"),
        "card_online",
    )?;
    let add = |f: &mut Filler, photo: &str, mut read: Value| -> crate::Result<String> {
        let id = Filler::id(&f.run("bill.add", json!({"blob_id": photo, "mime": "image/jpeg"}))?);
        read["id"] = json!(id);
        f.run("bill.read", read)?;
        Ok(id)
    };
    add(
        f,
        &photos[0],
        json!({"merchant": "Demo Poultry", "date": day(2).to_string(), "total": 240.0, "details": {
            "kind": "upi", "time": "19:05", "items": [{"description": "1kg chicken", "amount": 240.0}],
            "upi": {"payee": "Demo Poultry", "vpa": "demo@ybl", "ref": "412345678901", "amount": 24_000,
                    "date": day(2).to_string(), "time": "19:05", "app": "DemoPay", "status": "Completed",
                    "remark": "1kg chicken", "remark_is": "item"}}}),
    )?;
    let ticket = add(
        f,
        &photos[3],
        json!({"merchant": "Galaxy Cinemas", "date": day(1).to_string(), "total": 748.0, "tax_total": 16.48, "details": {
            "kind": "movie", "items": [{"description": "Ticket", "qty": 2, "rate": 320.0, "amount": 640.0}],
            "fees": [{"label": "Booking fee", "amount": 91.52}], "taxes": [{"rate": 18, "cgst": 8.24, "sgst": 8.24}],
            "ticket": {"type": "movie", "film": "The Paper Lighthouse", "rating": "UA", "date": day(1).to_string(),
                       "time": "19:15", "screen": "Audi 3", "seats": "G7, G8", "tickets": 2, "format": "2D",
                       "language": "English", "booking_id": "DEMO4821"}}}),
    )?;
    f.run(
        "bill.item_photos",
        json!({"id": ticket, "photos": [{"line": 0, "poster": true, "blob_id": &photos[5]}]}),
    )?;
    add(
        f,
        &photos[2],
        json!({"merchant": "Indian Railways", "date": day(52).to_string(), "total": 1840.0, "details": {
            "kind": "train",
            "ticket": {"type": "train", "from": "Bengaluru", "to": "Mysuru", "date": day(44).to_string(), "time": "06:00",
                       "booked_on": day(52).to_string(), "class": "AC Chair Car", "train_no": "12007",
                       "train_name": "Shatabdi", "pnr": "4001112223", "coach": "C4", "seats": "21, 22, 23",
                       "adults": 3, "km": 138, "fare": 184_000}}}),
    )?;
    // The last salary that came in.
    let pay: Option<String> =
        f.db.query_row(
            "SELECT booked_on FROM txn WHERE text LIKE '%/SALARY' ORDER BY booked_on DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    if let Some(on) = pay.as_deref().and_then(Date::parse) {
        let month = on.add_days(-1).unwrap_or(on).to_string();
        add(
            f,
            &photos[1],
            json!({"merchant": "Acme Software", "date": on.to_string(), "details": {"kind": "salary", "salary": {
                "employee": "Demo Person", "employer": "Acme Software", "month": &month[..7], "pay_date": on.to_string(),
                "earnings": [{"label": "Basic", "amount": 4_000_000}, {"label": "House rent allowance", "amount": 2_000_000},
                             {"label": "Special allowance", "amount": 1_950_000}],
                "deductions": [{"label": "Provident fund", "amount": 480_000}, {"label": "Professional tax", "amount": 20_000},
                               {"label": "Income tax", "amount": 250_000}],
                "gross": 7_950_000, "total_deductions": 750_000, "net": 7_200_000, "days_paid": 30}}}),
        )?;
    }
    // Two vehicles; the scooter's four fills, each with the pump's slip. Other petrol has no vehicle yet.
    let scooter = Filler::id(&f.run(
        "vehicle.add",
        json!({"name": "Scooter", "kind": "scooter", "model": "Honda Activa", "fuel": "petrol", "tank_ml": 5_300}),
    )?);
    f.run(
        "vehicle.add",
        json!({"name": "Car", "kind": "car", "model": "Maruti Suzuki Swift", "fuel": "petrol", "tank_ml": 37_000}),
    )?;
    for (n, trip, sure, bars) in [
        (47, 3_905, true, 2),
        (33, 4_480, true, 1),
        (19, 9_120, true, 4),
        (4, 1_177, true, 4),
    ] {
        let on = day(n).to_string();
        let fill = f.pay(
            card,
            day(n),
            true,
            // The card takes 1% more than the pump's slip says.
            if n >= 33 { 300 } else { 303 },
            "UPI/HP petrol pump",
            Some("transport.fuel"),
            "card_online",
        )?;
        f.run(
            "vehicle.tag",
            json!({"txn_ids": [fill], "vehicle_id": scooter}),
        )?;
        add(
            f,
            &photos[4],
            json!({"date": on, "details": {"kind": "petrol", "time": "09:42", "trip": {
                "time": "09:42", "trip_tenths": trip, "trip_sure": sure, "fuel_bars": bars, "fuel_max": 5}}}),
        )?;
        add(
            f,
            &photos[4],
            json!({"merchant": "Hilltop Fuels", "date": on, "total": 300.0, "details": {"kind": "bill", "time": "09:44",
                "payment_method": "Card", "invoice_no": "000123", "fuel": {"pump": "6", "nozzle": "11"},
                "items": [{"description": "Petrol", "qty": 2.985, "unit": "L", "rate": 100.5, "amount": 300.0}]}}),
        )?;
    }
    // The 1% of one fill came back; the newest one still waits for it.
    f.pay(
        card,
        day(9),
        false,
        3,
        "PETRO SURCHARGE WAIVER",
        None,
        "card_online",
    )?;
    f.run("refund.scan", json!({}))?;
    Ok(())
}

/// More of the demo: two trips (one past, one coming), more splits and more
/// bill photos, so the trips, split and bills screens all have plenty to show.
fn more(
    f: &mut Filler,
    more_photos: &[String],
    today: Date,
    bank: &str,
    card: &str,
) -> crate::Result<()> {
    let day = |n: i64| today.add_days(-n).unwrap_or(today);
    let share = |name: &str, rupees: i64| json!({"name": name, "amount_minor": rupees * 100});

    // A weekend in Coorg, six weeks back, with a budget.
    let coorg = Filler::id(&f.run(
        "trip.add",
        json!({"name": "Coorg weekend", "place": "Coorg", "start_on": day(44).to_string(),
               "end_on": day(42).to_string(), "budget_minor": 1_500_000,
               "note": "With Asha and Rohan"}),
    )?);
    // Train tickets booked before the trip: counted in by hand.
    let train = f.pay(
        bank,
        day(52),
        true,
        1_840,
        "IRCTC/Train tickets SBC-MYS",
        Some("travel.tickets"),
        "card_online",
    )?;
    f.run(
        "trip.member",
        json!({"trip_id": coorg, "txn_id": train, "mode": "add"}),
    )?;
    let stay = f.pay(
        bank,
        day(44),
        true,
        6_300,
        "UPI/Misty Hills Homestay/2 nights",
        Some("travel.stay"),
        "upi",
    )?;
    f.run(
        "split.set",
        json!({"txn_id": stay, "shares": [share("Asha", 2_100), share("Rohan", 2_100)]}),
    )?;
    let lunch = f.pay(
        bank,
        day(43),
        true,
        1_260,
        "UPI/Raintree Restaurant/lunch",
        Some("travel.food"),
        "upi",
    )?;
    let jeep = f.pay(
        bank,
        day(43),
        true,
        1_800,
        "UPI/Abbey Falls jeep ride",
        Some("travel.local"),
        "upi",
    )?;
    f.run(
        "split.set",
        json!({"txn_id": jeep, "shares": [share("Asha", 600), share("Rohan", 600)]}),
    )?;
    f.pay(
        card,
        day(42),
        true,
        950,
        "POS/Coorg Coffee Estate shop",
        Some("travel.shopping"),
        "card_pos",
    )?;
    // Asha paid back her part of the stay and the jeep.
    let asha_back = f.pay(bank, day(40), false, 2_700, "UPI/Asha K/coorg", None, "upi")?;
    for t in [&stay, &jeep] {
        if let Some(s) = f.share(t, "Asha") {
            f.run("split.settle", json!({"id": s, "txn_id": asha_back}))?;
        }
    }

    // Goa with friends, in three weeks: flights already booked.
    let goa = Filler::id(&f.run(
        "trip.add",
        json!({"name": "Goa with friends", "place": "Goa", "start_on": day(-17).to_string(),
               "end_on": day(-21).to_string(), "budget_minor": 3_000_000}),
    )?);
    let flights = f.pay(
        card,
        day(5),
        true,
        8_460,
        "MAKEMYTRIP/Flights BLR-GOI return",
        Some("travel.tickets"),
        "card_online",
    )?;
    f.run(
        "trip.member",
        json!({"trip_id": goa, "txn_id": flights, "mode": "add"}),
    )?;
    f.run(
        "split.set",
        json!({"txn_id": flights, "shares": [share("Karan", 4_230)]}),
    )?;

    // Everyday splits: a film, a cab, the flat's internet.
    let movie = f.pay(
        card,
        day(11),
        true,
        1_140,
        "BOOKMYSHOW/Movie tickets",
        Some("entertainment.movies"),
        "card_online",
    )?;
    f.run(
        "split.set",
        json!({"txn_id": movie, "shares": [share("Asha", 380), share("Karan", 380)]}),
    )?;
    let cab = f.pay(
        card,
        day(1),
        true,
        860,
        "UPI/Uber/airport drop",
        Some("transport.cab"),
        "card_online",
    )?;
    f.run(
        "split.set",
        json!({"txn_id": cab, "shares": [share("Rohan", 430)]}),
    )?;
    let wifi = f.pay(
        bank,
        day(8),
        true,
        1_180,
        "ACT FIBERNET/broadband",
        Some("bills.internet"),
        "nach",
    )?;
    f.run(
        "split.set",
        json!({"txn_id": wifi, "shares": [share("Karan", 590)]}),
    )?;
    let karan_back = f.pay(
        bank,
        day(6),
        false,
        590,
        "UPI/Karan S/wifi share",
        None,
        "upi",
    )?;
    if let Some(s) = f.share(&wifi, "Karan") {
        f.run("split.settle", json!({"id": s, "txn_id": karan_back}))?;
    }

    // More bill photos, read and linked to their payments.
    let basket = f.pay(
        bank,
        day(13),
        true,
        1_756,
        "UPI/Nature's Basket",
        Some("groceries.provisions"),
        "upi",
    )?;
    let pharmacy = f.pay(
        bank,
        day(19),
        true,
        642,
        "UPI/Apollo Pharmacy",
        Some("health.medicine"),
        "upi",
    )?;
    let bills = [
        (
            &more_photos[0],
            &basket,
            "Nature's Basket",
            day(13),
            1756.0,
            38.20,
            json!([
                ["Greek yoghurt", 145.0],
                ["Sourdough bread", 210.0],
                ["Avocados x2", 238.0],
                ["Olive oil 500ml", 549.0],
                ["Cherry tomatoes", 99.0],
                ["Dish wash gel", 245.0],
                ["Toor dal 1kg", 175.0],
                ["Paneer 200g", 95.0]
            ]),
            ("Groceries", "Provisions"),
        ),
        (
            &more_photos[1],
            &lunch,
            "Raintree Restaurant",
            day(43),
            1260.0,
            60.0,
            json!([
                ["Pandi curry", 420.0],
                ["Akki roti x4", 240.0],
                ["Bamboo shoot curry", 300.0],
                ["Coorg coffee x3", 300.0]
            ]),
            ("Travel", "Travel Food"),
        ),
        (
            &more_photos[2],
            &pharmacy,
            "Apollo Pharmacy",
            day(19),
            642.0,
            30.57,
            json!([
                ["Paracetamol 650", 32.0],
                ["Vitamin D3", 310.0],
                ["Cough syrup", 125.0],
                ["Band-aid pack", 175.0]
            ]),
            ("Health", "Medicine"),
        ),
        (
            &more_photos[3],
            &stay,
            "Misty Hills Homestay",
            day(44),
            6300.0,
            300.0,
            json!([
                ["Room, 2 nights", 5000.0],
                ["Breakfast x6", 900.0],
                ["Bonfire", 400.0]
            ]),
            ("Travel", "Stay"),
        ),
    ];
    for (blob, txn, shop, d, total, tax, items, (cat, sub)) in bills {
        let b = Filler::id(&f.run(
            "bill.add",
            json!({"blob_id": blob, "mime": "image/jpeg", "txn_id": txn}),
        )?);
        f.read_bill(&b, shop, d, total, tax, &items, cat, sub)?;
        // Split by item with a flatmate: most of it shared, the olive oil only his.
        if txn == &basket {
            let shared = |line: i64| json!({"line": line, "people": ["Karan"]});
            f.run(
                "bill.assign",
                json!({"id": b, "items": [shared(0), shared(1), shared(2),
                    {"line": 3, "people": ["Karan"], "me": false}, shared(4), shared(6), shared(7)]}),
            )?;
        }
    }
    // A bill paid in cash: filed, so it waits for no payment.
    let chai = Filler::id(&f.run(
        "bill.add",
        json!({"blob_id": more_photos[4], "mime": "image/jpeg"}),
    )?);
    f.read_bill(
        &chai,
        "Corner chai stall",
        day(2),
        90.0,
        0.0,
        &json!([["Masala chai x2", 40.0], ["Samosa x2", 50.0]]),
        "Food Out",
        "Others",
    )?;
    f.run("bill.file", json!({"id": chai, "as": "cash"}))?;
    // A bill read but with no payment found yet: it waits in "to link".
    let books = Filler::id(&f.run(
        "bill.add",
        json!({"blob_id": more_photos[5], "mime": "image/jpeg"}),
    )?);
    f.read_bill(
        &books,
        "Crossword Bookstore",
        day(6),
        799.0,
        38.05,
        &json!([["Paperback novel", 499.0], ["Notebook", 300.0]]),
        "Shopping",
        "Books",
    )?;

    // Shops learnt from the payments, so merchants can be renamed and merged.
    f.run("payee.scan", json!({}))?;
    Ok(())
}
