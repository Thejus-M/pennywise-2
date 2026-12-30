"""Client-side-only navigation between HDFC NetBanking pages after login.

Never calls page.goto() — HDFC force-logs-out on any full navigation/reload
(see fetch_savings.py's module docstring for the confirmed error message).
Every function here clicks real in-app <a>/<button> elements, exactly as a
human would, and waits for Angular's SPA router (pushState-style, not a
full page load) to settle before returning.

Real markup (confirmed from captured, authenticated page dumps —
output/debug_savings.html, output/debug_creditcard.html,
output/debug_myaccounts.html, output/debug_cardsummary.html):

  <a routerlink="/my-accounts" href="/retail-app/my-accounts" ...> Accounts </a>

  Clicking "Accounts" lands on /retail-app/my-accounts/list — an account
  tile, not the transactions page directly. The tile has no <a href> at
  all; it's a plain <button> with no routerlink/href (Angular handles the
  click via a bound handler, not a real link):

    <button class="... recent-transaction-btn btn-primary btn-md btn"
            type="button"> Recent Transaction </button>

  <a id="bb-menu-header-cards-button" ngbdropdowntoggle aria-haspopup="menu"
     aria-expanded="false" ...> Cards </a>
  <a routerlink="/manage-cards/card-summary/credit-card"
     href="/retail-app/manage-cards/card-summary/credit-card" ...> Credit Cards </a>

  That lands on a card LIST page (title "Credit Cards"), one
  <bb-credit-card-list-section> per card, not any single card's detail
  view — one more click is needed, on a card tile's "View Summary"
  control (no real href; Angular navigates via a bound click handler).
  Since 2026-11-30 it is a <button>; before that it was an
  <a href="javascript:void(0);">:

    <bb-credit-card-list-section>
      <h3 aria-label="CARD NAME Ending with 1234">CARD NAME</h3>
      <div class="... view-summary-link-section ...">
        <button bbbutton="" type="button" color="link-text" aria-label="... View Summary"> View Summary </button>
      </div>
      ...
      <p class="bb-custom-payment-card__number mb-0">1234 56** **** 1234</p>
      ...
    </bb-credit-card-list-section>
    <bb-credit-card-list-section> ... (one such block per card) ... </bb-credit-card-list-section>

  Only after clicking a tile's "View Summary" does that card's detail
  view (tabs: Overview / Unbilled Transactions / Past Statements) appear:

    <a href="/retail-app/manage-cards/view-cc-summary/overview" aria-posinset="1" ...> Overview </a>
    <a routerlinkactive="active" href="/retail-app/manage-cards/view-cc-summary/unbilled-transactions"
       ...> Unbilled Transactions </a>

Notes:
- None of these nav elements have the responsive d-none/d-md-none-style
  duplication that the transaction-row markup has (that's confirmed real,
  and already handled separately in fetch_creditcard.py) — these selectors
  are each unique per card tile.
- Known gap: confirmed live only for a single card and a single savings
  account. The multi-card loop (`list_creditcard_tiles` /
  `open_creditcard_tile`) is extrapolated from that one confirmed tile's
  markup, not confirmed against a real two-card dump — same
  best-effort/iterate-from-a-debug-dump caveat as `logout()` below, not
  "confirmed from real markup" like the rest of this module. With more
  than one savings account, `goto_savings`'s "Recent Transaction" button
  would similarly need picking a specific tile instead of `.first`.
- All clicks here go through `browser.click_via_js()`, which dispatches
  the click directly on the DOM element via JS rather than a real mouse
  click at screen coordinates (see that function's docstring for why).
- `logout()` (below) is now confirmed from a real captured dump too
  (output/debug_usermenu.html, from a run where the confirm click missed
  its target — see LOGOUT_CONFIRM_BUTTON's comment for what that
  revealed). Still never raises on a mismatch, same as every other
  best-effort fallback here — logging out is cleanup, not worth failing
  a successful fetch over.
"""
from __future__ import annotations

import time

from playwright.sync_api import Page, TimeoutError as PlaywrightTimeoutError

from ..guard import ActionNeeded, FetchError
from . import config, popups
from .browser import click_via_js as _click
from .browser import looks_logged_out

ACCOUNTS_NAV_LINK = 'a[routerlink="/my-accounts"]'
RECENT_TRANSACTION_BUTTON = "button.recent-transaction-btn"
CARDS_MENU_BUTTON = "#bb-menu-header-cards-button"
CREDITCARD_MENU_LINK = 'a[routerlink="/manage-cards/card-summary/credit-card"]'
OVERVIEW_TAB_LINK = 'a[href="/retail-app/manage-cards/view-cc-summary/overview"]'
UNBILLED_TAB_LINK = 'a[href="/retail-app/manage-cards/view-cc-summary/unbilled-transactions"]'
# href confirmed from the tab list itself (see module docstring's "View
# Summary" markup block) — not yet confirmed from a captured dump of the
# tab's own content, unlike Overview/Unbilled Transactions.
PAST_STATEMENTS_TAB_LINK = 'a[href="/retail-app/manage-cards/view-cc-summary/past-statements"]'

# One of these per card on the credit card list page — see module
# docstring's "Known gap" note; confirmed for one card, extrapolated for
# more than one.
CARD_TILE_CONTAINER = "bb-credit-card-list-section"
# Relative to a tile container. HDFC switched this control from <a> to
# <button> (seen 2026-11-30); both are matched in case the old markup returns.
VIEW_SUMMARY_LINK = ".view-summary-link-section a, .view-summary-link-section button"
CARD_NAME_HEADING = "h3"  # relative to a tile container
CARD_NUMBER_SELECTOR = ".bb-custom-payment-card__number"  # relative to a tile container

# Confirmed from a real captured dump (output/debug_usermenu.html, from a
# run where the confirm click missed — see LOGOUT_CONFIRM_BUTTON below).
# bb-user-context-menu-container's dropdown has several menu items whose
# `data-role` attribute is flatly wrong (confirmed: the item with
# data-role="logout" is actually labeled "Tax Services" and routes to
# /tax-services/personal; the real Logout item carries data-role="faqs"
# instead) — data-role can't be trusted here, only the rendered text.
USER_MENU_BUTTON = 'bb-user-context-menu-container button, bb-user-context-menu-container [role="button"]'
LOGOUT_MENU_ITEM = 'button:has-text("Logout"), a:has-text("Logout")'
# The confirm dialog ("Are you sure you want to logout?") is NOT rendered
# inside <bb-logout-confirm-modal> (that's just an always-empty Angular
# component outlet near the trigger) — ng-bootstrap's NgbModal portals
# the real dialog to a standalone <ngb-modal-window> appended at the end
# of <body>, fully decoupled from where the trigger lives in the tree.
# Scoped by its own confirmation text (not e.g. its modal class, which
# the same dump shows is a generic, seemingly-reused
# "safe-deposits-locker-modal" name unrelated to logout) so it can't
# collide with some other modal that happens to be open at the same time.
LOGOUT_CONFIRM_BUTTON = 'ngb-modal-window:has-text("sure you want to logout") button:has-text("Logout")'


def _dump_and_raise(page: Page, filename: str, message: str) -> None:
    config.ensure_output_dir()
    debug_path = config.OUTPUT_DIR / filename
    debug_path.write_text(page.content(), encoding="utf-8")
    raise RuntimeError(f"{message} Dumped the page to {debug_path}.")


def _dump_and_warn(page: Page, filename: str, message: str) -> None:
    config.ensure_output_dir()
    debug_path = config.OUTPUT_DIR / filename
    debug_path.write_text(page.content(), encoding="utf-8")
    print(f"Warning: {message} Dumped the page to {debug_path}.")


def _go(page: Page, url: str, name: str, *clicks) -> None:
    """Clicks (selectors, or one locator) and waits for the page `url`.

    HDFC can take long, or drop a click while the page still draws or a popup
    is up, so this tries three times. It waits for the address only ("commit"):
    the default also waits for the browser's load event, which one hanging
    picture or tracker on HDFC's page holds back."""
    for wait in (20_000, 20_000, 30_000):
        try:
            for c in clicks:
                if isinstance(c, str):
                    _click(page, c)
                else:
                    c.evaluate("el => el.click()", timeout=10_000)
        except PlaywrightTimeoutError:
            pass  # gone: the page may be changing already
        try:
            page.wait_for_url(url, timeout=wait, wait_until="commit")
            return
        except PlaywrightTimeoutError:
            popups.ensure_logged_in_still(page, f"opening {name}")
    raise FetchError(f"HDFC's {name} page did not open after 3 tries. HDFC may be slow now. Try again later.")


def goto_savings(page: Page) -> None:
    """Clicks through to the savings/current account's transaction list."""
    _go(page, "**/my-accounts**", "accounts", ACCOUNTS_NAV_LINK)
    page.wait_for_timeout(1500)  # let Angular finish rendering the destination view

    if "my-accounts/transactions" in page.url:
        return  # already on the account-details view; its transactions tab is active by default

    # Lands on an account tile (/my-accounts/list) — click its "Recent
    # Transaction" button (a plain <button>, not a link — see module
    # docstring) to reach the transactions page.
    if page.locator(RECENT_TRANSACTION_BUTTON).count() == 0:
        _dump_and_raise(
            page,
            "debug_myaccounts.html",
            "Clicked 'Accounts' but landed on an unrecognized intermediate "
            f"page ({page.url!r}) with no {RECENT_TRANSACTION_BUTTON!r} "
            "button — inspect the dump and fix the selector in "
            "src/navigate.py:goto_savings().",
        )

    _go(page, "**/my-accounts/transactions**", "savings transactions", RECENT_TRANSACTION_BUTTON)
    page.wait_for_timeout(1500)


def goto_creditcard_list(page: Page) -> None:
    """Clicks through to the credit card LIST page (one tile per card).
    Does not drill into any specific card — see `open_creditcard_tile()`.
    """
    _go(page, "**/manage-cards/card-summary/credit-card**", "credit cards", CARDS_MENU_BUTTON, CREDITCARD_MENU_LINK)
    page.wait_for_timeout(1500)


def _card_boxes(page: Page):
    """One locator per card, in page order: found by its card number, then the nearest box around
    that number that has its own "View Summary". So two cards inside one list section are two cards
    (seen live: only the first card was read when the section held both)."""
    numbers = page.locator(CARD_NUMBER_SELECTOR)
    boxes, seen = [], set()
    for i in range(numbers.count()):
        n = numbers.nth(i)
        digits = "".join(ch for ch in (n.inner_text() or "") if ch.isdigit())
        box = n.locator("xpath=ancestor::*[.//*[contains(concat(' ', normalize-space(@class), ' '), ' view-summary-link-section ')]][1]")
        if box.count() == 0:
            continue
        key = digits[-4:] if len(digits) >= 4 else f"#{i}"
        if key in seen:
            continue
        seen.add(key)
        boxes.append(box.first)
    if boxes:
        return boxes
    tiles = page.locator(CARD_TILE_CONTAINER)
    return [tiles.nth(i) for i in range(tiles.count())]


def list_creditcard_tiles(page: Page) -> list[dict]:
    """From the credit card list page, returns one entry per card tile —
    {"name": <heading text, or "">, "last4": <digits, or "">} — in
    document order (the same order `open_creditcard_tile()`'s index
    refers to). Best-effort for more than one card — see module
    docstring's "Known gap" note.
    """
    tiles = page.locator(CARD_TILE_CONTAINER)
    # The tiles appear before their card numbers are filled in (the numbers
    # arrive with a second request), so wait until every tile shows at least
    # four digits, for up to 25 seconds, before reading.
    deadline = time.monotonic() + 25
    numbers = page.locator(CARD_NUMBER_SELECTOR)
    while time.monotonic() < deadline:
        count = numbers.count()
        if (count or tiles.count()) and count >= tiles.count() and all(
                len("".join(ch for ch in numbers.nth(i).inner_text() if ch.isdigit())) >= 4 for i in range(count)):
            break
        page.wait_for_timeout(500)
    result = []
    for tile in _card_boxes(page):
        name_el = tile.locator(CARD_NAME_HEADING)
        name = name_el.first.inner_text().strip() if name_el.count() > 0 else ""

        last4 = ""
        number_el = tile.locator(CARD_NUMBER_SELECTOR)
        if number_el.count() > 0:
            digits = "".join(ch for ch in number_el.first.inner_text() if ch.isdigit())
            last4 = digits[-4:] if len(digits) >= 4 else ""

        result.append({"name": name, "last4": last4})
    return result


def open_creditcard_tile(page: Page, index: int) -> None:
    """From the credit card list page, drills into tile `index`'s "View
    Summary" link and lands on that card's detail view (whichever tab is
    the default — use `open_overview_tab()` / `open_unbilled_tab()` to
    reach a specific one explicitly). Caller must call
    `goto_creditcard_list()` again before opening another tile — there's
    no "back" (see fetch_savings.py docstring for why: HDFC force-logs-
    out on any back/reload).
    """
    tiles = page.locator(CARD_TILE_CONTAINER)
    if tiles.count() == 0:
        _dump_and_raise(
            page,
            "debug_cardsummary.html",
            f"open_creditcard_tile: no {CARD_TILE_CONTAINER!r} found on "
            f"{page.url!r} — inspect the dump and fix the selector in "
            "src/navigate.py.",
        )

    boxes = _card_boxes(page)
    tile = boxes[index] if index < len(boxes) else tiles.nth(index)
    link = tile.locator(VIEW_SUMMARY_LINK)
    if link.count() == 0:
        _dump_and_raise(
            page,
            "debug_cardsummary.html",
            f"open_creditcard_tile: tile {index} has no {VIEW_SUMMARY_LINK!r} "
            "— inspect the dump and fix the selector in src/navigate.py.",
        )

    _go(page, "**/view-cc-summary**", "card summary", link.first)
    page.wait_for_timeout(1500)


def open_overview_tab(page: Page) -> None:
    """Clicks the card detail view's "Overview" tab explicitly (don't
    assume it's already active — same defensive approach as
    `open_unbilled_tab()`). Never raises: the billing-cycle info read
    from this tab (`fetch_creditcard_overview()`) is best-effort already;
    if the tab itself can't be found, that function just gets called on
    whatever tab is showing and comes back mostly empty, rather than
    failing the whole run.
    """
    if page.locator(OVERVIEW_TAB_LINK).count() == 0:
        _dump_and_warn(
            page,
            "debug_cardsummary.html",
            f"open_overview_tab: no {OVERVIEW_TAB_LINK!r} found on "
            f"{page.url!r}.",
        )
        return
    _go(page, "**/view-cc-summary/overview**", "card overview", OVERVIEW_TAB_LINK)
    page.wait_for_timeout(1500)


def open_unbilled_tab(page: Page) -> None:
    """Clicks the card detail view's "Unbilled Transactions" tab
    explicitly (don't assume it's already active — the page may be on
    Overview, or wherever it defaults to)."""
    if page.locator(UNBILLED_TAB_LINK).count() == 0:
        _dump_and_raise(
            page,
            "debug_cardsummary.html",
            "Reached a card detail view but couldn't find the "
            f"'Unbilled Transactions' tab ({UNBILLED_TAB_LINK!r}) — "
            "inspect the dump and fix the selector in src/navigate.py.",
        )

    _go(page, "**/view-cc-summary/unbilled-transactions**", "card's unbilled payments", UNBILLED_TAB_LINK)
    # The sub-tab and its table are waited for by open_settled_tab().


# The Unbilled view's two sub-tabs are plain <button>s. Matched on the exact
# label: a :has-text("Settled") match would also hit "Unsettled".
SETTLED_TAB_BUTTON = 'bb-credit-card-unbilled-tabs button:has(span:text-is("Settled"))'
UNSETTLED_TAB_BUTTON = 'bb-credit-card-unbilled-tabs button:has(span:text-is("Unsettled"))'


# HDFC's own fault page inside a tab ("Sorry! It's not you, it's the system.", 2026-12-08).
UNAVAILABLE = "bb-alert-ui:has-text('temporarily unavailable'), :text('temporarily unavailable')"


def _switch_sub_tab(page: Page, selector: str, label: str, ready: str) -> bool:
    """Clicks a sub-tab, then waits until it is the active one and its
    table (or its empty-state alert) shows. False if the tab isn't there.
    HDFC's "temporarily unavailable" gets one more try through the other
    sub-tab, then a FetchError: it costs this card only, not the run."""
    if page.locator(selector).count() == 0:
        return False
    other = UNSETTLED_TAB_BUTTON if selector == SETTLED_TAB_BUTTON else SETTLED_TAB_BUTTON
    for attempt in (1, 2):
        _click(page, selector)
        timed_out = False
        try:
            page.wait_for_function(
                """label => [...document.querySelectorAll('bb-credit-card-unbilled-tabs button')]
                    .some(b => b.classList.contains('active') && b.innerText.trim() === label)""",
                arg=label, timeout=15_000)
            page.wait_for_selector(f"{ready}, {UNAVAILABLE}", timeout=20_000)
        except PlaywrightTimeoutError:
            timed_out = True
        # checked even when "ready": the fault is also a bb-alert-ui, which read as "no rows"
        if page.locator(UNAVAILABLE).count() == 0:
            if timed_out:
                _dump_and_raise(page, f"debug_{label.lower()}_tab.html",
                                f"The card's {label} tab didn't open (or its table never showed).")
            return True
        if attempt == 1:
            page.wait_for_timeout(5_000)
            if page.locator(other).count():
                _click(page, other)
                page.wait_for_timeout(2_000)
    raise FetchError(f"HDFC says its {label} page is temporarily unavailable. Try again later.")


def open_settled_tab(page: Page) -> None:
    """Shows the Unbilled view's "Settled" sub-tab. The view doesn't always
    open on it (a live run stayed on "Unsettled" and read 0 settled rows),
    so it is always clicked and checked."""
    from .fetch_creditcard import NO_SETTLED_TRANSACTIONS_SELECTOR, ROW_SELECTOR
    if not _switch_sub_tab(page, SETTLED_TAB_BUTTON, "Settled", f"{ROW_SELECTOR}, {NO_SETTLED_TRANSACTIONS_SELECTOR}"):
        # Older layout without sub-tabs: the Settled table shows directly.
        page.wait_for_selector(f"{ROW_SELECTOR}, {NO_SETTLED_TRANSACTIONS_SELECTOR}", timeout=20_000)


def open_unsettled_tab(page: Page) -> bool:
    """Shows the "Unsettled" sub-tab (recent card spends not yet settled).
    Returns False if this card's view has no such tab."""
    from .fetch_creditcard import UNSETTLED_ROW_SELECTOR
    return _switch_sub_tab(page, UNSETTLED_TAB_BUTTON, "Unsettled",
                           f"{UNSETTLED_ROW_SELECTOR}, bb-credit-card-unbilled-unsettled-transactions bb-alert-ui")


def open_past_statements_tab(page: Page) -> bool:
    """Clicks the card detail view's "Past Statements" tab — not yet used
    for real field extraction, only to capture what it shows (see
    fetch_creditcard.dump_past_statements()): HDFC's Overview tab has no
    bill-generation-date or due-date field, and a statement list is the
    most likely place those actually live. Never raises (best-effort,
    exploratory) — returns False instead of True if the tab can't be
    found/clicked, so the caller can skip the dump rather than capturing
    a stale page."""
    if page.locator(PAST_STATEMENTS_TAB_LINK).count() == 0:
        _dump_and_warn(
            page,
            "debug_cardsummary.html",
            f"open_past_statements_tab: no {PAST_STATEMENTS_TAB_LINK!r} "
            f"found on {page.url!r}.",
        )
        return False
    try:
        _go(page, "**/view-cc-summary/past-statements**", "past statements", PAST_STATEMENTS_TAB_LINK)
    except ActionNeeded:
        raise
    except FetchError:
        return False
    page.wait_for_timeout(1500)
    return True


def logout(page: Page) -> None:
    """Opens the user menu, clicks Logout, confirms the logout modal.
    Confirmed from real captured markup (see module docstring and
    LOGOUT_CONFIRM_BUTTON's comment above). Never raises: logging out is
    a cleanup step after a successful fetch, not worth failing the whole
    run over. If any step doesn't match, it dumps output/debug_usermenu.html
    and prints a warning so
    the selectors here can be fixed from real markup, the same way every
    other navigation step in this module was fixed.
    """
    try:
        if page.locator(USER_MENU_BUTTON).count() == 0:
            _dump_and_warn(
                page,
                "debug_usermenu.html",
                f"logout: no user-menu button found ({USER_MENU_BUTTON!r}).",
            )
            return
        _click(page, USER_MENU_BUTTON, timeout=5_000)

        if page.locator(LOGOUT_MENU_ITEM).count() == 0:
            _dump_and_warn(
                page,
                "debug_usermenu.html",
                f"logout: user menu opened but no Logout item found ({LOGOUT_MENU_ITEM!r}).",
            )
            return
        _click(page, LOGOUT_MENU_ITEM, timeout=5_000)
        page.wait_for_timeout(500)

        if page.locator(LOGOUT_CONFIRM_BUTTON).count() > 0:
            _click(page, LOGOUT_CONFIRM_BUTTON, timeout=5_000)

        page.wait_for_timeout(1500)
        if looks_logged_out(page):
            print("Logged out.")
        else:
            _dump_and_warn(
                page,
                "debug_usermenu.html",
                f"logout: clicked through but page doesn't look logged out ({page.url!r}).",
            )
    except Exception as exc:
        _dump_and_warn(page, "debug_usermenu.html", f"logout failed: {exc}")
