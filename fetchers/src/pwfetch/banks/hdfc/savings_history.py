"""Older HDFC savings rows, from the "Download statements" page.

The Transactions list shows only recent rows. The statement page has a
period list ("Select a period": months, "Current Financial Year",
"Previous Financial Year", "Custom Date") with From/To dates. This picks a
period, shows its rows on the page, and reads them with the same row reader
as the Transactions list. "Get Statement" (download or email) is never
clicked. Each financial year is read in turn, newest first, back to the
oldest one HDFC shows. Only in-app clicks: HDFC logs out on goto/reload.

With PW_PROBE_DIR set, the labels and layout of each step are recorded
(probe.py: no statement text).
"""
from __future__ import annotations

import re
from datetime import date, timedelta
from typing import Callable

from playwright.sync_api import Page

from ... import probe
from . import fetch_savings

PERIOD_SELECT = "select:has(option:text-is('Custom Date'))"
FROM_INPUT = "input[placeholder='From Date']"
TO_INPUT = "input[placeholder='To Date']"
# Buttons that show the rows; never "Get Statement" (download / email).
SHOW_BUTTON = re.compile(r"^\s*(view|search|go|submit|apply|show)\s*$", re.I)
# A year with no row at all twice in a row: older years are empty too.
EMPTY_YEARS_TO_STOP = 2
OLDEST_YEAR_BACK = 12


def fy_ranges(today: date, years: int = OLDEST_YEAR_BACK) -> list[tuple[date, date]]:
    """Financial years (1 Apr to 31 Mar), newest first; the current one ends
    yesterday (HDFC wants a date before today; today's rows are in the recent list)."""
    today = today - timedelta(days=1)
    start_year = today.year if today.month >= 4 else today.year - 1
    out = []
    for y in range(start_year, start_year - years, -1):
        out.append((date(y, 4, 1), min(date(y + 1, 3, 31), today)))
    return out


def _open_page(page: Page) -> bool:
    link = page.locator("a:visible, button:visible, [role=button]:visible, [role=tab]:visible").filter(
        has_text=re.compile(r"statement", re.I)).first
    if not link.count():
        return False
    link.click(timeout=10_000)
    try:
        page.locator(PERIOD_SELECT).first.wait_for(state="attached", timeout=20_000)
    except Exception:  # noqa: BLE001
        return False
    page.wait_for_timeout(1000)
    return True


def _clear(page: Page, box) -> None:
    box.click(timeout=5000)
    page.keyboard.press("Control+A")
    page.keyboard.press("Backspace")
    for _ in range(12):  # a masked field may keep characters after select-all
        if not box.input_value():
            break
        page.keyboard.press("End")
        page.keyboard.press("Backspace")


def _fill(page: Page, selector: str, d: date) -> bool:
    """Type the date as HDFC asks (DD-MM-YYYY). A field that adds the dashes
    itself gets the digits only. True when the field holds the date."""
    want = d.strftime("%d-%m-%Y")
    box = page.locator(selector).first
    for text in (want, d.strftime("%d%m%Y")):
        _clear(page, box)
        box.type(text, delay=40)
        if box.input_value().strip() == want:
            page.keyboard.press("Tab")
            return True
    _clear(page, box)
    return False


def _show(page: Page, start: date, end: date, stage: str) -> int:
    """Pick Custom Date start..end and show it; the number of rows on the page."""
    before = page.locator(fetch_savings.ROW_SELECTOR).first.inner_text() if page.locator(
        fetch_savings.ROW_SELECTOR).count() else ""
    page.locator(PERIOD_SELECT).first.select_option(label="Custom Date")
    page.wait_for_timeout(800)
    if not (_fill(page, FROM_INPUT, start) and _fill(page, TO_INPUT, end)):
        return -1
    page.wait_for_timeout(800)
    probe.snap(page, "hdfc", f"range-{stage}-filled")
    btn = page.locator("button:visible").filter(has_text=SHOW_BUTTON).first
    if btn.count():
        btn.click(timeout=5000)
    for _ in range(40):  # up to 20 s for the list to change
        page.wait_for_timeout(500)
        rows = page.locator(fetch_savings.ROW_SELECTOR)
        if rows.count() and rows.first.inner_text() != before:
            break
        if re.search(r"no (transactions|records)", page.locator("body").inner_text(), re.I):
            break
    page.wait_for_timeout(1000)
    probe.snap(page, "hdfc", f"range-{stage}-shown")
    probe.shape(page, "hdfc", f"range-{stage}-shape")
    return page.locator(fetch_savings.ROW_SELECTOR).count()


def read_older(page: Page, last4: str, since: str | None, say: Callable[[str], None],
               poll: Callable[[], None]) -> list[dict]:
    """Raw rows of every financial year HDFC shows (newest first). Rows older
    than `since` (ISO) are not needed and stop the walk. Never raises: what
    could not be read is left out, and the recent list still counts."""
    out: list[dict] = []
    try:
        if not _open_page(page):
            say("The statement page did not open; only recent savings rows were read.")
            return out
        probe.snap(page, "hdfc", "range-page")
        empty = 0
        fetch_savings.MAX_PAGES = 2000
        for i, (start, end) in enumerate(fy_ranges(date.today())):
            poll()
            if since and end.isoformat() < since:
                break
            say(f"Savings: reading {start:%b %Y} to {end:%b %Y}…")
            shown = _show(page, start, end, str(i))
            if shown < 0:
                say("HDFC did not take the dates; only recent savings rows were read.")
                break
            if shown == 0:
                empty += 1
                if empty >= EMPTY_YEARS_TO_STOP:
                    break
                continue
            empty = 0
            try:
                out += fetch_savings.fetch_savings_rows(page, last4=last4)
            except Exception:  # noqa: BLE001 - e.g. an empty year shown as a list error
                continue
    except Exception:  # noqa: BLE001
        say("Older savings rows could not all be read; the recent ones are saved.")
    return out
