"""Add payee rules for the payments that are still "Other categories" (Uncategorized).

    cd tools/import
    uv run --no-project python uncategorised_rules.py --user admin            # dry run: hits per rule
    uv run --no-project python uncategorised_rules.py --user admin --apply    # add the rules

The old app also had no category for these payments, so this is new: the table below is a
first guess from the payee names, to review. Each rule is a normal rule of the user (Settings,
Rules): change or remove any of them there; every add has history and undo. A rule never
changes a category the user picked on a payment. Running it again adds nothing twice (a rule
with the same name is skipped).
"""
from __future__ import annotations

import argparse
import secrets

import common

# (rule name, words in the bank text or payee (any), parent key, sub key)
RULES = [
    ("Margin Free Hypermarket", ["MARGIN FREE", "MARGIN REE", "MARGINFREE"], "groceries", "provisions"),
    ("Lulu Hypermarket", ["LULU INT", "LULU HYPER"], "groceries", "provisions"),
    ("Smart Point", ["SMART PO"], "groceries", "provisions"),
    ("Hillsideil Fuels", ["HILLSIDEIL", "HILLSIDE IL"], "transport", "fuel"),
    ("GoKhana / Lunco", ["GOKHANA", "LUNCO"], "food_out", "restaurants"),
    ("Restaurants", ["ZAM ZAM", "MADEUP MANDI", "BARBECUE", "MADEUPBAI", "SUNRISEX FOOD",
                     "MADEUP CUPS", "ORCHARD FOODS", "NOODLE HOUSE"], "food_out", "restaurants"),
    ("Jio prepaid", ["JIO PREP"], "bills", "mobile"),
    ("Indian Railways", ["INDIAN RAILWAYS", "IRCTC"], "travel", "tickets"),
    ("Movies", ["PVR INOX", "BIGTREE", "BOOK MY SHOW", "BOOKMYSHOW"], "entertainment", "movies"),
    ("Stayyard stay", ["STAYYARD"], "travel", "stay"),
    ("Dentist", ["MADEUP TEETH DENTAL"], "health", "doctor"),
    ("Google Play", ["GOOGLE PLAY"], "subscriptions", "apps"),
    ("Fuel surcharge", ["FUEL SURCHARGE"], "fees", "fuel_surcharge"),
    ("GST on card fees", ["IGST-CI", "IGST-RATE", "IGST CI", "IGST RATE"], "fees", "gst"),
    ("Card interest", ["INTEREST AMOUNT", "OFFUS EMI INT"], "loan_cost", "interest"),
]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    common.add_args(ap)
    a = ap.parse_args()
    api = common.Api(a.server)
    api.login(a.user)
    cats = api.call("GET", "/api/v1/views/categories")["categories"]
    top = {c["key"]: c for c in cats if not c.get("parent_id")}
    sub = {c["key"]: c for c in cats if c.get("parent_id")}
    have = {r["name"] for r in api.call("GET", "/api/v1/views/rules")["rules"]}
    added = total = 0
    for name, words, p, s in RULES:
        parent = top.get(p)
        child = sub.get(f"{p}.{s}")
        if not child:
            print(f"  {name}: no category {p}.{s}, skipped")
            continue
        rule = {"cond": {"direction": "out", "text_contains": words},
                "act": {"category_id": child["id"]}}
        pv = api.call("POST", "/api/v1/views/rules/preview", rule)
        hits = pv["matches"] - pv["protected"]
        total += hits
        tag = "exists" if name in have else ("no match" if not pv["matches"] else "")
        print(f"  {name:28} {parent['name']} > {child['name']:18} {pv['matches']:4} payments, "
              f"{pv['protected']} kept {tag}")
        if a.apply and not tag:
            api.call("POST", "/api/v1/commands", {
                "cmd_id": "rules-" + secrets.token_hex(8), "name": "rule.add",
                "args": {"name": name, "from_now": False, **rule}})
            added += 1
    print(f"{'Added ' + str(added) + ' rules' if a.apply else 'Dry run'}: {total} payments get a category.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
