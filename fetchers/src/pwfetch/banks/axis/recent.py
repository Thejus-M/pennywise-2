"""The Accounts page's "last ten" list: the changes Axis shows right now.

The detailed statement lists a payment only once Axis has posted it, so a
payment made minutes ago is on the Accounts page (its balance and this list)
but not yet in the statement. This module reads the list and says which rows
the statement read does not have. Ported from the old axis-statement-fetcher
(record.py); the database writes are gone."""
from __future__ import annotations

from playwright.sync_api import Page

from . import transactions

# Each row has Date / Description / Amount cells (class hideForWeb) with the
# description in #last_ten<n>toolMob.
RECENT_JS = """() => [...document.querySelectorAll('[id^="last_ten"][id$="toolMob"]')].map(d => {
  const row = d.closest('mat-row') || d.parentElement;
  const cell = {};
  for (const b of row.querySelectorAll('.hideForWeb')) {
    const label = (b.querySelector('.tableData') || {}).innerText || '';
    const pre = b.querySelector('pre');
    if (pre) cell[label.trim()] = pre.innerText;
  }
  return { date: cell['Date'] || '', description: d.innerText || cell['Description'] || '', amount: cell['Amount'] || '' };
})"""


def parse(items: list[dict] | None) -> list[dict] | None:
    """[{iso_date, description, amount}] newest first as shown, amount in rupees
    (money out is negative). None when a row cannot be read: then nothing is added from the list."""
    out = []
    for it in items or []:
        iso, amount = transactions._iso(it.get("date", "")), transactions._money(it.get("amount", ""))
        if iso is None or amount is None:
            return None
        out.append({"iso_date": iso, "description": transactions._clean(it.get("description", "")), "amount": amount})
    return out


def rows(page: Page) -> list[dict] | None:
    try:
        return parse(page.evaluate(RECENT_JS))
    except Exception:
        return None


def missing_from_statement(recent: list[dict], txns: list[transactions.Txn]) -> list[dict]:
    """The recent rows the statement does not have yet. Matched by day and amount, counted (two equal
    payments on one day stay two): first the rows whose description is the same on both pages, then the
    rest by day and amount alone, so a small text difference between the two pages never makes a copy."""
    pool: dict[tuple, list[str]] = {}
    for t in txns:
        pool.setdefault((t.iso_date, round(t.amount * 100)), []).append(t.description)

    def key(r: dict) -> tuple:
        return (r["iso_date"], round(r["amount"] * 100))

    left = []
    for r in recent:  # pass 1: the same description
        have = pool.get(key(r)) or []
        if r["description"] in have:
            have.remove(r["description"])
        else:
            left.append(r)
    out = []
    for r in left:  # pass 2: day and amount only
        have = pool.get(key(r)) or []
        if have:
            have.pop(0)
        else:
            out.append(r)
    return out
