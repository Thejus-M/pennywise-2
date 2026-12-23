"""Carry your category pick onto your own part of split payments.

    uv run --no-project python split_picks.py --user admin            # list only
    uv run --no-project python split_picks.py --user admin --apply

Lists split payments where you picked a category for the payment but your part
still has another one (the bill's). --apply picks the same category again:
the server now sets your part too. One command per payment, each can be undone.
"""
from __future__ import annotations

import argparse

import common


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--server", default="http://192.168.29.144:8640")
    ap.add_argument("--user", required=True)
    ap.add_argument("--apply", action="store_true")
    a = ap.parse_args()
    api = common.Api(a.server)
    api.login(a.user)
    rows = api.call("GET", "/api/v1/views/split_picks")["payments"]
    for r in rows:
        print(f"{r['day']} {r['amount_minor'] / 100:>10,.2f} {r['text'][:36]:36} you picked '{r['picked']}', your part has '{r['part']}'")
    print(f"\n{len(rows)} payments.")
    if a.apply:
        for r in rows:
            api.call("POST", "/api/v1/commands", {"cmd_id": "sp-" + r["id"][-12:] + common.secrets.token_hex(3),
                     "name": "txn.categorise", "args": {"id": r["id"], "category_id": r["category_id"]}})
        print(f"set {len(rows)}.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
