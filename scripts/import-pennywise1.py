#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# ///
"""Bring what you did in Pennywise 1 onto the payments Pennywise 2 already has.

Pennywise 2 fetches its own payments from the bank. This script never adds a
payment: it finds, for each Pennywise 1 payment, the one Pennywise 2 payment
on the same account with the same amount (date within 2 days), and puts on it:

  - the category (Pennywise 1 pin for that payment, else its payee rule),
  - the note,
  - the split with friends (and who paid back, with the credit that paid),
  - the refund link (refund -> purchase),
  - the bills: photo, items with their categories, taxes, fees; also bills
    filed as cash / not a bill.

A Pennywise 1 payment with no single match is skipped and listed. Pennywise 1
data is only read (the database is opened read-only).

Run it from the Pennywise 2 repo:

  scripts/import-pennywise1.py --bank sbi              # dry run: shows the plan
  scripts/import-pennywise1.py --bank sbi --apply      # writes
  add --cash-bills once (any bank) for bills filed as cash / not a bill

It asks for the Pennywise 2 password in the terminal. Re-running is safe: work
already done is seen and skipped (bills by a record in --state).
"""

from __future__ import annotations

import argparse
import getpass
import http.cookiejar
import json
import os
import sqlite3
import sys
import urllib.error
import urllib.request
import uuid
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools/import"))
import common  # noqa: E402

OLD_DB = Path.home() / "Work/omarchy-transactions/data/transactions.db"
OLD_DATA = OLD_DB.parent
OLD_STATE = Path.home() / ".local/state/omarchy/transactions-cashew.json"
STATE_DIR = Path.home() / ".local/state/pennywise-2"
BANKS = {"sbi": "SBI", "hdfc": "HDFC", "icici": "ICICI"}
MAX_DAYS = 2
PHOTO_MAX = 12 * 1024 * 1024


# ----------------------------------------------------------------- Pennywise 2


class P2:
    def __init__(self, origin: str):
        self.origin = origin.rstrip("/")
        self.jar = http.cookiejar.CookieJar()
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(self.jar))
        self.csrf = ""

    def call(self, path: str, body=None, raw: bytes | None = None, mime: str = ""):
        headers = {"Origin": self.origin}
        data = None
        if raw is not None:
            data, headers["content-type"] = raw, mime
        elif body is not None:
            data, headers["content-type"] = json.dumps(body).encode(), "application/json"
        if data is not None:
            headers["x-pw-csrf"] = self.csrf
        req = urllib.request.Request(self.origin + "/api/v1" + path, data=data, headers=headers,
                                     method="POST" if data is not None else "GET")
        try:
            with self.op.open(req, timeout=120) as r:
                return json.loads(r.read() or b"{}")
        except urllib.error.HTTPError as e:
            msg = e.read().decode(errors="replace")[:300]
            raise RuntimeError(f"{path}: {e.code} {msg}") from None

    def login(self, user: str, password: str):
        r = self.call("/auth/login", {"username": user, "password": password})
        self.csrf = r.get("csrf") or self.call("/auth/session").get("csrf", "")

    def cmd(self, name: str, args: dict):
        # An old bill's reading goes through the import route (it allows
        # bill.read; the app's own route does not).
        path = "/enrich/command" if name == "bill.read" else "/commands"
        return self.call(path, {"cmd_id": uuid.uuid4().hex, "name": name, "args": args})

    def txns(self, account_id: str) -> list[dict]:
        out, before = [], None
        while True:
            q = f"/views/txns?account={account_id}&limit=500" + (f"&before={before}" if before else "")
            page = self.call(q)["txns"]
            out += page
            if len(page) < 500:
                return out
            before = f"{page[-1]['booked_on']},{page[-1]['id']}"


# ----------------------------------------------------------------- Pennywise 1


def old_db() -> sqlite3.Connection:
    c = sqlite3.connect(OLD_DB.resolve().as_uri() + "?mode=ro", uri=True, timeout=10)
    c.row_factory = sqlite3.Row
    return c


def old_split_detail(c, split) -> dict | None:
    """Who had which item, with the bill's lines counted as Pennywise 2 counts them."""
    r = c.execute("SELECT receipt_id FROM receipt_links WHERE state = 'linked' AND transaction_id = ?",
                  (split["transaction_id"],)).fetchone()
    return common.split_detail(split["detail"], common.line_nos(c, r[0] if r else None))


def table(c, name: str) -> bool:
    return c.execute("SELECT 1 FROM sqlite_schema WHERE name = ?", (name,)).fetchone() is not None


# ----------------------------------------------------------------- matching


def days(a: str, b: str) -> int:
    return abs((date.fromisoformat(a[:10]) - date.fromisoformat(b[:10])).days)


def match(old: list[dict], new: list[dict]) -> tuple[dict, list[dict]]:
    """old id -> new txn. Closest day first; a tie at the best day is skipped."""
    got, used, unclear = {}, set(), set()
    by_new = {n["id"]: n for n in new}
    # Equal payments on one day (two ₹150 lunches): when both sides have the
    # same number, pair them in statement order.
    from collections import defaultdict
    og, ng = defaultdict(list), defaultdict(list)
    for o in old:
        og[(o["date"][:10], o["amount_paise"])].append(o)
    for n in new:
        ng[(n["booked_on"][:10], n["amount_minor"])].append(n)
    for k, os_ in og.items():
        ns = ng.get(k, [])
        if len(os_) > 1 and len(os_) == len(ns):
            os_.sort(key=lambda o: (o.get("seq") or 0, o["id"]))
            ns.sort(key=lambda n: n["id"])  # UUIDv7: import order
            for o, n in zip(os_, ns):
                got[o["id"]] = n
                used.add(n["id"])
    pairs = []
    for o in old:
        if o["id"] in got:
            continue
        for n in new:
            if n["amount_minor"] == o["amount_paise"] and days(n["booked_on"], o["date"]) <= MAX_DAYS:
                pairs.append((days(n["booked_on"], o["date"]), o["id"], n["id"]))
    pairs.sort()
    for d, oid, nid in pairs:
        if oid in got or oid in unclear or nid in used:
            continue
        rivals = [p for p in pairs if p[0] == d and p[1] == oid and p[2] not in used and p[2] != nid]
        rivals_o = [p for p in pairs if p[0] == d and p[2] == nid and p[1] != oid and p[1] not in got]
        if rivals or rivals_o:
            # Same amount, same day, more than one: keep statement order, else skip.
            unclear.add(oid)
            continue
        got[oid] = by_new[nid]
        used.add(nid)
    skipped = [o for o in old if o["id"] not in got]
    return got, skipped


# ----------------------------------------------------------------- main


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--bank", required=True, choices=sorted(BANKS))
    ap.add_argument("--apply", action="store_true", help="write (without it: dry run)")
    ap.add_argument("--origin", default="http://127.0.0.1:8640")
    ap.add_argument("--user", default=os.environ.get("USER", ""))
    ap.add_argument("--no-bills", action="store_true")
    ap.add_argument("--cash-bills", action="store_true",
                    help="also bring bills filed as cash or not a bill (they have no bank: do it once)")
    args = ap.parse_args()
    bank = BANKS[args.bank]
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    state_file = STATE_DIR / f"import-pennywise1-{args.bank}.json"
    done = json.loads(state_file.read_text()) if state_file.exists() else {}
    done.setdefault("bills", {})
    done.setdefault("read", [])

    old = old_db()
    st = json.loads(OLD_STATE.read_text()) if OLD_STATE.exists() else {}
    rules, pins = st.get("categories", {}), st.get("txn", {})

    p2 = P2(args.origin)
    user = input(f"Pennywise 2 user [{args.user}]: ").strip() or args.user
    p2.login(user, getpass.getpass("Pennywise 2 password: "))

    cats = p2.call("/views/categories")["categories"]
    top = {(c["name"].lower(), c["flow"]): c for c in cats if not c["parent_id"] and not c["archived"]}
    kids = {}
    for c in cats:
        if c["parent_id"] and not c["archived"]:
            kids[(c["parent_id"], c["name"].lower())] = c

    def cat_id(name: str, sub: str, amount: int) -> str | None:
        flow = "expense" if amount < 0 else "income"
        p = top.get((name.lower(), flow)) or top.get((name.lower(), "income" if flow == "expense" else "expense"))
        if not p:
            return None
        return (kids.get((p["id"], sub.lower())) or p)["id"] if sub else p["id"]

    accounts = p2.call("/views/accounts")["accounts"]
    report = {"matched": 0, "skipped": [], "category": 0, "note": 0, "split": 0, "settled": 0,
              "refund": 0, "bill": 0, "bill_filed": 0, "no_category": set(), "errors": []}
    id_map: dict[str, str] = {}
    olds_all: dict[str, dict] = {}

    for acc in old.execute("SELECT * FROM accounts WHERE bank = ?", (bank,)):
        mine = [a for a in accounts if a.get("last4") == acc["last4"]
                and (a.get("institution") or "").lower() in ("", args.bank)]
        if len(mine) != 1:
            print(f"! {bank} ••{acc['last4']}: {len(mine)} Pennywise 2 accounts with these digits; skipped")
            continue
        olds = [dict(r) for r in old.execute(
            "SELECT id, date, amount_paise, merchant, group_key, note, seq FROM transactions WHERE account_id = ?",
            (acc["id"],))]
        news = p2.txns(mine[0]["id"])
        got, skipped = match(olds, news)
        print(f"{bank} ••{acc['last4']}: {len(olds)} old, {len(news)} in Pennywise 2, {len(got)} matched, "
              f"{len(skipped)} skipped")
        report["matched"] += len(got)
        report["skipped"] += [(acc["last4"], o) for o in skipped]
        for o in olds:
            olds_all[o["id"]] = o
        for oid, n in got.items():
            id_map[oid] = n["id"]

    def do(name: str, a: dict, what: str):
        if not args.apply:
            return None
        try:
            return p2.cmd(name, a)
        except RuntimeError as e:
            report["errors"].append(f"{what}: {e}")
            return None

    rows = {}  # new id -> list row (category, split, note)
    for acc_rows in [p2.txns(a["id"]) for a in accounts if a.get("last4") in
                     {r["last4"] for r in old.execute("SELECT last4 FROM accounts WHERE bank = ?", (bank,))}]:
        for r in acc_rows:
            rows[r["id"]] = r

    notes = {r[0]: r[1] for r in old.execute("SELECT transaction_id, note FROM txn_notes")} \
        if table(old, "txn_notes") else {}

    for oid, nid in id_map.items():
        o, n = olds_all[oid], rows.get(nid, {})
        # Category: pin for the payment, else the payee rule. A category set by
        # hand in Pennywise 2 (cat_source 'txn') is kept.
        c = pins.get(oid) or rules.get(f"{bank}|{o['group_key']}")
        if c and c.get("category") and n.get("cat_source") != "txn" and not n.get("split_lines"):
            cid = cat_id(c["category"], c.get("subcategory", ""), o["amount_paise"])
            if cid is None:
                report["no_category"].add(f"{c['category']} › {c.get('subcategory', '')}")
            elif cid != n.get("category_id") or n.get("cat_source") != "txn":
                report["category"] += 1
                do("txn.categorise", {"id": nid, "category_id": cid}, f"category {oid}")
        note = (notes.get(oid) or "").strip()
        if note and not (n.get("note") or "").strip():
            report["note"] += 1
            do("txn.note", {"id": nid, "note": note}, f"note {oid}")

    # Splits with friends.
    for s in old.execute("SELECT * FROM txn_splits"):
        nid = id_map.get(s["transaction_id"])
        if not nid:
            continue
        people = list(old.execute("SELECT * FROM split_people WHERE transaction_id = ?", (s["transaction_id"],)))
        if not people:
            continue
        detail = p2.call(f"/views/txns/{nid}")
        if not detail.get("split"):
            report["split"] += 1
            do("split.set", {"txn_id": nid, "shares": [{"name": p["person"], "amount_minor": p["share_paise"]}
                                                       for p in people],
                             "detail": old_split_detail(old, s)}, f"split {s['transaction_id']}")
            if args.apply:
                detail = p2.call(f"/views/txns/{nid}")
        shares = {x["name"].lower(): x for x in (detail.get("split") or {}).get("shares", [])}
        for p in people:
            if not p["settled"]:
                continue
            sh = shares.get(p["person"].lower())
            if sh and sh.get("settled_at"):
                continue
            report["settled"] += 1
            if sh:
                do("split.settle", {"id": sh["id"], "txn_id": id_map.get(p["settled_txn_id"] or "")},
                   f"settle {p['person']}")

    # Refunds.
    if table(old, "refund_links"):
        for r in old.execute("SELECT refund_id, original_id FROM refund_links WHERE original_id IS NOT NULL"):
            a, b = id_map.get(r["refund_id"]), id_map.get(r["original_id"])
            if a and b and rows.get(a, {}).get("refund") != "linked":
                report["refund"] += 1
                do("refund.link", {"refund_txn_id": a, "purchase_txn_id": b}, f"refund {r['refund_id']}")

    # Bills.
    if not args.no_bills:
        for rl in old.execute("SELECT * FROM receipt_links"):
            rid = rl["receipt_id"]
            if rid in done["read"]:
                continue
            nid = id_map.get(rl["transaction_id"] or "")
            if rl["state"] == "linked" and not nid:
                continue  # its payment is another bank's or was not matched
            if rl["state"] != "linked" and not args.cash_bills:
                continue
            rc = old.execute("SELECT * FROM receipts WHERE id = ?", (rid,)).fetchone()
            if rc is None:
                continue
            photo, mime = None, ""
            im = old.execute("SELECT mime, data FROM receipt_images WHERE receipt_id = ?", (rid,)).fetchone()
            if im:
                photo, mime = bytes(im["data"]), im["mime"]
            elif rc["stored_path"] and (OLD_DATA / rc["stored_path"]).is_file():
                photo = (OLD_DATA / rc["stored_path"]).read_bytes()
                mime = {"png": "image/png", "webp": "image/webp"}.get(rc["stored_path"].rsplit(".", 1)[-1].lower(),
                                                                       "image/jpeg")
            if not photo and rc["image_deleted"]:
                report["errors"].append(f"bill {rid}: its photo was deleted in Pennywise 1; not brought")
                continue
            if not photo or mime not in ("image/jpeg", "image/png", "image/webp") or len(photo) > PHOTO_MAX:
                report["errors"].append(f"bill {rid}: no photo Pennywise 2 can take")
                continue
            if rl["state"] == "linked":
                report["bill"] += 1
            else:
                report["bill_filed"] += 1
            if not args.apply:
                continue
            bid = done["bills"].get(rid)  # uploaded on an earlier run: only read it now
            if not bid:
                try:
                    q = "?read=0" + (f"&txn={nid}" if nid else "")
                    bid = p2.call(f"/bills{q}", raw=photo, mime=mime)["id"]
                except RuntimeError as e:
                    report["errors"].append(f"bill {rid}: {e}")
                    continue
                done["bills"][rid] = bid
                state_file.write_text(json.dumps(done))
            icats = {r["line_no"]: r for r in old.execute(
                "SELECT * FROM receipt_item_categories WHERE receipt_id = ?", (rid,))}
            whole = old.execute("SELECT * FROM receipt_categories WHERE receipt_id = ?", (rid,)).fetchone()
            items = []
            for it in old.execute("SELECT * FROM receipt_items WHERE receipt_id = ? ORDER BY line_no", (rid,)):
                c = icats.get(it["line_no"]) or whole
                items.append({
                    "description": it["description"],
                    "amount": (it["amount_paise"] or 0) / 100,
                    "qty": it["qty_e4"] / 1e4 if it["qty_e4"] is not None else None,
                    "unit": it["unit"] or "",
                    "category": {"category": c["category"], "subcategory": c["subcategory"]} if c else None,
                })
            fees = [{"label": f["label"], "amount": f["amount_paise"] / 100}
                    for f in old.execute("SELECT * FROM receipt_fees WHERE receipt_id = ?", (rid,))]
            taxes = [{"rate": t["rate_e2"] / 100, "taxable": (t["taxable_paise"] or 0) / 100,
                      "cgst": (t["cgst_paise"] or 0) / 100, "sgst": (t["sgst_paise"] or 0) / 100,
                      "igst": (t["igst_paise"] or 0) / 100}
                     for t in old.execute("SELECT * FROM receipt_taxes WHERE receipt_id = ?", (rid,))]
            # The old reading, as if the reader had just read the photo.
            do("bill.read", {
                "id": bid, "merchant": rc["merchant"], "date": rc["date"],
                "total": rc["total_paise"] / 100 if rc["total_paise"] is not None else None,
                "tax_total": rc["tax_paise"] / 100 if rc["tax_paise"] is not None else None,
                "details": {"items": items, "fees": fees, "taxes": taxes, "from": "pennywise1"},
            }, f"bill {rid}")
            if rl["state"] != "linked":
                do("bill.file", {"id": bid, "as": rl["state"]}, f"bill {rid}")
            if not any(e.startswith(f"bill {rid}") for e in report["errors"]):
                done["read"].append(rid)
                state_file.write_text(json.dumps(done))
        # Payments get a category from their bills when the vault next unlocks.

    # Report (no amounts or names: they stay on screen only as counts).
    print()
    print("DRY RUN: nothing written. Add --apply to write." if not args.apply else "Written.")
    for k in ("matched", "category", "note", "split", "settled", "refund", "bill", "bill_filed"):
        print(f"  {k:12} {report[k]}")
    if report["no_category"]:
        print("  categories Pennywise 2 does not have (skipped):")
        for c in sorted(report["no_category"]):
            print(f"    {c}")
    if report["skipped"]:
        out = STATE_DIR / f"import-pennywise1-{args.bank}-skipped.txt"
        out.write_text("".join(f"••{l4}  {o['date']}  {o['amount_paise'] / 100:>12.2f}  {o['merchant']}\n"
                               for l4, o in report["skipped"]))
        print(f"  skipped (no single match): {len(report['skipped'])}, listed in {out}")
    for e in report["errors"]:
        print(f"  ! {e}")
    return 1 if report["errors"] else 0


if __name__ == "__main__":
    sys.exit(main())
