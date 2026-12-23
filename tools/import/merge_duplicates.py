"""Hide old copies of payments the bank also listed, worded differently.

    uv run --no-project python merge_duplicates.py --user admin            # list only
    uv run --no-project python merge_duplicates.py --user admin --apply    # hide them

The list comes from the server (GET /api/v1/views/duplicates) and is the same
rule the import runs: same account, amount and day, similar wording, one twin
each, and only one of the two has your work (bill, split, note, category). The
copy with your work stays. The other one is hidden (void), and one command per
pair can be undone. Amounts print on your own terminal only.
"""
from __future__ import annotations

import argparse

import common


def rs(m) -> str:
    return f"{m / 100:,.2f}"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--server", default="http://192.168.29.144:8640")
    ap.add_argument("--user", required=True)
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--id", action="append", default=[], help="with --apply: only the pairs whose hidden payment id ends with this")
    a = ap.parse_args()
    api = common.Api(a.server)
    api.login(a.user)
    r = api.call("GET", "/api/v1/views/duplicates")
    plan = r["plan"]
    for p in plan:
        k, d = p["keep"], p["drop"]
        print(f"{k['day']} {rs(k['amount_minor']):>10} {k['account']}: keep '{k['text'][:40]}'"
              f" ({'bill ' if k['bill'] else ''}{'split ' if k['split'] else ''}{k['category'] or ''})"
              f"  hide '{d['text'][:40]}'" + ("  [both in one bank read]" if p["same_read"] else ""))
    for u in r.get("unsure", []):
        row = u["row"]
        print(f"  unsure ({u['why']}): {row['day']} {rs(row['amount_minor']):>10} {row['account']} '{row['text'][:40]}' with "
              + ", ".join(f"'{t['text'][:400]}' {t['day']}" for t in u["twins"]))
    for w in []:
        print("  not a pair:", w["a"]["day"], rs(w["a"]["amount_minor"]), w["a"]["account"], w["a"]["text"][:400], "|", w["b"]["text"][:30],
              "runs", [(x[0][-6:], x[1]) for x in w["runs_a"] or []], [(x[0][-6:], x[1]) for x in w["runs_b"] or []])
    print(f"\n{len(plan)} copies to hide.")
    if not a.apply:
        return 0
    done = 0
    for p in plan:
        if a.id and not any(p['drop']['id'].endswith(i) for i in a.id):
            continue
        api.call("POST", "/api/v1/commands", {
            "cmd_id": "dup-" + p["drop"]["id"][-12:] + common.secrets.token_hex(3),
            "name": "txn.merge_copies",
            "args": {"keep": p["keep"]["id"], "drop": p["drop"]["id"]}})
        done += 1
    print(f"hid {done}.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
