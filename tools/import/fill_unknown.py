"""Give a category to every payment that is still "Uncategorized > Unknown".

    cd tools/import
    uv run --no-project python fill_unknown.py --user admin            # dry run: counts
    uv run --no-project python fill_unknown.py --user admin --apply    # write

Order of choice for each payment:
  1. a guess from the words in the bank text (the table GUESS below),
  2. a credit card payment with no guess: Uncategorized > Miscellaneous,
  3. any other bank account with no guess: Friend Settlement > Settle.
Transfers, split payments and payments that already have a real category are never touched.
One `txn.categorise_many` command for each category, so one undo puts each group back.
The guesses are a first pass to review; change any payment in the app (the change is a
user pick and stays).
"""
from __future__ import annotations

import argparse
import re
import secrets
from collections import Counter, defaultdict

import common

# (words in the bank text, any of them; category key)
GUESS = [
    (["MARGIN FREE", "MARGIN REE", "MARGINFREE", "LULU", "SMART PO", "SUPERMARKET", "HYPERMARKET",
      "SUPER MARKET", "GROCER", "PROVISION", "BIGBASKET", "BLINKIT", "ZEPTO", "DMART", "INSTAMART",
      "MILMA", "VEGETABLE", "FRUITS"], "groceries.provisions"),
    (["HILLSIDEIL", "HILLSIDE IL", "FUELS", "PETROL", "HPCL", "BPCL", "IOCL", "INDIANOIL", "INDIAN OIL",
      "BHARAT PETROLEUM", "FUEL STATION"], "transport.fuel"),
    (["SWIGGY", "ZOMATO", "DOMINOS", "PIZZA", "KFC", "MCDONALD", "BURGER"], "food_out.delivery"),
    (["GOKHANA", "LUNCO", "RESTAURANT", "HOTEL", "CAFE", "COFFEE", "BAKERY", "BIRIYANI", "BIRYANI", "DOSA",
      "ZAM ZAM", "MANDI", "BARBECUE", "MADEUPBAI", "FOOD", "KITCHEN", "TEA STALL", "JUICE", "ICE CREAM",
      "MADEUP CUPS", "CATERING", "CATRING", "CANTEEN", "MESS"], "food_out.restaurants"),
    (["JIO PREP", "JIO RECHARGE", "AIRTEL", "VODAFONE", "VI PREPAID", "BSNL", "RECHARGE"], "bills.mobile"),
    (["KSEB", "ELECTRICITY"], "bills.electricity"),
    (["BROADBAND", "ACT FIBERNET", "FIBERNET", "WIFI"], "bills.internet"),
    (["IRCTC", "INDIAN RAILWAYS", "RAILWAY"], "travel.tickets"),
    (["UBER", "OLA ", "RAPIDO", "AUTO RICKSHAW"], "transport.cab"),
    (["FASTAG", "TOLL"], "transport.tolls"),
    (["PARKING"], "transport.parking"),
    (["PVR", "INOX", "BIGTREE", "BOOK MY SHOW", "BOOKMYSHOW", "CINEMA", "THEATRE", "MULTIPLEX"],
     "entertainment.movies"),
    (["STAYYARD", "RESORT", "HOMESTAY", "STAY", "LODGE", "OYO"], "travel.stay"),
    (["PHARMACY", "MEDICAL", "MEDICINE", "APOLLO", "MEDPLUS", "NETMEDS", "PHARMEASY"], "health.medicine"),
    (["HOSPITAL", "CLINIC", "DENTAL", "DOCTOR", "LAB", "DIAGNOSTIC"], "health.doctor"),
    (["GOOGLE PLAY", "APPLE.COM", "NETFLIX", "SPOTIFY", "YOUTUBE", "PRIME VIDEO", "HOTSTAR", "ANTHROPIC",
      "OPENAI", "CLAUDE"], "subscriptions.apps"),
    (["AMAZON", "FLIPKART", "MYNTRA", "MEESHO", "AJIO", "RELIANCE RETAIL", "TRENDS", "SOULED", "DECATHLON"],
     "shopping.other"),
    (["HELMET", "TYRE", "TYRES", "TY RE", "AUTOMOBILE", "MOTORS", "BIKE", "SERVICE CENTRE"], "vehicle.servicing"),
    (["FUEL SURCHARGE"], "fees.fuel_surcharge"),
    (["IGST", "GST "], "fees.gst"),
    (["INTEREST AMOUNT", "OFFUS EMI INT"], "loan_cost.interest"),
    (["SALON", "BARBER", "HAIR", "BEAUTY", "SPA"], "personal.salon"),
]
ANY = [(re.compile(r"\b" + re.escape(w.strip()) + (r"\b" if w[-1].isalnum() else ""), re.I), key)
       for words, key in GUESS for w in words]


def guess(text: str) -> str | None:
    for rx, key in ANY:
        if rx.search(text):
            return key
    return None


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    common.add_args(ap)
    a = ap.parse_args()
    api = common.Api(a.server)
    api.login(a.user)
    cats = api.call("GET", "/api/v1/views/categories")["categories"]
    by_key = {c["key"]: c for c in cats}
    unknown = {by_key[k]["id"] for k in ("misc", "misc.unknown") if k in by_key}
    misc, settle = by_key["misc.miscellaneous"], by_key["people.settlement"]
    kind = {x["id"]: x["kind"] for x in api.call("GET", "/api/v1/views/accounts")["accounts"]}
    rows, seen = [], set()
    for y in range(2024, 2027):
        for m in range(1, 13):
            r = api.call("GET", f"/api/v1/views/txns?month={y}-{m:02d}&limit=1000")
            for t in r.get("txns") or []:
                if t["id"] not in seen:
                    seen.add(t["id"])
                    rows.append(t)
    todo = defaultdict(list)
    shown = Counter()
    for t in rows:
        if t.get("transfer") or t.get("split_lines") or t.get("status") == "void":
            continue
        cid = t.get("category_id")
        if cid is not None and cid not in unknown:
            continue
        text = f"{t.get('payee') or ''} {t['text']}"
        g = guess(text)
        if g and g in by_key:
            cat, how = by_key[g], "guess"
        elif kind.get(t["account_id"]) == "credit_card":
            cat, how = misc, "card"
        else:
            cat, how = settle, "bank"
        todo[cat["id"]].append(t["id"])
        shown[(how, cat["key"])] += 1
    print(f"{sum(len(v) for v in todo.values())} payments with no real category")
    for (how, key), n in sorted(shown.items(), key=lambda kv: (kv[0][0], -kv[1])):
        print(f"  {how:5} {key:28} {n}")
    if not a.apply:
        print("Dry run. Run again with --apply to write.")
        return 0
    for cid, ids in todo.items():
        for i in range(0, len(ids), 400):
            api.call("POST", "/api/v1/commands", {
                "cmd_id": "unk-" + secrets.token_hex(8), "name": "txn.categorise_many",
                "args": {"ids": ids[i:i + 400], "category_id": cid}})
    print("Done.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
