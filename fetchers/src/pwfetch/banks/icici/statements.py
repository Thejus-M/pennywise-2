"""ICICI card e-statements: every past statement period, as CSV.

Ported from the old icici-statement-fetcher (src/statements.py and the PAST
tab steps of src/snapshot.py / src/probe.py). Only used when the whole history
is read (first fetch, or "Fetch all history"): the card page itself lists only
recent months.

DOWNLOAD PREVIOUS STATEMENT (card page, PAST tab) leaves the Angular app for
the older Finacle e-Statements page (form CustomViewEStatementsFG). Its
selects are hidden behind a custom widget, but they are real <select>s and the
page's own handlers listen to their change events:

  CustomViewEStatementsFG.CARD_NUMBER  change -> AJAX fills PERIOD
  CustomViewEStatementsFG.PERIOD       one option per statement
  generateEStatementCSVDownload()      downloads the chosen period

Each CSV is read in memory and its temporary file deleted at once: nothing
is kept on disk (a fetcher only prints JSONL).
"""
from __future__ import annotations

import csv
import io
import re
import time
from contextlib import suppress
from datetime import date, datetime

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import TimeoutError as PlaywrightTimeoutError

CARD = "select[name='CustomViewEStatementsFG.CARD_NUMBER']"
PERIOD = "select[name='CustomViewEStatementsFG.PERIOD']"
HEADER = ["Date", "Sr.No.", "Transaction Details"]

# This page overrides JS builtins, which breaks Playwright locators
# ("this._engines.keys is not a function"). Only page.evaluate is used there.
_OPTIONS_JS = """sel => { const s = document.querySelector(sel); if (!s) return [];
  const out = []; for (let i = 0; i < s.options.length; i++)
    out.push([s.options[i].value, (s.options[i].textContent || '').trim()]); return out; }"""
_SET_JS = """([sel, value]) => { const s = document.querySelector(sel); if (!s) return false;
  s.value = value;
  if (window.jQuery) { window.jQuery(s).trigger('change'); }
  else { s.dispatchEvent(new Event('change', {bubbles: true})); }
  return s.value === value; }"""
_TAB_TEXT_JS = "() => { const e = document.querySelector('div.tabContent'); return e ? (e.innerText || '') : null; }"
_PAST_APPEARED_JS = """() => !!document.querySelector('div.past *, [class*=pastContent] *')"""
_PAST_TAB = re.compile(r"^\s*past\s*$", re.I)


# ----------------------------------------------------------------- reading


def parse_csv(text: str) -> list[dict]:
    """One statement CSV -> rows {date, text, amount, raw}. A few lines of
    customer details, a header row, a masked card number row, then one line per
    payment. Amounts are rupees; "CR" in the last column is money in."""
    rows, in_table = [], False
    for rec in csv.reader(io.StringIO(text)):
        rec = [c.strip() for c in rec]
        if rec[:3] == HEADER:
            in_table = True
            continue
        if not in_table or len(rec) < 7 or not re.fullmatch(r"\d{2}/\d{2}/\d{4}", rec[0]):
            continue
        try:
            amount = float(rec[5].replace(",", ""))
        except ValueError:
            continue
        if rec[6].upper() != "CR":
            amount = -amount
        rows.append({
            "date": datetime.strptime(rec[0], "%d/%m/%Y").date().isoformat(),
            "text": re.sub(r"\s+", " ", rec[2]),
            "amount": amount,
            "ref": rec[1],
            "raw": {"source": "statement", "sr_no": rec[1], "details": rec[2], "amount": rec[5], "dc": rec[6]},
        })
    return rows


def merge(per_period: list[list[dict]]) -> list[dict]:
    """All periods of one card, one row per Sr.No. (statements may overlap), oldest first."""
    by_key: dict[tuple, dict] = {}
    for rows in per_period:
        for r in rows:
            by_key[(r["ref"], r["date"], r["amount"])] = r
    return sorted(by_key.values(), key=lambda r: r["date"])


# ----------------------------------------------------------------- the pages


def _log(status, msg: str) -> None:
    with suppress(Exception):
        status("statements", msg)


def _options(page, sel: str) -> list[tuple[str, str]]:
    return [(v, t) for v, t in page.evaluate(_OPTIONS_JS, sel) if v]


def _set(page, sel: str, value: str) -> bool:
    return bool(page.evaluate(_SET_JS, [sel, value]))


def _open_past_tab(page) -> bool:
    """The PAST tab; three ways to press it, as the old probe learned."""
    tab = page.locator("li.tabItem", has_text=_PAST_TAB)
    try:
        tab = tab.first if tab.count() else page.get_by_text(_PAST_TAB).first
        before = page.evaluate(_TAB_TEXT_JS)
    except PlaywrightError:
        return False
    tries = (lambda: tab.click(force=True, timeout=4000),
             lambda: tab.evaluate_handle("el => { el.click(); return true; }", timeout=4000),
             lambda: tab.evaluate("el => el.dispatchEvent(new MouseEvent('click', {bubbles: true}))",
                                  timeout=4000))
    for act in tries:
        with suppress(PlaywrightError, PlaywrightTimeoutError):
            act()
            end = time.monotonic() + 7
            while time.monotonic() < end:
                with suppress(PlaywrightError):
                    if page.evaluate(_TAB_TEXT_JS) != before or page.evaluate(_PAST_APPEARED_JS):
                        return True
                page.wait_for_timeout(500)
    return False


def _download_text(page, period_value: str) -> str:
    _set(page, PERIOD, period_value)
    page.wait_for_timeout(1500)
    with page.expect_download(timeout=30000) as info:
        page.evaluate("() => generateEStatementCSVDownload()")
    dl = info.value
    path = dl.path()
    try:
        return path.read_text(encoding="utf-8-sig", errors="replace")
    finally:
        with suppress(Exception):
            dl.delete()
        with suppress(Exception):
            path.unlink()


def _open_estatements(page, status) -> bool:
    """From the card page: PAST tab, then DOWNLOAD PREVIOUS STATEMENT."""
    if not _open_past_tab(page):
        _log(status, "The PAST tab did not open; older statements were not read.")
        return False
    link = page.get_by_text(re.compile(r"download previous statement", re.I))
    if not link.count():
        _log(status, "No DOWNLOAD PREVIOUS STATEMENT link; older statements were not read.")
        return False
    try:
        # It may start a download at once (the latest statement); that file is
        # not needed: every period is read below.
        with page.expect_download(timeout=10000) as info:
            link.first.click(force=True, timeout=5000)
        with suppress(Exception):
            info.value.delete()
    except (PlaywrightError, PlaywrightTimeoutError):
        pass
    with suppress(PlaywrightError):
        page.wait_for_load_state("domcontentloaded")
    for _ in range(40):
        with suppress(PlaywrightError):
            if page.evaluate(_OPTIONS_JS, CARD):
                return True
        page.wait_for_timeout(1000)
    _log(status, "The e-statement page did not show its card list.")
    return False


_PERIOD_DAY = re.compile(r"(?<!\d)(\d{1,2})[-/. ]+(\d{1,2}|[A-Za-z]{3,9})[-/. ,]+(\d{4})(?!\d)")


def last_bill_day(periods: list[tuple[str, str]], today: date) -> str | None:
    """The day the newest past statement closed: the last date its option names ("3-9-2026-2-10-2026",
    "03/09/2026 - 02/10/2026", "3 Sep 2026 to 2 Oct 2026"). None when no option names one."""
    ends = []
    for value, text in periods:
        for shown in (text, value):
            days = []
            for d, m, y in _PERIOD_DAY.findall(shown):
                for form in ("%d %m %Y", "%d %b %Y", "%d %B %Y"):
                    with suppress(ValueError):
                        days.append(datetime.strptime(f"{d} {m} {y}", form).date())
                        break
            # A single date can be the first day of a period: only a pair is sure.
            if len(days) >= 2:
                ends.append(max(days))
                break
    ends = [e for e in ends if e <= today]
    return max(ends).isoformat() if ends else None


def read_all(page, cards: list[str], status, closed: dict[str, str] | None = None) -> dict[str, list[dict]]:
    """card last4 -> every statement row (oldest first). Never raises: a card
    or a period that fails is skipped with a message."""
    out: dict[str, list[dict]] = {}
    try:
        if not _open_estatements(page, status):
            return out
        for last4 in cards:
            pick = [v for v, t in _options(page, CARD) if last4 in t.replace(" ", "") or v.endswith(last4)]
            if not pick:
                _log(status, f"Card ••{last4} is not in the e-statement list.")
                continue
            _set(page, CARD, pick[0])
            periods = []
            for _ in range(20):
                periods = _options(page, PERIOD)
                if periods:
                    break
                page.wait_for_timeout(500)
            day = last_bill_day(periods, date.today())
            if closed is not None and day:
                closed[last4] = day
            got = []
            for n, (value, _text) in enumerate(periods, 1):
                _log(status, f"Reading ICICI card ••{last4} statement {n} of {len(periods)}…")
                try:
                    got.append(parse_csv(_download_text(page, value)))
                except Exception:  # noqa: BLE001 - the next period still runs
                    _log(status, f"Card ••{last4}: statement {n} could not be read.")
                    page.wait_for_timeout(2000)
            out[last4] = merge(got)
    except Exception:  # noqa: BLE001 - older statements are extra, never a failed fetch
        _log(status, "Older statements stopped early.")
    return out
