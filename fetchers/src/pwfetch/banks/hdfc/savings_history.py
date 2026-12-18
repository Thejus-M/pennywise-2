"""Older HDFC savings rows, from the "Download statements" page.

The page itself lists only recent rows; for any other period HDFC says
"There is no view statement for selected period. Please select download /
email option." So a full read downloads HDFC's own text statement ("Delimited",
never the PDF and never "Email"), one financial year at a time, newest first,
back to the five years HDFC allows. Each file is read and deleted at once,
and must hold together: 7 columns a line and a running balance that follows
from line to line and from year to year.

Only in-app clicks: HDFC logs out on goto/reload. With PW_PROBE_DIR set, the
labels and layout of each step are recorded (probe.py: no statement text).
"""
from __future__ import annotations

import re
import time
from contextlib import suppress
from datetime import date, datetime, timedelta
from typing import Callable

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Page

from ... import probe
from ..guard import FetchError
from . import popups

PERIOD_SELECT = "select:has(option:text-is('Custom Date'))"
FORMAT_SELECT = "select:has(option:text-is('Delimited'))"
FROM_INPUT = "input[placeholder='From Date']"
TO_INPUT = "input[placeholder='To Date']"
# The exact word: the page has other buttons with "download" in their name.
DOWNLOAD_BUTTON = re.compile(r"^\s*download\s*$", re.I)
# HDFC's own names for the two newest years; older ones need Custom Date.
NAMED = ("Current Financial Year", "Previous Financial Year")
YEARS_BACK = 5  # HDFC: "isDateRangeWithInFiveYears"
DOWNLOAD_MS = 60_000
NOTHING = re.compile(r"no (transactions?|records?|statements?|data)\b[^.]{0,40}(found|available|for (the|this|selected))", re.I)


def fy_ranges(today: date, years: int = YEARS_BACK + 1) -> list[tuple[date, date]]:
    """Financial years (1 Apr to 31 Mar), newest first; the current one ends
    yesterday (HDFC wants a date before today; today's rows are in the recent
    list), the oldest one starts where HDFC's five years start."""
    first = _years_before(today, YEARS_BACK) + timedelta(days=1)
    today = today - timedelta(days=1)
    start_year = today.year if today.month >= 4 else today.year - 1
    out = []
    for y in range(start_year, start_year - years, -1):
        start, end = max(date(y, 4, 1), first), min(date(y + 1, 3, 31), today)
        if start <= end:
            out.append((start, end))
    return out


def _years_before(d: date, n: int) -> date:
    try:
        return d.replace(year=d.year - n)
    except ValueError:  # 29 February
        return d.replace(year=d.year - n, day=28)


# --------------------------------------------------------------- the file

def _num(text: str) -> float:
    return float(text.replace(",", "") or 0)


def parse_text(text: str) -> list[dict]:
    """The lines of HDFC's text statement, oldest first. Raises FetchError when
    a line cannot be read or the running balance does not follow."""
    out: list[dict] = []
    lines = [ln for ln in text.splitlines() if ln.strip()]
    if not lines:
        return out
    if "Narration" not in lines[0] or "Closing Balance" not in lines[0]:
        raise FetchError("HDFC's statement file has another layout")
    for ln in lines[1:]:
        # A narration can hold a comma: count the columns from both ends.
        day, _, rest = ln.partition(",")
        cells = [day, *rest.rsplit(",", 5)]
        try:
            if len(cells) != 7:
                raise ValueError
            on = datetime.strptime(cells[0].strip(), "%d/%m/%y").date()
            debit, credit, balance = _num(cells[3].strip()), _num(cells[4].strip()), _num(cells[6].strip())
            if (debit == 0) == (credit == 0) or not cells[6].strip():
                raise ValueError
        except ValueError:
            raise FetchError("A line of HDFC's statement file could not be read") from None
        out.append({"date": on.isoformat(), "merchant": " ".join(cells[1].split()) or "HDFC payment",
                    "amount": round(credit - debit, 2), "balance": balance,
                    "raw": (cells[4] if credit else cells[3]).strip()})
    if not _follows(out):
        raise FetchError("The balances in HDFC's statement file do not add up")
    return out


def _follows(rows: list[dict]) -> bool:
    return all(abs(a["balance"] + b["amount"] - b["balance"]) < 0.01 for a, b in zip(rows, rows[1:]))


def join_years(older: list[dict], newer: list[dict]) -> list[dict]:
    """Two files in a row as one. The first of April can be in both."""
    if not older or not newer:
        return older + newer
    for n in range(min(len(older), len(newer)), 0, -1):
        if older[-n:] == newer[:n]:
            newer = newer[n:]
            break
    rows = older + newer
    if not _follows(rows[max(0, len(older) - 1):len(older) + 1]):
        raise FetchError("Two HDFC years do not follow on from each other")
    return rows


def add_recent(filed: list[dict], recent: list[dict]) -> list[dict]:
    """The file's rows, then the page's rows the file does not have yet (the
    file ends before today). Both oldest first; a file row and a page row are
    one payment when day, amount and balance agree (or no balance is shown)."""
    if not filed:
        return recent
    last = filed[-1]["date"]
    tail = [r for r in filed if r["date"] == last]
    out = list(filed)
    for r in recent:
        if r["date"] < last:
            continue
        twin = next((f for f in tail if r["date"] == last and f["amount"] == r["amount"]
                     and r.get("balance") in (None, f["balance"])), None)
        if twin:
            tail.remove(twin)
        else:
            out.append(r)
    return out


# --------------------------------------------------------------- the page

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
    itself gets the digits only. True when the field holds that day."""
    box = page.locator(selector).first
    for text in (d.strftime("%d-%m-%Y"), d.strftime("%d%m%Y"), d.strftime("%d/%m/%Y")):
        _clear(page, box)
        box.type(text, delay=40)
        page.keyboard.press("Tab")
        if re.sub(r"\D", "", box.input_value()) == d.strftime("%d%m%Y"):
            return True
    _clear(page, box)
    return False


# HDFC does not start the download when the page's Download is pressed. It asks
# for the statement (a first 403 and a retry are its own token refresh), then
# shows "Statement already downloaded! ... Download | Close": the file comes
# from the Download inside that dialog (seen live 2026-12-18).
READY_DIALOG = re.compile(r"statement already downloaded|recently downloaded statements", re.I)


def _press_dialog_download(page: Page) -> None:
    """Waits (up to DOWNLOAD_MS) for HDFC's "Statement already downloaded!"
    dialog and presses its Download. Returns at once when the file started
    without it (the page's own download)."""
    started: list = []

    def on_download(download) -> None:
        started.append(download)

    page.on("download", on_download)
    deadline = time.monotonic() + DOWNLOAD_MS / 1000
    while not started and time.monotonic() < deadline:
        with suppress(PlaywrightError):
            dialog = page.locator(popups.DIALOGS).filter(has_text=READY_DIALOG)
            if dialog.count() and dialog.first.is_visible():
                dialog.first.get_by_role("button", name=DOWNLOAD_BUTTON).first.click(timeout=10_000)
                break
        page.wait_for_timeout(400)
    with suppress(Exception):
        page.remove_listener("download", on_download)


def _download(page: Page, name: str | None, start: date, end: date) -> str | None:
    """HDFC's text statement of one period; None when HDFC says there is
    nothing in it. `name`: HDFC's own name for the period."""
    with suppress(PlaywrightError):  # a calendar or menu left open covers the form
        page.keyboard.press("Escape")
    period = page.locator(PERIOD_SELECT).first
    period.select_option(label=name or "Custom Date", timeout=15_000)
    page.wait_for_timeout(800)
    if name is None and not (_fill(page, FROM_INPUT, start) and _fill(page, TO_INPUT, end)):
        raise FetchError("HDFC did not take the dates")
    form = page.locator(FORMAT_SELECT).first
    form.wait_for(state="attached", timeout=15_000)
    form.select_option(label="Delimited", timeout=10_000)
    page.wait_for_timeout(500)
    try:
        with page.expect_download(timeout=DOWNLOAD_MS) as info:
            page.locator("button:visible").filter(has_text=DOWNLOAD_BUTTON).first.click(timeout=15_000)
            _press_dialog_download(page)
    except PlaywrightError:
        if NOTHING.search(page.locator("body").inner_text()):
            return None
        raise FetchError("HDFC gave no statement file") from None
    dl = info.value
    path = dl.path()
    try:
        return path.read_text(encoding="utf-8-sig", errors="replace")
    finally:
        with suppress(Exception):
            dl.delete()
        with suppress(OSError):
            path.unlink()


def _named(start: date, this_year: int) -> str | None:
    back = this_year - (start.year if start.month >= 4 else start.year - 1)
    return NAMED[back] if back < len(NAMED) else None


def read_years(page: Page, say: Callable[[str], None], poll: Callable[[], None],
               today: date | None = None) -> tuple[list[dict], list[str]]:
    """Every savings row HDFC's statement files hold, oldest first, and a
    warning for what could not be read. A year that fails ends the walk there:
    the newer ones are whole and still count."""
    rows: list[dict] = []
    if not _open_page(page):
        return rows, ["HDFC's statement page did not open, so only recent savings payments were read. Fetch all history again."]
    probe.snap(page, "hdfc", "range-page")
    today = today or date.today()
    this_year = today.year if today.month >= 4 else today.year - 1
    for start, end in fy_ranges(today):
        poll()
        with suppress(PlaywrightError):
            popups.dismiss(page)  # a session-expiry popup between statements
        say(f"Savings: reading {start:%b %Y} to {end:%b %Y}…")
        problem = ""
        for _ in range(2):  # a lost click or a slow file: once more
            try:
                text = _download(page, _named(start, this_year), start, end)
                got = parse_text(text) if text else []
                if got and not (start <= date.fromisoformat(got[0]["date"]) + timedelta(days=1)
                                and date.fromisoformat(got[-1]["date"]) <= end + timedelta(days=2)):
                    raise FetchError("HDFC gave the statement of other dates")
                rows = join_years(got, rows)
                problem = ""
                break
            except (FetchError, PlaywrightError) as exc:
                problem = exc.message if isinstance(exc, FetchError) else "the page did not answer"
                poll()
                page.wait_for_timeout(1500)
        if problem:
            return rows, [f"HDFC savings before {end + timedelta(days=1):%d %b %Y} was not read: {problem}. "
                          "Fetch all history again."]
        if not got or abs(got[0]["balance"] - got[0]["amount"]) < 0.01:
            break  # nothing older, or this is the account's first payment
    return rows, []
