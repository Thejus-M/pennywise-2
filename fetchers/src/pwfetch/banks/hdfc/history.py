"""Full card history from HDFC's Past Statements tab (ported from the old
hdfc-statement-fetcher's `hdfc-fetch-all`, src/history.py).

For one card: open Past Statements, then pick each month from the newest
back to January of the oldest year HDFC offers, and read the billed rows.
"No transactions made in the selected month" is an empty month. Nothing is
downloaded or emailed ("Get Statement" is never clicked), and no page is
saved to disk. Only in-app clicks: HDFC logs out on page.goto() and reload.
"""
from __future__ import annotations

import calendar
import re
from collections import Counter
from contextlib import suppress
from datetime import date, timedelta
from typing import Callable

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Page

from . import navigate, popups

MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
YEAR_SELECT = "select[id^='yearDropdown']"
MONTH_SELECT = "select[id^='monthDropdown']"
EMPTY_RE = re.compile(r"no transactions made in the selected month", re.I)
_DATE_RE = re.compile(r"^\s*\d{1,2}[ /-](?:[A-Za-z]{3,9}|\d{1,2})[ /-]\d{2,4}\b")
_AMOUNT_RE = re.compile(r"\d[\d,]*\.\d{2}")

_ROWS_JS = """() => [...document.querySelectorAll('bb-card-statement-table .bb-stack:not(.cc-statement-table-header)')]
  .map(r => {
    const t = sel => (r.querySelector(sel)?.innerText || '').trim();
    const sign = r.querySelector('[class*="credit-sign"], [bbbackgroundimage*="credit"]') ? 'Cr'
               : r.querySelector('[class*="debit-sign"], [bbbackgroundimage*="debit"]') ? 'Dr' : '';
    return {date: t('.col-sm-2.ps-2'), desc: t('.col-sm-7'), amount: t('.col-sm-2.text-end'), sign};
  })"""


def last_bill_day(billing_cycle: str, today: date) -> date | None:
    """The day the last bill closed, from "Billing cycle : 12th of every month".
    Payments up to it are on past statements, not in the unbilled list."""
    m = re.search(r"\b(\d{1,2})(?:st|nd|rd|th)\b", billing_cycle or "")
    if not m or not 1 <= int(m.group(1)) <= 31:
        return None
    y, mo = today.year, today.month
    for _ in range(2):
        d = date(y, mo, min(int(m.group(1)), calendar.monthrange(y, mo)[1]))
        if d <= today:
            return d
        y, mo = (y, mo - 1) if mo > 1 else (y - 1, 12)
    return None


_DUE_ON = re.compile(r"Due on\s+(\d{1,2})(?:st|nd|rd|th)?\s+([A-Za-z]{3,})(?:\s+(\d{4}))?", re.I)


def last_bill(billing_cycle: str, due_text: str, today: date) -> dict:
    """The dates of the bill the Overview tab shows, from "Billing cycle : 12th of every month" and
    "Due on 1st Nov": {statement_day, closes, opens, due}, each None when the page does not say it.

    On the bill day itself the page can still show the bill before. The due day tells which one it is:
    a bill is due after it closes and within 45 days."""
    out: dict = {"statement_day": None, "closes": None, "opens": None, "due": None}
    closes = last_bill_day(billing_cycle, today)
    if closes is None:
        return out
    day = int(re.search(r"\b(\d{1,2})(?:st|nd|rd|th)\b", billing_cycle).group(1))

    def month_before(d: date) -> date:
        y, mo = (d.year, d.month - 1) if d.month > 1 else (d.year - 1, 12)
        return date(y, mo, min(day, calendar.monthrange(y, mo)[1]))

    m = _DUE_ON.search(due_text or "")
    month = next((i for i, n in enumerate(MONTHS, 1) if m and m.group(2)[:3].title() == n), None)
    if m and month:
        years = [int(m.group(3))] if m.group(3) else [today.year - 1, today.year, today.year + 1]
        dues = [date(y, month, min(int(m.group(1)), calendar.monthrange(y, month)[1])) for y in years]
        for c in (closes, month_before(closes)):
            due = next((d for d in dues if 0 < (d - c).days <= 45), None)
            if due:
                closes, out["due"] = c, due
                break
    out.update(statement_day=day, closes=closes, opens=month_before(closes) + timedelta(days=1))
    return out


def month_plan(years: list[str], today: date, since: date | None = None) -> list[tuple[int, int]]:
    """(year, month) to read: years newest first, each Dec back to Jan, no
    future month, and none before the month of `since`."""
    out = []
    for y in sorted({int(y) for y in years if y.strip().isdigit()}, reverse=True):
        for m in range(12, 0, -1):
            if (y, m) <= (today.year, today.month) and (since is None or (y, m) >= (since.year, since.month)):
                out.append((y, m))
    return out


def parse_rows(found: list[dict]) -> list[dict]:
    """Raw rows of the month shown, in the shape normalize_row takes."""
    out = []
    for r in found:
        m = _DATE_RE.match(r["date"])
        if not m or not _AMOUNT_RE.search(r["amount"].replace(" ", "")):
            continue
        out.append({
            "date_text": m.group(0).strip(),
            "description_text": r["desc"].splitlines()[0].strip() if r["desc"] else "",
            "amount_text": r["amount"].replace("\n", "").strip(),
            "dr_cr_text": r["sign"] or ("Cr" if re.search(r"\bcr\b", r["amount"], re.I) else ""),
        })
    return out


def _read(page: Page) -> list[dict]:
    return parse_rows(page.evaluate(_ROWS_JS))


def _one(r: dict) -> tuple:
    return (r["date_text"], r["description_text"], r["amount_text"], r["dr_cr_text"])


def _show_month(page: Page, year: int, month: int) -> str:
    """Picks the month; 'rows', 'empty' or 'unknown' once the page shows it."""
    page.locator(YEAR_SELECT).first.select_option(label=str(year))
    page.wait_for_timeout(500)
    page.locator(MONTH_SELECT).first.select_option(label=MONTHS[month - 1])
    heading = f"Billed Transactions for {MONTHS[month - 1]} {year}"
    empty_seen = 0
    for _ in range(90):  # up to 45 s; rows win over the "no transactions" note
        page.wait_for_timeout(500)
        body = page.locator("body").inner_text()
        if heading not in body:
            continue
        if _read(page):
            page.wait_for_timeout(1500)  # let the whole list draw
            return "rows"
        if EMPTY_RE.search(body):
            empty_seen += 1
            if empty_seen >= 6:
                return "empty"
    return "unknown"


def card_months(page: Page, say: Callable[[str], None], poll: Callable[[], None],
                since: date | None = None) -> tuple[list[dict], bool]:
    """Raw rows of every past month of the open card (back to the month of
    `since`), newest first; True when every month was read."""
    if not navigate.open_past_statements_tab(page):
        return [], False
    page.locator(YEAR_SELECT).first.wait_for(state="visible", timeout=30000)
    years = [y.strip() for y in page.locator(f"{YEAR_SELECT} option").all_inner_texts()]
    plan = month_plan(years, date.today(), since)
    raws: list[dict] = []
    complete = bool(plan)
    prev: frozenset = frozenset()
    seen: set = set()
    for i, (year, month) in enumerate(plan):
        poll()  # a cancel stops the walk
        with suppress(PlaywrightError):
            popups.dismiss(page)  # a session-expiry popup between months
        say(f"Past statement {MONTHS[month - 1]} {year} ({i + 1} of {len(plan)})…")
        try:
            state = _show_month(page, year, month)
        except Exception:  # noqa: BLE001 - one month failing is reported as incomplete
            state = "error"
        rows = _read(page) if state == "rows" else []
        # A month with no bill keeps the previous month's rows on screen for a
        # moment: the same rows again are stale, not this month's.
        if rows and frozenset(map(_one, rows)) == prev:
            page.wait_for_timeout(5000)
            rows = _read(page)
            if not rows or frozenset(map(_one, rows)) == prev:
                state, rows = "empty", []
        if rows:
            prev = frozenset(map(_one, rows))
        fresh = [r for r in rows if _one(r) not in seen]
        seen.update(map(_one, rows))
        if state not in ("rows", "empty"):
            complete = False
        raws += fresh
    return raws, complete


def merge(recent: list[dict], past: list[dict]) -> list[dict]:
    """`past` rows not already in `recent` (same day and amount, counted)."""
    def key(r: dict) -> tuple:
        return (r["date"], round(r["amount"] * 100))
    have = Counter(key(r) for r in recent)
    out = []
    for r in past:
        k = key(r)
        if have[k]:
            have[k] -= 1
            continue
        out.append(r)
    return out
