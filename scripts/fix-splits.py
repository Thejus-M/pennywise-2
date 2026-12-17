#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# ///
"""Check every split of Pennywise 1 against Pennywise 2, and bring back who had
which item where that is missing.

Earlier imports brought the amounts of a split but not its items, so a bill
showed every item as yours. This adds the items. It never changes an amount, a
category or who paid back: a split whose amounts differ is only listed.
Pennywise 1 is only read. Payments are found through their bills.

  scripts/fix-splits.py             # dry run: shows the list
  scripts/fix-splits.py --apply     # writes

It asks for the Pennywise 2 user and password. Running it again is safe.
"""

from __future__ import annotations

import argparse
import json
import os
import sqlite3
import sys
import urllib.error
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools/import"))
import common  # noqa: E402

STATE_DIR = Path(os.environ.get("PW_IMPORT_STATE", Path.home() / ".local/state/pennywise-2"))

GROUPS = {
    "ok": "correct",
    "items": "amounts correct, items missing",
    "differ": "different from Pennywise 1 (nothing changed, please check)",
    "unsplit": "not split in Pennywise 2 (nothing changed)",
    "waiting": "the bill waits for its payment",
    "absent": "not found in Pennywise 2 (no bill there to find it by)",
}


def old_splits(conn: sqlite3.Connection) -> list[dict]:
    """Splits on payments, and splits on bills that have no payment."""
    out = []
    for s in conn.execute(
            "SELECT s.transaction_id id, s.detail, t.date, t.amount_paise, t.merchant, l.receipt_id, r.merchant shop "
            "FROM txn_splits s JOIN transactions t ON t.id = s.transaction_id "
            "LEFT JOIN receipt_links l ON l.transaction_id = t.id AND l.state = 'linked' "
            "LEFT JOIN receipts r ON r.id = l.receipt_id GROUP BY s.transaction_id ORDER BY t.date"):
        people = conn.execute("SELECT person, share_paise, settled FROM split_people WHERE transaction_id = ?",
                              (s["id"],)).fetchall()
        out.append(entry(conn, s["receipt_id"], s["date"], s["amount_paise"], s["shop"] or s["merchant"], s["detail"],
                         {p["person"]: p["share_paise"] for p in people},
                         {p["person"] for p in people if p["settled"]}))
    for s in conn.execute(
            "SELECT s.receipt_id, s.detail, s.people, r.date, r.total_paise, r.merchant FROM receipt_splits s "
            "JOIN receipts r ON r.id = s.receipt_id ORDER BY r.date"):
        out.append(entry(conn, s["receipt_id"], s["date"], s["total_paise"], s["merchant"], s["detail"],
                         {p["person"]: p["share_paise"] for p in json.loads(s["people"]) if p["share_paise"] > 0},
                         set()))
    return [e for e in out if e["shares"]]


def entry(conn, rid, date, paise, name, detail, shares, paid_back) -> dict:
    return {"receipt": rid, "shares": shares, "paid_back": paid_back,
            "label": f"{date}  {abs(paise or 0) / 100:>10,.2f}  {name or '(no name)'}",
            "detail": common.split_detail(detail, common.line_nos(conn, rid))}


def judge(want: dict, split: dict | None, bill: dict) -> tuple[str, str]:
    """(group, what is different)"""
    if split is None:
        return "unsplit", ""
    old = {n.strip().lower(): v for n, v in want["shares"].items()}
    new = {s["name"].strip().lower(): s["amount_minor"] for s in split["shares"]}
    if old != new:
        show = {n.strip().lower(): n for n in [*want["shares"], *(s["name"] for s in split["shares"])]}
        rs = lambda v: "nothing" if v is None else f"{v / 100:,.2f}"  # noqa: E731
        return "differ", "; ".join(f"{show[n]}: {rs(old.get(n))} in the old app, {rs(new.get(n))} now"
                                   for n in show if old.get(n) != new.get(n))
    unpaid = {n.strip().lower() for n in want["paid_back"]} - {
        s["name"].strip().lower() for s in split["shares"] if s["settled_at"]}
    if unpaid:
        return "differ", "paid back in the old app, not marked here: " + ", ".join(
            n for n in want["shares"] if n.strip().lower() in unpaid)
    d = split.get("detail") or {}
    by_item = d.get("items") or (d.get("by_bill") and (bill.get("details") or {}).get("assign"))
    return ("items", "") if want["detail"] and not by_item else ("ok", "")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--apply", action="store_true", help="write (without it: dry run)")
    ap.add_argument("--server", default="http://127.0.0.1:8640")
    ap.add_argument("--user", help="Pennywise 2 user (asked when left out)")
    a = ap.parse_args()

    conn = sqlite3.connect((Path(common.WIDGET) / "data/transactions.db").resolve().as_uri() + "?mode=ro",
                           uri=True, timeout=10)
    conn.row_factory = sqlite3.Row
    api = common.Api(a.server)
    try:
        api.login(a.user or input("Pennywise 2 user: ").strip())
    except urllib.error.URLError as e:
        raise SystemExit(f"Pennywise 2 does not answer at {a.server}: {e.reason}") from None

    live = {b["id"]: b for b in api.call("GET", "/api/v1/views/bills")["bills"]}
    at = {}  # old receipt -> bill here
    for f in sorted(STATE_DIR.glob("import-*.json")):
        at.update({k: v for k, v in (json.loads(f.read_text()).get("bills") or {}).items() if v in live})
    for b in live.values():
        key = (b.get("details") or {}).get("import_key")
        if key:
            at[key] = b["id"]

    found = {g: [] for g in GROUPS}
    fixed, errors = 0, []
    for w in old_splits(conn):
        bill = live.get(at.get(w["receipt"], ""))
        if bill is None:
            found["absent"].append(w["label"])
            continue
        if bill["link_state"] != "linked":
            found["waiting"].append(w["label"])
            continue
        tid = bill["txn"]["id"]
        try:
            group, why = judge(w, api.call("GET", f"/api/v1/views/txns/{tid}").get("split"), bill)
            if group == "items" and a.apply:
                api.cmd("split.detail", {"txn_id": tid, "detail": w["detail"]})
                fixed += 1
        except SystemExit as e:  # common.Api stops on an HTTP error; go on with the next split
            errors.append(f"{w['label']}: {e}")
            continue
        found[group].append(w["label"] + (f"\n        {why}" if why else ""))

    print()
    for g, text in GROUPS.items():
        if found[g]:
            print(f"{len(found[g])} {text}{', now added' if g == 'items' and a.apply else ''}")
            if g != "ok":
                for s in found[g]:
                    print(f"    {s}")
    for e in errors:
        print(f"  ! {e}")
    print(f"\nWritten: {fixed} splits got their items." if a.apply
          else "\nDRY RUN: nothing written. Add --apply to add the missing items.")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
