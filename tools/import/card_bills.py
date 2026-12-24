"""Bring the latest card bill of each credit card from Pennywise 1 to Pennywise 2.

    cd tools/import
    uv run --no-project python card_bills.py --user admin            # dry run
    uv run --no-project python card_bills.py --user admin --apply    # write

Pennywise 1 keeps only the latest billing cycle of each card (`card_cycles`), so this brings one
bill per card: the last statement (closing day, due day, amount). A card with no dues, or a
cycle whose dates do not fit (due before the closing day), is left out and listed. A bill the
ledger already has for the same closing day is replaced by the same values (safe to run again).
The day a bill closes and the day it is due come too, also for a card with nothing to pay; days
that Pennywise 2 already knows stay. The state (paid, part paid, not paid, overdue) is worked out by Pennywise 2 from the payments.
"""
from __future__ import annotations

import argparse
import secrets
from datetime import date

import common


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    common.add_args(ap)
    a = ap.parse_args()
    conn = common.sqlite3.connect(
        f"file:{common.WIDGET}/data/transactions.db?mode=ro", uri=True)
    conn.row_factory = common.sqlite3.Row
    old = conn.execute(
        "SELECT a.bank, a.last4, c.statement_day, c.statement_date, c.due_date, c.last_statement_paise, c.payment_status "
        "FROM card_cycles c JOIN accounts a ON a.id = c.account_id ORDER BY a.bank, a.last4").fetchall()
    api = common.Api(a.server)
    api.login(a.user)
    cards = {(x["institution"].upper(), x["last4"]): x["id"]
             for x in api.call("GET", "/api/v1/views/accounts")["accounts"] if x["kind"] == "credit_card"}
    days = {c["account_id"]: c for c in api.call("GET", "/api/v1/views/cards?today=" + date.today().isoformat())["cards"]}
    done = 0
    for r in old:
        acct = cards.get((r["bank"].upper(), r["last4"]))
        have = days.get(acct) or {}
        if not acct or not r["statement_day"] or have.get("statement_day"):
            continue
        due = have.get("due_day") or (int(r["due_date"][8:10]) if r["due_date"] else None)
        print(f"  {r['bank']} ••{r['last4']}: bill closes on day {r['statement_day']}, due on day {due or 'not known'}")
        if a.apply:
            api.call("POST", "/api/v1/commands", {
                "cmd_id": "days-" + secrets.token_hex(8), "name": "card.set_days",
                "args": {"account_id": acct, "statement_day": r["statement_day"], "due_day": due}})
    for r in old:
        tag = f"{r['bank']} ••{r['last4']}"
        amt, close, due = r["last_statement_paise"] or 0, r["statement_date"], r["due_date"]
        if amt <= 0:
            print(f"  {tag}: nothing to pay ({r['payment_status']}), left out")
            continue
        if not close or not due or due < close:
            print(f"  {tag}: dates do not fit (closes {close}, due {due}), left out")
            continue
        acct = cards.get((r["bank"].upper(), r["last4"]))
        if not acct:
            print(f"  {tag}: no such card in Pennywise 2, left out")
            continue
        print(f"  {tag}: bill {amt / 100:,.2f}, closes {close}, due {due}")
        if a.apply:
            api.call("POST", "/api/v1/commands", {
                "cmd_id": "bill-" + secrets.token_hex(8), "name": "card.statement_set",
                "args": {"account_id": acct, "closes_on": close, "due_on": due, "amount_minor": amt}})
            done += 1
    print(f"{'Saved ' + str(done) + ' bills' if a.apply else 'Dry run'}.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
