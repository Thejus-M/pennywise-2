"""The credit cards the Axis main site lists in its CARDS menu: last four
digits, name and network. The card's own pages are on another site that
refuses automated browsers, so no card is opened here and no payment is read."""
from __future__ import annotations

import re

from playwright.sync_api import Page

from ...network import card_network
from . import popups

CARDS_NAV = "#navList5"
FLYOUT = "app-cards-flyout"
TILE = f"{FLYOUT} .dbcard-container"
_NUMBER_RE = re.compile(r"\b(\d{4})-X{4}-X{4}-(\d{4})\b")


def parse(tiles: list[str]) -> list[dict]:
    """[{last4, network}] from each tile's text; debit cards are left out."""
    out: dict[str, dict] = {}
    for text in tiles:
        m = _NUMBER_RE.search(text)
        if m and not re.search(r"\bdebit\b", text, re.I):
            out.setdefault(m.group(2), {"last4": m.group(2), "network": card_network(text, m.group(1))})
    return list(out.values())


def list_cards(page: Page) -> list[dict]:
    popups.dismiss(page)
    flyout = page.locator(FLYOUT).first
    if not (flyout.count() and flyout.is_visible()):  # the menu toggles: a second click closes it
        page.locator(CARDS_NAV).click(timeout=15000)
        flyout.wait_for(state="visible", timeout=20000)
    tiles = page.locator(TILE)
    tiles.first.wait_for(state="visible", timeout=10000)
    return parse([tiles.nth(i).inner_text() for i in range(tiles.count())])
