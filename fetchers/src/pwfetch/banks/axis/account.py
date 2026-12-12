"""The Axis Accounts page: the account's last four digits and its balance.
Ported from the old fetcher's record.py; the database writes are gone."""
from __future__ import annotations

import re

from playwright.sync_api import Page

from ..guard import FetchError

BALANCE_SELECTOR = ".currBalVal"
_BALANCE_RE = re.compile(r"Current balance\s*₹\s*(-?[\d,]+\.\d{2})")
_AMOUNT_RE = re.compile(r"(-)?\s*₹?\s*([\d,]+\.\d{2})")
_ACCOUNT_RE = re.compile(r"(\d{10,})\s*(?:Savings|Current) Account")


def last4_from_text(text: str) -> str:
    """The last four digits of the one account on the page. The full number
    is never kept. Stops when there is none, or more than one (the statement
    could then belong to another account)."""
    numbers = sorted({m[-4:] for m in _ACCOUNT_RE.findall(text.replace("\xa0", " "))})
    if not numbers:
        raise FetchError("Couldn't read the Axis account number on the Accounts page.")
    if len(numbers) > 1:
        raise FetchError("This Axis login has more than one account; Pennywise reads only one for now.")
    return numbers[0]


def account_last4(page: Page) -> str:
    return last4_from_text(page.locator("body").inner_text())


def balance_from(tile_text: str | None, body_text: str) -> float | None:
    """The balance tile's figure, else "Current balance ₹…" in the page text."""
    if tile_text:
        match = _AMOUNT_RE.search(tile_text.replace("\xa0", " "))
        if match:
            value = float(match.group(2).replace(",", ""))
            return -value if match.group(1) else value
    match = _BALANCE_RE.search(body_text.replace("\xa0", " "))
    return float(match.group(1).replace(",", "")) if match else None


def current_balance(page: Page) -> float | None:
    tile = page.locator(BALANCE_SELECTOR)
    text = tile.first.inner_text() if tile.count() else None
    return balance_from(text, page.locator("body").inner_text())
