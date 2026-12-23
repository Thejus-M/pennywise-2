"""Read only: does each account's balance in Pennywise equal the bank's?

    uv run --no-project python balance_audit.py --user admin [--days 12]

For each account: the ledger balance, the bank's last reading, the gap, and the
days on which the ledger and the bank's own running balance split (a payment was
lost or doubled that day), with the payments and bank lines of that day.
Only GET calls. Amounts are printed on your own terminal only.
"""
from __future__ import annotations

import argparse

import common


def rs(m) -> str:
    return "-" if m is None else f"{m / 100:,.2f}"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--server", default="http://192.168.29.144:8640")
    ap.add_argument("--user", required=True)
    ap.add_argument("--moves", type=int, default=6, help="how many split days to show per account")
    a = ap.parse_args()
    api = common.Api(a.server)
    api.login(a.user)
    accounts = api.call("GET", "/api/v1/views/accounts")["accounts"]
    bad = 0
    for acc in accounts:
        if acc.get("archived"):
            continue
        r = api.call("GET", f"/api/v1/views/accounts/{acc['id']}/audit")
        flag = "OK " if r["ok"] else "BAD"
        bad += 0 if r["ok"] else 1
        print(f"{flag} {r['name']} ({r['kind']}, ..{r['last4']}): ledger {rs(r['ledger_minor'])}, "
              f"bank reading {rs(r['reading_minor'])} on {r['reading_on']}, gap {rs(r['gap_minor'])}; "
              f"last bank day {r['last_bank_day']} = {rs(r['last_bank_balance_minor'])}; "
              f"opening {rs(r['opening_minor'])} on {r['opening_date']}; "
              f"{r['payments']} payments, {r['observations']} bank lines, {r['held_lines']} held")
        for m in r["moves"][: a.moves]:
            print(f"    split on {m['day']}: ledger moved {rs(m['change_minor'])} away (now {rs(m['diff_minor'])})")
            for p in m["payments"]:
                print(f"      payment {rs(p['amount_minor']):>12} {p['status']:8} {p['origin']:7} "
                      f"{'in ledger' if p['in_ledger'] else 'NOT in ledger'}  {p['text'][:60]}")
            for b in m["bank_lines"]:
                print(f"      bank    {rs(b['amount_minor']):>12} balance {rs(b['balance_minor'])}"
                      f"{'  HELD' if b['held'] else ''}  {b['text'][:60]}")
        if len(r["moves"]) > a.moves:
            print(f"    ... {len(r['moves']) - a.moves} more split days")
    print(f"\n{bad} of {len(accounts)} accounts do not match the bank.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
