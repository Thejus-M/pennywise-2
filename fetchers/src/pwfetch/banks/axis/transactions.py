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
import time
from dataclasses import dataclass
from datetime import datetime

from playwright.sync_api import Page, TimeoutError as PlaywrightTimeoutError

from . import config
from ..guard import FetchError, fail

TABLE_ROWS = "mat-row:not(:has(.mat-column-expandedDetail))"
NEXT_PAGE_BUTTON = "button.mat-paginator-navigation-next"
PREVIOUS_PAGE_BUTTON = "button.mat-paginator-navigation-previous"
PAGE_LABEL = ".mat-paginator-range-label"
FOUND_TEXT = "em:has-text('We have found')"
MAX_PAGES = 200
LOAD_S = 90.0   # the longest wait for the table to fill
STILL_S = 15.0  # ... and for one more page while it fills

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
            if any(c.strip() for c in cells):
                fail(page, config.OUTPUT_DIR, "statement-row",
                     f"A statement row had {len(cells)} cells, not the 5 Axis shows")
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


def _settle(page: Page, expected: int | None, timeout_ms: int = 15000) -> None:
    """Waits until the rows and the page label stop changing. Axis draws the
    rows one by one and the label after them; a read that starts too early
    sees a few rows and no label. A missing label is waited for while the
    header promises more rows than are drawn."""
    before, same, waited = None, 0, 0
    while waited < timeout_ms:
        rows = page.locator(TABLE_ROWS).count()
        now = (rows, _page_position(page), page.locator(TABLE_ROWS).all_inner_texts())
        same = same + 1 if now == before else 0
        before = now
        if same >= 2 and rows and (now[1] is not None or expected is None or rows >= expected):
            return
        page.wait_for_timeout(250)
        waited += 250


def _turn(page: Page, button: str, position: tuple[int, int], wanted: int, expected: int | None) -> tuple[int, int]:
    """One page forward or back; returns only when the new rows are drawn."""
    turn = page.locator(button).first
    if not turn.count() or turn.is_disabled():
        fail(page, config.OUTPUT_DIR, "pagination",
             f"The button to page {wanted} is missing on page {position[0]} of {position[1]}")
    first_row = page.locator(TABLE_ROWS).first.inner_text()
    turn.click()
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
    _settle(page, expected)
    return _page_position(page) or (wanted, position[1])


def page_size(page: Page) -> int:
    """How many rows a full page holds (Axis's own "Page 10" choice)."""
    chosen = page.locator(".mat-paginator-page-size-select .mat-select-value-text")
    text = chosen.first.inner_text().strip() if chosen.count() else ""
    return int(text) if text.isdigit() and int(text) else 10


def _wait_loaded(page: Page, expected: int, on_page=None, note=None, timeout_s: float = LOAD_S,
                 still_s: float = STILL_S) -> None:
    """The header gives the count at once, but the table fills while one looks
    at it: 53 of 137 rows are "1 / 6" for a moment. Waits until the pages hold
    every row, and gives up when nothing was added for `still_s`."""
    size = page_size(page)
    needed = -(-expected // size)
    start = grew = time.monotonic()
    have = -1
    while time.monotonic() - start < timeout_s:
        position = _page_position(page)
        rows = page.locator(TABLE_ROWS).count()
        if (position and position[1] >= needed) or (not position and rows >= expected):
            return
        now = position[1] * size if position else rows
        if now != have:
            have, grew = now, time.monotonic()
            if note:
                note(f"Axis is still loading the statement, about {min(now, expected)} of {expected} rows…")
        elif time.monotonic() - grew > still_s:
            return
        if on_page:
            on_page()
        page.wait_for_timeout(300)


def _read_page(page: Page, want: int | None, timeout_ms: int = 10000) -> list[Txn]:
    """The rows of the page shown, waiting a while for `want` of them."""
    waited = 0
    while want and page.locator(TABLE_ROWS).count() < want and waited < timeout_ms:
        page.wait_for_timeout(250)
        waited += 250
    return parse_rows(page)


def collect_all(page: Page, on_page=None, expected: int | None = None, note=None) -> list[Txn]:
    """Reads every page and returns the rows oldest first. Axis can open the
    statement on any page, so this goes back to page 1 first. Raises
    FetchError when the pages do not hold `expected` rows."""
    if expected:
        _wait_loaded(page, expected, on_page, note)
    _settle(page, expected)
    position = _page_position(page)
    if position is None:
        rows = _read_page(page, expected)
        if expected is not None and len(rows) != expected:
            raise FetchError(f"Axis showed {len(rows)} of {expected} statement rows and no page buttons; "
                             "nothing was saved. Fetch again.")
        return oldest_first(rows)
    if position[1] > MAX_PAGES:
        raise FetchError(f"The Axis statement has {position[1]} pages, more than {MAX_PAGES}; nothing was saved.")
    while position[0] > 1:
        if on_page:
            on_page()
        position = _turn(page, PREVIOUS_PAGE_BUTTON, position, position[0] - 1, expected)
    size = page_size(page)
    out: list[Txn] = []
    sizes: list[int] = []
    while True:
        rows = _read_page(page, min(size, expected - len(out)) if expected else None)
        out.extend(rows)
        sizes.append(len(rows))
        # Pages can be added while the first ones are read: look again.
        position = _page_position(page) or position
        if position[0] >= position[1]:
            break
        if expected and len(rows) < size:
            break  # a page with a hole: stop here, the count below tells
        if on_page:
            on_page()
        position = _turn(page, NEXT_PAGE_BUTTON, position, position[0] + 1, expected)
    if expected is not None and len(out) != expected:
        raise FetchError(f"Read {len(out)} of {expected} statement rows (Axis showed page {position[0]} of {position[1]}; "
                         f"rows on each page: {', '.join(map(str, sizes))}); nothing was saved.")
    return oldest_first(out)


def _adds_up(txns: list[Txn]) -> bool:
    return all(abs(a.balance + b.amount - b.balance) <= 0.005 for a, b in zip(txns, txns[1:]))


def oldest_first(txns: list[Txn]) -> list[Txn]:
    """The rows as they are, or turned round when only then every balance
    follows from the one before (a statement listed newest first)."""
    turned = txns[::-1]
    return turned if not _adds_up(txns) and _adds_up(turned) else txns


def check_complete(txns: list[Txn], expected: int | None) -> None:
    """Rows are oldest first, so each row's balance must equal the previous
    balance plus its amount. A break means a row was misread or a page was
    skipped; nothing is saved in that case."""
    if expected is not None and len(txns) != expected:
        raise FetchError(f"Read {len(txns)} of {expected} statement rows; nothing was saved.")
    for older, newer in zip(txns, txns[1:]):
        if abs(older.balance + newer.amount - newer.balance) > 0.005:
            raise FetchError(f"Statement balances don't add up near {newer.date}; nothing was saved.")
