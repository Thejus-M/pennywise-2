"""Opens the credit card from inside the YONO session, so the card needs no
site, no user id and no password of its own.

YONO's top menu has Cards > Quick Links > "Manage Credit Card" (confirmed in
output/debug_page_1.html:

    <a class="dropdown-item" aria-label="Manage Credit Card">Manage Credit Card</a>

no href — Angular handles the click). Clicking it hands the already
authenticated session over to the card site, usually in a tab of its own,
sometimes behind a "you are leaving SBI" confirmation. The home page has a
"CREDIT CARDS" tile for the same page; that way is tried first (the owner's order of
2026-12-26), the menu after it. This module gets to
the card page and hands it back; src/card.py reads whatever is there, which
is why it reads by the words beside each figure rather than by one site's
selectors.

Nothing here types a credential. If YONO ever stops carrying the session
over, set SBICARD_USERNAME / SBICARD_PASSWORD in .env and the fetch logs in
to sbicard.com directly instead (src/card_login.py).
"""
from __future__ import annotations

import re
import time

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Page

from . import config, popups
from ... import screen
from ..guard import ActionNeeded, FetchError, dump, install_dialog_guard, keep_new_pages, mask_digits

CARDS_MENU = "a.menu-header-text[aria-label='Cards']"
MANAGE_CREDIT_CARD = "a.dropdown-item[aria-label='Manage Credit Card']"
CREDIT_CARD_FALLBACKS = (
    "a.dropdown-item[aria-label*='Credit Card' i]",
    "a:has-text('Manage Credit Card')",
    "a:has-text('Credit Card')",
)
# "You are being redirected to SBI Card" / "Continue to SBI Card".
LEAVING_SITE = re.compile(r"^(continue|proceed|ok|yes|i agree|agree)$", re.I)
# The card is open: either sbicard.com, or a YONO page actually showing a
# card. The words have to be ones a card page prints — "credit card" alone is
# in the top menu of every YONO page, and matching it accepted the empty
# landing page as the card.
CARD_HOST = re.compile(r"sbicard\.com|sbicards?\.", re.I)
CARD_WORDS = re.compile(r"total (amount )?(due|outstanding)|available (credit )?limit|unbilled|"
                        r"(payment|statement) due date|minimum amount due", re.I)
# YONO's card page when no card is linked to the profile: an empty
# app-cc-landing-page under a "Do you have a SBI Credit Card ? Link Now" bar.
NOT_LINKED_LINK = "a#linknow"
NOT_LINKED_TEXT = re.compile(r"do you have a SBI credit card|link now", re.I)
OPEN_TIMEOUT_S = 90
# The home page: the tile of the credit cards, and the house that leads there from any other page.
# No backslash in there: the selector takes "\\s" as the letter s, and the real title ends with a space
# before its eye. "CREDIT CARDS (01)": the title can count the cards too, and does so once the eye is open.
TILE = "app-relationship-cards .credit-card:has(.title:text-matches('^ *credit cards?([^a-z]|$)', 'i'))"
TILE_AREA = "app-relationship-cards"
OPEN_POLLS = 24
HOME = "img.overview_back_button_home:visible, img.home-icon:visible"
CARD_COMPONENT = "app-cc-landing-page, app-credit-cards"


SHOW = "img[alt='Show' i]"
_TILE_FIGURES = (("available_limit", re.compile(r"available\s+limit\s*:?\s*₹\s*([\d,]+(?:\.\d{1,2})?)(?![\d.,xX]|\s*(?:cr|dr)\b)", re.I)),
                 ("total_outstanding", re.compile(r"total\s+o/s\s*:?\s*₹\s*([\d,]+(?:\.\d{1,2})?)(?![\d.,xX]|\s*(?:cr|dr)\b)", re.I)))


# The part of the home page from "CREDIT CARDS" to the link of that tile.
_TILE_WORDS = re.compile(r"credit\s+cards?\b(?:(?!view\s+details).){0,200}?available\s+limit.{0,200}?(?=view\s+details|$)", re.I | re.S)


def tile_figures(text: str) -> dict:
    """"Total Available Limit ₹ 5,000.00 Total O/S: ₹ 700.00" of the tile. The two together are about the
    card's limit: a payment that waits is in neither, so the app works it out and says "about"."""
    got = {key: "₹ " + m.group(1) for key, m in ((k, r.search(text or "")) for k, r in _TILE_FIGURES) if m}
    count = re.search(r"credit\s+cards?\s*\(\s*0*(\d{1,2})\s*\)", text or "", re.I)
    return {**got, "cards": int(count.group(1))} if got and count else got


def cards_on(page: Page) -> int:
    """How many cards the page draws. 0: no face is on it (the card site, or a page of its lists), so
    nobody knows."""
    try:
        faces = page.locator(".cc-card").all_inner_texts()
    except PlaywrightError:
        return 0
    return len({m[-1] for m in (re.findall(r"\d{4}\b", t.split("₹")[0]) for t in faces) if m})


def one_card(page: Page) -> bool:
    return cards_on(page) == 1


def limits_of(page: Page, tile: dict, overview: dict, say) -> dict:
    """The limit figures that are this card's and that its page did not print. The tile of the home page adds
    all SBI cards up, so it counts when there is one card (the page draws one, or the tile counts one), or when
    it owes the same as this card."""
    tile = dict(tile)
    counted = tile.pop("cards", 0)
    if overview.get("credit_limit_total"):
        return {}
    cards = cards_on(page) or counted
    owed, all_owed = (re.sub(r"[^\d.]", "", t.get("total_outstanding") or "") for t in (overview, tile))
    same = bool(owed and all_owed) and abs(float(owed) - float(all_owed)) < 1
    got = {k: v for k, v in tile.items() if not overview.get(k)} if cards == 1 or (not cards and same) else {}
    if tile and not got:
        say("The limit of the SBI tile is not used: " + ("it is for more than one card." if cards > 1 else
                                                         "the page does not say that it is this card's."))
    # With no face drawn the services page is still this card's: it was opened from it.
    if cards <= 1:
        more = limit_of_services(page, say)
        if more.get("credit_limit_total"):
            got["credit_limit_total"] = more["credit_limit_total"]
        if more.get("available_limit"):
            got.setdefault("available_limit", more["available_limit"])
    return got


def _read_tile(page: Page, tile, say) -> dict:
    """The figures of the tile. They are hidden ("₹XXXX.xx") until its eye is clicked. The page can put a
    box over it, or draw it again: so three tries, each in another way, and the log says how it ended."""
    def text() -> str:
        # Its figures come with a new title, and the tile was not found by the old one any more: the
        # figures were on the screen, and the log said "SBI did not show the limit". So by its words too.
        try:
            if tile.count():
                return tile.inner_text(timeout=3000)
        except PlaywrightError:
            pass
        try:
            for words in page.locator(TILE_AREA).all_inner_texts():
                if m := _TILE_WORDS.search(words):
                    return m.group(0)
        except PlaywrightError:
            pass
        return ""

    got = tile_figures(text())
    if got:
        return got
    eye = tile.locator(SHOW).first
    if not eye.count():
        say("The SBI card tile shows no limit and has no eye to click.")
        return {}
    say("Showing the limit of the SBI card…")
    ways = (lambda: eye.click(timeout=4000), lambda: eye.press("Enter", timeout=4000),
            lambda: eye.dispatch_event("click", timeout=4000))
    for way in ways:
        try:
            popups.dismiss(page)
            way()
        except PlaywrightError:
            continue
        for _ in range(12):
            page.wait_for_timeout(500)
            got = tile_figures(text())
            # The second figure comes with the first one, or a moment later.
            if "available_limit" in got and "total_outstanding" in got:
                break
            if got:
                page.wait_for_timeout(1000)
                got = tile_figures(text())
                break
            if not eye.count():
                continue  # it is open now, and the figure is on its way
        if got:
            screen.keep(page, "The limit of the card")
            say("The SBI card tile shows the limit.")
            return got
    screen.keep(page, "The tile without its limit")
    # The words of the tile with every digit covered: what a new version of the page looks like.
    say("SBI did not show the limit. The tile says: " + mask_digits(" ".join(text().split()))[:120])
    return {}


# "Credit Card Services" on the card page. The page behind it says the limit. It also holds "Block & Reissue
# Card" and the like: nothing on it is ever clicked.
VIEW_ALL = "cc-card-services a.cc-viewAllPara, cc-card-services a:text-is('View All'), a.cc-viewAllPara"
_LIMIT = re.compile(r"((?:[a-z]+ +){0,4}limit)\b[ \n]*(?:\([^)\d]*\))?[ \n:-]*(?:₹|rs\.?|inr)\s*([\d,]+(?:\.\d{1,2})?)(?![\d.])", re.I)
_NOT_THE_LIMIT = re.compile(r"cash|atm|domestic|international|online|pos\b|contactless|daily|transaction|spend|merchant|used|e-?com", re.I)


def limits_in(text: str) -> dict:
    """The limit of the card in the words of a page: "Total Credit Limit ₹ 50,000". Two different totals: none."""
    found: dict[str, set[str]] = {}
    for m in _LIMIT.finditer((text or "").replace("\xa0", " ")):
        label = " ".join(m.group(1).split())
        if _NOT_THE_LIMIT.search(label):
            continue
        key = "available_limit" if re.search(r"available|remaining", label, re.I) else "credit_limit_total"
        found.setdefault(key, set()).add(m.group(2))
    return {k: "₹ " + v.pop() for k, v in found.items() if len(v) == 1}


def limit_of_services(page: Page, say) -> dict:
    """Home, the card, "View All" of its services, and the limit there. Called when everything else is read:
    what goes wrong here costs nothing. Reads only."""
    if CARD_HOST.search(page.url):
        say("SBI opened its card site, which has no page with the limit.")
        return {}
    try:
        if not page.locator(VIEW_ALL).count() and not _from_home(page, say):
            say("The SBI card page did not open again, so its limit was not read.")
            return {}
        link = page.locator(VIEW_ALL).first
        link.wait_for(state="attached", timeout=20000)
        popups.dismiss(page)
        say("Opening all services of the SBI card, for its limit…")
        link.click(timeout=8000)
        got: dict = {}
        for _ in range(30):
            page.wait_for_timeout(500)
            got = limits_in(_page_text(page)) or got
            if "credit_limit_total" in got:
                break
        screen.keep(page, "The services of the card")
        if not got:
            words = [ln for ln in _page_text(page).splitlines() if re.search(r"limit|₹", ln, re.I)]
            say("The services page of the SBI card showed no limit. It says: " + mask_digits(" | ".join(words))[:140])
        return got
    except PlaywrightError:
        say("The services of the SBI card did not open, so its limit was not read.")
        return {}


def _from_home(page: Page, say, figures: dict | None = None) -> bool:
    """The home page, down to the CREDIT CARDS tile, and a click on it. False: no such tile.
    `figures` gets what the tile says of the limit."""
    tile = page.locator(TILE).first
    try:
        if not tile.count():
            if not page.locator(HOME).count():
                return False
            say("Going back to the SBI home page…")
            page.locator(HOME).first.click(timeout=10000)
            tile.wait_for(state="attached", timeout=20000)
        say("Going to the credit card on the SBI home page…")
        popups.dismiss(page)
        tile.scroll_into_view_if_needed(timeout=8000)
        page.wait_for_timeout(800)
        if figures is not None:
            figures.update(_read_tile(page, tile, say))
    except PlaywrightError:
        return False
    pages = len(page.context.pages)
    for part in (".card-content", "a:has-text('View Details')"):
        try:
            tile.locator(part).first.click(timeout=8000)
            for _ in range(OPEN_POLLS):
                # YONO's own card page, or the card site: in a new tab or in this one.
                if len(page.context.pages) > pages or CARD_HOST.search(page.url) or page.locator(CARD_COMPONENT).count():
                    return True
                page.wait_for_timeout(500)
        except PlaywrightError:
            continue
    return False


def _open_cards_menu(page: Page) -> bool:
    menu = page.locator(CARDS_MENU)
    if not menu.count():
        return False
    try:
        menu.first.click(timeout=10000)
        page.wait_for_timeout(800)
        return True
    except PlaywrightError:
        return False


def _click_manage(page: Page) -> bool:
    for selector in (MANAGE_CREDIT_CARD, *CREDIT_CARD_FALLBACKS):
        item = page.locator(selector)
        for i in range(min(item.count(), 5)):
            candidate = item.nth(i)
            try:
                if not candidate.is_visible():
                    continue
                candidate.click(timeout=10000)
                return True
            except PlaywrightError:
                continue
    return False


def _confirm_leaving(page: Page) -> None:
    """Click the Continue of a "you are leaving SBI" box, if there is one.
    popups.dismiss() deliberately never clicks Continue or Proceed, so this
    is done here, on this one expected box."""
    for selector in ("dialog[open] button", ".modal.show button", "[role=dialog] button"):
        buttons = page.locator(selector)
        for i in range(min(buttons.count(), 10)):
            button = buttons.nth(i)
            try:
                if not button.is_visible():
                    continue
                label = " ".join((button.inner_text(timeout=1000) or "").split())
            except PlaywrightError:
                continue
            if LEAVING_SITE.match(label):
                try:
                    button.click(timeout=5000)
                except PlaywrightError:
                    continue
                page.wait_for_timeout(2000)
                return


def _page_text(page: Page) -> str:
    try:
        return page.locator("body").inner_text(timeout=5000)
    except PlaywrightError:
        return ""


def _looks_like_the_card(page: Page) -> bool:
    if CARD_HOST.search(page.url):
        return True
    # The tile of the home page prints an available limit too.
    if page.locator(TILE).count() and not page.locator(CARD_COMPONENT).count():
        return False
    return bool(CARD_WORDS.search(_page_text(page)))


def _no_card_linked(page: Page) -> bool:
    """YONO opened its card page and it holds no card."""
    if CARD_HOST.search(page.url) or CARD_WORDS.search(_page_text(page)):
        return False
    if page.locator(NOT_LINKED_LINK).count():
        return True
    return bool(NOT_LINKED_TEXT.search(_page_text(page)))


NOT_LINKED_MESSAGE = (
    "No SBI credit card is linked to your YONO profile, so YONO's card page is empty. "
    "Link it once in YONO (Cards > Manage Credit Card > \"Link Now\"), or put "
    "SBICARD_USERNAME and SBICARD_PASSWORD in .env to read the card from sbicard.com instead."
)


def _settle_card_list(page: Page) -> None:
    """The figures showed; wait for the component under them to stop growing,
    so the transactions are read once the list is whole rather than mid-fill."""
    previous = -1
    for _ in range(12):
        try:
            count = page.locator(f"{CARD_COMPONENT} *").count()
        except PlaywrightError:
            return
        if count and count == previous:
            return
        previous = count
        page.wait_for_timeout(1000)


def _settle(page: Page) -> None:
    try:
        page.wait_for_load_state("domcontentloaded", timeout=30000)
    except PlaywrightError:
        pass
    page.wait_for_timeout(2500)


def open_card(context, page: Page, on_status=None, figures: dict | None = None) -> Page:
    """Click through to the card and return the page it is on — the same one,
    or the tab YONO opened for it. Raises when the link isn't there."""
    popups.dismiss(page)
    if on_status:
        on_status("reading-transactions", "Opening the SBI credit card…")
    before = set(context.pages)
    with keep_new_pages(context):
        if _from_home(page, lambda m: on_status and on_status("reading-transactions", m), figures):
            pass
        elif not _open_cards_menu(page):
            raise FetchError("YONO's Cards menu wasn't there, so the credit card couldn't be opened "
                             f"(page saved to output/{dump(page, config.OUTPUT_DIR, 'cards-menu')}).")
        elif not _click_manage(page):
            raise FetchError("YONO's Cards menu has no \"Manage Credit Card\" link, so the card couldn't be "
                             f"opened (page saved to output/{dump(page, config.OUTPUT_DIR, 'manage-credit-card')}).")

        deadline = time.monotonic() + OPEN_TIMEOUT_S
        card_page = page
        while time.monotonic() < deadline:
            opened = [p for p in context.pages if p not in before and not p.is_closed()]
            if opened:
                if card_page is page:   # first time we see it
                    card_page = opened[-1]
                    install_dialog_guard(card_page)
                    card_page.set_default_timeout(20000)
                    card_page.set_default_navigation_timeout(60000)
                    print(f"The card opened in its own tab: {card_page.url}", flush=True)
                else:
                    card_page = opened[-1]
                _settle(card_page)
            else:
                _settle(card_page)
            _confirm_leaving(card_page)
            if _looks_like_the_card(card_page):
                _settle_card_list(card_page)
                return card_page
            if card_page is page:
                popups.dismiss(page)
            time.sleep(1)

    # Only now, after the full wait, is an empty card page really empty: the
    # "Link Now" bar sits on that page whether or not a card is linked, and
    # the card itself arrives from a later request. Deciding this inside the
    # loop called a card that was still loading "not linked".
    if _no_card_linked(card_page):
        dump(card_page, config.OUTPUT_DIR, "card-not-linked")
        raise ActionNeeded(NOT_LINKED_MESSAGE)
    raise FetchError(f"The credit card page didn't finish loading in {OPEN_TIMEOUT_S} seconds "
                     f"(page saved to output/{dump(card_page, config.OUTPUT_DIR, 'card-from-yono')}).")
