"""Copy, once, the Pennywise 1 payments that Pennywise 2 does not have.

    cd tools/import
    uv run --no-project python legacy_lines.py --user admin            # dry run: counts only
    uv run --no-project python legacy_lines.py --user admin --apply    # write
    uv run --no-project python legacy_lines.py --user admin --banks hdfc,sbi --apply

This is a deliberate exception to "payments come only from the bank" (the owner decided it,
2026-12-21): the old card payments carry the bills and the card bill transfer pairs that the
new ledger lacks. The copy goes through `import.commit` (history and undo). Payments the
ledger has are matched, never added twice. Only the owner's account may do it.

A payment counts as missing when `match_all` finds no candidate within 3 days (same test as
the other importers). After the copy, run `import_all.py --apply` so the new rows get their
categories, names, bills and splits. The widget database is opened read only.
"""
from __future__ import annotations

import argparse
import re
import secrets
import sqlite3
from collections import Counter

import common

ORDER = ["SBI", "HDFC", "ICICI", "AXIS"]


def text_key(s: str) -> str:
    return re.sub(r"[^A-Z0-9]+", " ", (s or "").upper()).strip()


def ext_ref(row: dict) -> str:
    kind = "savings" if row["account_type"] == "checking" else "card"
    return f"{row['bank'].lower()}:{kind}:{row['last4']}"


def old_meta(conn: sqlite3.Connection) -> tuple[dict, dict]:
    seq = {r[0]: r[1] for r in conn.execute("SELECT id, seq FROM transactions")}
    net = {(r[0].upper(), r[1]): (r[2] or "").lower()
           for r in conn.execute("SELECT bank, last4, network FROM accounts WHERE account_type='credit'")}
    return seq, net


def build(bank: str, api: common.Api, a: argparse.Namespace):
    rows, conn = common.widget_rows(bank)
    if not rows:
        return None
    found, missing, unsure = common.match_all(api, bank, rows, fresh=a.fresh_match)
    by = {r["id"]: r for r in rows}
    # how alike the old narration is to the one Pennywise 2 holds (a later fetch must link, not copy)
    same = sum(1 for oid, m in found.items() if text_key(by[oid]["merchant"]) == text_key(m["text"]))
    print(f"{bank}: {len(rows)} old payments, {len(found)} in Pennywise 2 "
          f"({same} with the same text), {len(missing)} to copy")
    seq, net = old_meta(conn)
    accounts: dict[str, dict] = {}
    lines = []
    for oid in sorted(missing, key=lambda i: (by[i]["date"], seq.get(i, 0))):
        r = by[oid]
        if r["amount_paise"] == 0:
            print(f"  skipped a payment of 0 on {r['date']}: {r['merchant'][:40]}")
            continue
        ref = ext_ref(r)
        if ref not in accounts:
            kind = "card" if r["account_type"] == "credit" else "savings"
            accounts[ref] = {"ext_ref": ref,
                             "name": f"{bank} {kind} \u2022\u2022{r['last4']}"}
            n = net.get((bank.upper(), r["last4"]))
            if n and kind == "card":
                accounts[ref]["network"] = n
        lines.append({"ext_ref": ref, "posted_on": r["date"], "text": r["merchant"].strip(),
                      "amount_minor": r["amount_paise"], "ordinal": seq.get(oid, 0)})
    per = Counter(l["ext_ref"] for l in lines)
    for ref, n in sorted(per.items()):
        d = [l["posted_on"] for l in lines if l["ext_ref"] == ref]
        print(f"  {ref}: {n} payments, {min(d)} to {max(d)}")
    return accounts, lines


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    common.add_args(ap)
    ap.add_argument("--banks", default=",".join(b.lower() for b in ORDER))
    a = ap.parse_args()
    api = common.Api(a.server)
    api.login(a.user)
    banks = {c["bank"]: c["id"] for c in api.call("GET", "/api/v1/views/banks").get("banks", [])}
    total = 0
    for b in [x.strip().upper() for x in a.banks.split(",") if x.strip()]:
        got = build(b, api, a)
        if not got or not got[1]:
            continue
        accounts, lines = got
        total += len(lines)
        if not a.apply:
            continue
        cid = banks.get(b.lower())
        if not cid:
            print(f"  {b}: no bank in Pennywise 2, skipped")
            continue
        for i in range(0, len(lines), 2000):
            part = lines[i:i + 2000]
            used = {l["ext_ref"] for l in part}
            r = api.call("POST", f"/api/v1/banks/{cid}/legacy-lines", {
                "cmd_id": "legacy-" + secrets.token_hex(8),
                "accounts": [v for k, v in accounts.items() if k in used],
                "lines": part})
            print(f"  {b}: sent {len(part)}: added {r.get('added')}, linked {r.get('matched')}, "
                  f"held {r.get('held')}, transfers {r.get('transfers')}")
    print(f"{'Copied' if a.apply else 'Dry run. Would copy'} {total} payments."
          + ("" if a.apply else " Run again with --apply to write."))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
