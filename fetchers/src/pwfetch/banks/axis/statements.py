"""Opens the Statements tab, picks a detailed statement for one date window
(Axis rejects ranges of 365 days or more; see plan_windows) and submits it. Every step waits
for the page to show the result of the previous one, and a missing control
dumps the page and stops with a clear message. Selectors confirmed from
output/debug_statements.html."""
import re
from datetime import date, datetime, timedelta

from playwright.sync_api import Page, TimeoutError as PlaywrightTimeoutError

from . import config, popups
from ..guard import FetchError, fail

MAX_RANGE_DAYS = 364
FILTER_LABEL = "#stmt-filter-label"
TYPE_SELECT = "mat-select#selectedValue"
FROM_DATE = "#state_fromdate"
TO_DATE = "#state_todate"
GO_BUTTON = "#go"
FOUND_TEXT = "em:has-text('We have found')"
TABLE_ROWS = "mat-row"
EMPTY_TEXT = "text=/no (records|transactions) (were )?found/i"


def _step(page: Page, name: str, action) -> None:
    try:
        action()
    except PlaywrightTimeoutError:
        popups.dismiss(page)
        fail(page, config.OUTPUT_DIR, name, f"Could not find the Axis control for: {name}")


def open_statements_tab(page: Page) -> None:
    tab = page.get_by_role("tab", name=re.compile(r"^\s*statements\s*$", re.I))
    if not tab.count():
        tab = page.locator(".mat-tab-label", has_text="STATEMENTS")
    _step(page, "Statements tab", lambda: (tab.first.click(timeout=15000),
                                          page.locator(FILTER_LABEL).wait_for(state="visible", timeout=20000)))


def choose_detailed(page: Page) -> None:
    """Opens the "I want the" dropdown and picks the detailed statement option."""
    def pick():
        page.locator(TYPE_SELECT).click(timeout=10000)
        page.locator("mat-option", has_text="Detailed").first.click(timeout=10000)
        page.locator(FROM_DATE).wait_for(state="visible", timeout=15000)
    _step(page, "Detailed statement option", pick)
    chosen = page.locator(f"{TYPE_SELECT} .mat-select-value-text").inner_text()
    if "detailed" not in chosen.lower():
        fail(page, config.OUTPUT_DIR, "statement-type", "The Detailed statement option didn't stay selected")


def _parse_header(text: str) -> date:
    """'Oct 2026' or 'October 2026' -> first day of that month."""
    text = text.strip().title().replace("Sept ", "Sep ")
    for fmt in ("%b %Y", "%B %Y"):
        try:
            return datetime.strptime(text, fmt).date().replace(day=1)
        except ValueError:
            continue
    raise FetchError(f"Unrecognised calendar header: {text!r}")


def _pick_date(page: Page, field_selector: str, target: date) -> None:
    """Opens the calendar on a date field, moves month by month to the target
    month, clicks the day, and checks the field now shows that date."""
    page.locator(field_selector).click(timeout=10000)
    calendar = page.locator(".mat-calendar").first
    calendar.wait_for(state="visible", timeout=10000)
    wanted = target.replace(day=1)
    period = calendar.locator(".mat-calendar-period-button")
    for _ in range(400):  # month by month; a full-history read goes back many years
        header = period.inner_text().strip()
        shown = _parse_header(header)
        if shown == wanted:
            break
        button = ".mat-calendar-previous-button" if shown > wanted else ".mat-calendar-next-button"
        calendar.locator(button).click()
        page.wait_for_function("([el, before]) => el.innerText.trim() !== before",
                               arg=[period.element_handle(), header], timeout=5000)
    else:
        fail(page, config.OUTPUT_DIR, "calendar", f"Couldn't reach {target:%B %Y} in the calendar")
    # Angular Material labels each day cell with its full date, e.g. "October 8, 2025".
    cell = calendar.locator(f'[aria-label="{target:%B} {target.day}, {target.year}"]').first
    if not cell.count() or cell.get_attribute("aria-disabled") == "true":
        fail(page, config.OUTPUT_DIR, "calendar", f"{target:%d %b %Y} can't be picked in the calendar")
    cell.click(timeout=10000)
    calendar.wait_for(state="hidden", timeout=10000)
    value = page.locator(field_selector).input_value()
    for fmt in ("%d/%m/%Y", "%d-%m-%Y", "%d %b %Y", "%m/%d/%Y"):
        try:
            if datetime.strptime(value.strip(), fmt).date() == target:
                return
        except ValueError:
            continue
    fail(page, config.OUTPUT_DIR, "calendar", f"The date field shows {value!r} instead of {target:%d %b %Y}")


OVERLAP_DAYS = 7
OLDEST = date(2000, 1, 1)


def plan_windows(today: date, last_saved: date | None, full: bool) -> list[tuple[date, date]]:
    """Date windows to read, newest first. Default: from a week before the last
    saved row up to today (one window, at most 364 days). Full (or nothing saved
    yet): every 364-day window back to OLDEST; the caller stops at the first
    window the bank has no rows for or will not let be picked."""
    if not full and last_saved is not None:
        start = max(last_saved - timedelta(days=OVERLAP_DAYS), today - timedelta(days=MAX_RANGE_DAYS))
        return [(min(start, today), today)]
    out, end = [], today
    while end >= OLDEST:
        start = max(end - timedelta(days=MAX_RANGE_DAYS), OLDEST)
        out.append((start, end))
        end = start - timedelta(days=1)
    return out


def set_date_range(page: Page, start: date, end: date) -> tuple[date, date]:
    _step(page, "From date", lambda: _pick_date(page, FROM_DATE, start))
    _step(page, "To date", lambda: _pick_date(page, TO_DATE, end))
    return start, end


def submit(page: Page, start: date | None = None, end: date | None = None) -> str:
    """Clicks GO and waits for the statement of these dates: either the "We
    have found N records from … to …" header with rows, or an explicit
    no-records message. Returns "rows" or "empty". The statement asked for
    before stays on the page for a moment, so a header with other dates does
    not count."""
    header = """() => [...document.querySelectorAll('em')].map(e => e.innerText.replace(/\\s+/g, ' '))
        .find(t => /We have found/i.test(t)) || ''"""
    before = page.evaluate(header)
    days = [f"{d:%d %b %Y}" for d in (start, end) if d]
    _step(page, "GO button", lambda: page.locator(GO_BUTTON).click(timeout=10000))
    try:
        got = page.wait_for_function(
            """([rows, days]) => {
                const f = [...document.querySelectorAll('em')].map(e => e.innerText.replace(/\\s+/g, ' ').replace(/Sept /g, 'Sep '))
                    .find(t => /We have found/i.test(t));
                if (f && days.every(d => f.includes(d)) && document.querySelector(rows)) return 'rows';
                return /no (records|transactions) (were )?found/i.test(document.body.innerText) ? 'empty' : '';
            }""",
            arg=[TABLE_ROWS, days], timeout=45000)
        return got.json_value()
    except PlaywrightTimeoutError:
        popups.dismiss(page)
        # A new header whose dates are written another way is still the answer.
        if page.evaluate(header) not in ("", before) and page.locator(TABLE_ROWS).count():
            return "rows"
        fail(page, config.OUTPUT_DIR, "statement", "The statement didn't load after GO")
