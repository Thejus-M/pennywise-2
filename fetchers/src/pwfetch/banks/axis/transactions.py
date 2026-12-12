"""Reads the Axis detailed statement table and checks it before anything is
saved.

Axis renders an Angular Material table, oldest row first: each transaction is
a `mat-row` with five cells (date, description, amount, balance, action);
the one-cell rows after each are "Raise a Dispute" detail rows and are
skipped. The statement header says "We have found N records from A to B",
and the paginator label reads "k / n". A read is only accepted when every
page was read, the row count matches N, and every row's balance follows from
the previous row's balance plus its amount."""
import re
from dataclasses import dataclass
from datetime import datetime

from playwright.sync_api import Page, TimeoutError as PlaywrightTimeoutError

from . import config
from ..guard import FetchError, fail

TABLE_ROWS = "mat-row:not(:has(.mat-column-expandedDetail))"
NEXT_PAGE_BUTTON = "button.mat-paginator-navigation-next"
PAGE_LABEL = ".mat-paginator-range-label"
FOUND_TEXT = "em:has-text('We have found')"
MAX_PAGES = 200

_DATE_RE = re.compile(r"\b(\d{1,2}) ([A-Za-z]{3,4}) (\d{4})\b")
_MONEY_RE = re.compile(r"([+-])?\s*₹\s*([\d,]+\.\d{2})\s*(Dr|Cr)?", re.I)
_PAGE_RE = re.compile(r"(\d+)\s*/\s*(\d+)")
_FOUND_RE = re.compile(r"We have found\s+(\d+)\s+records", re.I)


@dataclass
class Txn:
    date: str          # as shown, "08 Oct 2025"
    iso_date: str
    description: str
    amount: float      # negative = money out
    raw_amount: str
    balance: float
    raw_balance: str


def _clean(text: str) -> str:
    return " ".join(text.replace("\xa0", " ").split())


def _money(text: str) -> float | None:
    match = _MONEY_RE.search(text)
    if not match:
        return None
    value = float(match.group(2).replace(",", ""))
    negative = match.group(1) == "-" or (match.group(3) or "").lower() == "dr"
    return -value if negative else value


def _iso(text: str) -> str | None:
    match = _DATE_RE.search(text)
    if not match:
        return None
    day, month, year = match.groups()
    month = month[:3].title()  # "Sept" -> "Sep"
    try:
        return datetime.strptime(f"{day} {month} {year}", "%d %b %Y").strftime("%Y-%m-%d")
    except ValueError:
        return None


def parse_rows(page: Page) -> list[Txn]:
    """Every data row on the current page. A row that can't be parsed stops
    the run (with a page dump) rather than being skipped silently."""
    cells_per_row = page.locator(TABLE_ROWS).evaluate_all(
        "rows => rows.map(r => [...r.querySelectorAll('mat-cell')].map(c => c.innerText))")
    out: list[Txn] = []
    for cells in cells_per_row:
        if len(cells) < 4:
            continue
        iso = _iso(cells[0])
        amount = _money(cells[2])
        balance = _money(cells[3])
        if iso is None or amount is None or balance is None:
            fail(page, config.OUTPUT_DIR, "statement-row",
                 "A statement row had an unexpected date or amount format")
        match = _DATE_RE.search(cells[0])
        out.append(Txn(
            date=match.group(0), iso_date=iso, description=_clean(cells[1]),
            amount=amount, raw_amount=_clean(cells[2]), balance=balance, raw_balance=_clean(cells[3]),
        ))
    return out


def expected_count(page: Page) -> int | None:
    found = page.locator(FOUND_TEXT)
    if not found.count():
        return None
    match = _FOUND_RE.search(_clean(found.first.locator("xpath=..").inner_text()))
    return int(match.group(1)) if match else None


def _page_position(page: Page) -> tuple[int, int] | None:
    label = page.locator(PAGE_LABEL)
    if not label.count():
        return None
    match = _PAGE_RE.search(label.first.inner_text())
    return (int(match.group(1)), int(match.group(2))) if match else None


def collect_all(page: Page, on_page=None) -> list[Txn]:
    """Reads every page, waiting for each page change to actually show new
    rows (a slow page would otherwise be read twice and the next one
    skipped). Returns the rows oldest first."""
    out: list[Txn] = []
    position = _page_position(page)
    for _ in range(MAX_PAGES):
        if on_page:
            on_page()
        out.extend(parse_rows(page))
        if position is None or position[0] >= position[1]:
            break
        next_button = page.locator(NEXT_PAGE_BUTTON).first
        if not next_button.count() or next_button.is_disabled():
            fail(page, config.OUTPUT_DIR, "pagination",
                 f"Next page button missing on page {position[0]} of {position[1]}")
        first_row = page.locator(TABLE_ROWS).first.inner_text()
        next_button.click()
        wanted = position[0] + 1
        try:
            page.wait_for_function(
                """([sel, labelSel, before, wanted]) => {
                    const label = document.querySelector(labelSel);
                    const row = document.querySelector(sel);
                    const m = label && label.innerText.match(/(\\d+)\\s*\\/\\s*(\\d+)/);
                    return m && Number(m[1]) === wanted && row && row.innerText !== before;
                }""",
                arg=["mat-row", PAGE_LABEL, first_row, wanted], timeout=20000)
        except PlaywrightTimeoutError:
            fail(page, config.OUTPUT_DIR, "pagination", f"Page {wanted} of {position[1]} didn't load")
        position = _page_position(page)
    else:
        raise FetchError(f"Stopped after {MAX_PAGES} pages; the statement may be incomplete.")
    return out


def check_complete(txns: list[Txn], expected: int | None) -> None:
    """Rows are oldest first, so each row's balance must equal the previous
    balance plus its amount. A break means a row was misread or a page was
    skipped; nothing is saved in that case."""
    if expected is not None and len(txns) != expected:
        raise FetchError(f"Read {len(txns)} of {expected} statement rows; nothing was saved.")
    for older, newer in zip(txns, txns[1:]):
        if abs(older.balance + newer.amount - newer.balance) > 0.005:
            raise FetchError(f"Statement balances don't add up near {newer.date}; nothing was saved.")
