"""Scrapes the savings/current account transaction table.

IMPORTANT: this never calls page.goto() on an authenticated page. HDFC's
NetBanking force-logs-out on any full navigation/reload after login (its
own error page says so verbatim: "You are logged out because refresh/back
button is disabled on NetBanking!") — confirmed from a real captured debug
dump. So the caller (main.py) must get the user to click into this page
themselves first; this function only reads whatever is already on screen.

Real markup (confirmed from a captured, authenticated page dump — this is
NOT a <table>, it's a Backbase accordion list):

  <bb-transactions-wrapper>
    <div class="accordion-item" id="transaction_panel_0">
      ...
      <div id="transaction-date-0">01 Sept 2026</div>
      <div id="transaction-info-0">
        <div>UPI-SOME MERCHANT-...</div>
        <div class="bb-subheader ...">Ref. no. 000000000000</div>
      </div>
      <span id="transaction-amount-type" class="d-none">Debit</span>
      <div id="transaction-amount-0">
        <div class="me-2 d-inline-block credit-sign"
             style="background-image: url(&quot;assets/.../credit-icon.svg&quot;);"> &nbsp;</div>
        <bb-custom-amount-ui>...₹100.00...</bb-custom-amount-ui>
        <div class="closing-balance">Closing balance ...₹1,000.00...</div>
      </div>
    </div>

Notes:
- CONFIRMED BUG, now worked around: the hidden `<span
  id="transaction-amount-type" class="d-none">` is NOT a reliable Dr/Cr
  signal — in two separate real captured dumps it read "Debit" on every
  single row, including rows an actually-visible icon on the same page
  (see below) shows as a credit. It isn't scraper misreading it
  (confirmed: both `.inner_text()` and `.text_content()` return the same
  literal "Debit" string for it — the markup itself always says that),
  it's dead/unbound Angular markup on HDFC's own page. Never used for
  direction any more — see `_extract_row()`.
- The REAL, correctly-varying Dr/Cr signal lives on the little icon next
  to the amount instead: a `<div class="... credit-sign">` or `<div
  class="... debit-sign">`, whose `background-image` also points at
  `credit-icon.svg`/`debit-icon.svg` — same two-icon-class idiom
  `fetch_creditcard.py` already reads correctly for credit cards (that
  one's `<img alt="debit icon">`), confirming this was the right kind of
  signal to use all along, just in the wrong place for savings rows.
- The date/info/amount ids are numbered per row, but the dead Debit/
  Credit `<span>` (and, confirmed the same way, the credit-sign/
  debit-sign div) reuses the same literal id/class pattern on every row
  (an Angular templating quirk) — scoping the locator to each row
  element still finds the right one since Playwright searches
  descendants only.
- The amount div also contains the running "Closing balance" as a second
  amount — split on that label's text before parsing to avoid picking it
  up by mistake.
- Older history lives behind real page-numbered pagination (confirmed
  real markup: <ngb-pagination>, "Showing 1 - 10 of 20 Transactions"),
  not infinite scroll. The "Next" page-link is a plain <a href=""> whose
  Angular (click) handler changes pages without a real navigation —
  <li class="page-item disabled"> wraps it once there's no next page.
"""
from __future__ import annotations

import re
import time

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Page, TimeoutError as PlaywrightTimeoutError

from . import config
from ..guard import FetchError
from .browser import click_via_js
from .parse_rows import make_row_id, parse_balance, parse_date

ROW_SELECTOR = "bb-transactions-wrapper .accordion-item"
ACCOUNT_NUMBER_SELECTOR = "bb-common-mask-account-number span[role='heading']"
NEXT_PAGE_LINK = 'li.page-item:not(.disabled) a[aria-label="Next"]'
MAX_PAGES = 60  # safety cap; 90 days of history is nowhere near this many pages



_BALANCE_LABEL = "Closing balance"


def balance_from_rows(rows: list[dict]) -> float | None:
    """The account's current balance from the rows on screen, newest first
    (each as `_extract_row()` returns it). The newest row's "Closing
    balance" when it has one. A row HDFC has only just posted can show no
    closing balance yet (seen 2026-11-30: a ₹500.00 transfer that emptied
    the account, with the balance still read as ₹500.00): then the
    balance is the first older row's closing balance plus the newer rows'
    own amounts. None when no row has a balance, or a newer row's amount or
    direction can't be read (a guess would be worse than the saved one)."""
    newer = 0.0
    for row in rows:
        closing = parse_balance(row.get("closing_balance_text", ""))
        if closing is not None:
            return round(closing + newer, 2)
        amount = parse_balance(row.get("amount_text", ""))
        direction = row.get("dr_cr_text", "")
        if amount is None or direction not in ("Credit", "Debit"):
            return None
        newer += abs(amount) if direction == "Credit" else -abs(amount)
    return None


def fetch_savings_balance(page: Page) -> float | None:
    """Reads the current account balance off the transaction rows on the
    page already showing (no pagination walk): the newest row's "Closing
    balance", or worked back from the first row that has one (see
    `balance_from_rows()`). Returns None if there are no rows or no row
    shows a closing balance (e.g. HDFC changes the markup)."""
    # The rows draw a moment after the page opens. Read too early, no row was there and the old balance
    # was kept (three fetches on 2026-11-30): wait for the first row, as fetch_savings_rows does.
    try:
        page.wait_for_selector(ROW_SELECTOR, timeout=15_000)
    except PlaywrightTimeoutError:
        return None
    items = page.locator(ROW_SELECTOR)
    rows = []
    for i in range(items.count()):
        row = _extract_row(items.nth(i))
        rows.append(row)
        if row["closing_balance_text"]:
            break
    return balance_from_rows(rows)


def fetch_savings_last4(page: Page) -> str:
    """Reads the masked account number shown on the transactions page, e.g.
    '**** **** **12 34' -> '1234'. Returns '' if not found."""
    locator = page.locator(ACCOUNT_NUMBER_SELECTOR)
    if locator.count() == 0:
        return ""
    digits = "".join(ch for ch in locator.first.inner_text() if ch.isdigit())
    return digits[-4:] if len(digits) >= 4 else ""


def fetch_savings_rows(
    page: Page,
    *,
    last4: str = "",
    existing_ids: set[str] | None = None,
    cutoff_date: str | None = None,
    known_stop_before: str | None = None,
) -> list[dict]:
    """Scrapes the transaction list starting on whatever page is currently
    visible, then walks forward through HDFC's page-numbered pagination
    collecting further pages, stopping as soon as any of these is true:
      - a row older than `cutoff_date` (ISO 'YYYY-MM-DD') is reached —
        rows are newest-first, so everything after it is older too;
      - a row whose id (computed the same way normalize_row() would,
        using `last4`) is already in `existing_ids` — meaning this and
        everything after it was already fetched on a previous run;
      - there's no next page.
    Caller must have already navigated here via a real in-app click.
    """
    existing_ids = existing_ids or set()

    all_raw: list[dict] = []

    for page_number in range(1, MAX_PAGES + 1):
        items = page.locator(ROW_SELECTOR)
        try:
            items.first.wait_for(state="attached", timeout=20_000)
        except PlaywrightTimeoutError:
            pass
        count = items.count()

        if count == 0:
            config.ensure_output_dir()
            debug_path = config.OUTPUT_DIR / "debug_savings.html"
            debug_path.write_text(page.content(), encoding="utf-8")
            # An empty list on page 1 is either no transactions at all or a
            # changed page; saying "0 new" would hide the second case.
            raise FetchError(
                f"No savings transactions were found on page {page_number} "
                f"(page saved to output/{debug_path.name})."
            )

        stop = False
        for i in range(count):
            raw = _extract_row(items.nth(i))

            try:
                date_iso = parse_date(raw["date_text"])
            except ValueError:
                date_iso = None
            if cutoff_date and date_iso and date_iso < cutoff_date:
                stop = True
                break

            row_id = make_row_id(
                raw["date_text"], raw["description_text"], raw["amount_text"],
                raw["dr_cr_text"], last4,
            )
            if row_id in existing_ids:
                # Rows are listed by transaction date, but post late (card
                # spends settle days later), so a new row can sit below a
                # saved one. With `known_stop_before` (ISO date), saved rows
                # are skipped and the walk only stops at a saved row older
                # than it. Without it: stop at the first saved row.
                if known_stop_before is None or (date_iso and date_iso < known_stop_before):
                    stop = True
                    break
                continue

            all_raw.append(raw)

        if stop:
            break

        next_link = page.locator(NEXT_PAGE_LINK)
        if next_link.count() == 0:
            break  # no more pages

        before = items.first.inner_text()
        click_via_js(page, NEXT_PAGE_LINK)
        _wait_for_new_page(page, before)
    else:
        print(f"Stopped after {MAX_PAGES} pages; older savings rows weren't read.")

    return all_raw


def _wait_for_new_page(page: Page, before: str, timeout_s: float = 30) -> None:
    """Waits until the first row differs from `before`: a fixed sleep let a
    slow page be read twice and the next one skipped. Polls from Python so
    it also works when Next is a full page load."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        try:
            rows = page.locator(ROW_SELECTOR)
            if rows.count() and rows.first.inner_text(timeout=2000) != before:
                return
        except PlaywrightError:
            pass  # mid-navigation
        time.sleep(0.25)
    raise FetchError("The next page of savings transactions didn't load.")


def _extract_row(item) -> dict:
    date_text = item.locator('div[id^="transaction-date-"]').first.inner_text().strip()

    info_text = item.locator('div[id^="transaction-info-"]').first.inner_text().strip()
    description_text = info_text.splitlines()[0].strip() if info_text else ""

    amount_container_text = item.locator('div[id^="transaction-amount-"]').first.inner_text()
    amount_text = amount_container_text.split(_BALANCE_LABEL)[0].strip()
    # The same container carries the running balance after this transaction
    # ("… Closing balance ₹1,000.00"). fetch_savings_balance reads it off
    # the newest row for the account's current balance; kept per row as well
    # so every transaction can show the balance it left behind, and so a
    # fetch can check the chain against its own amounts.
    closing_balance_text = (amount_container_text.split(_BALANCE_LABEL, 1)[1].strip()
                            if _BALANCE_LABEL in amount_container_text else "")

    # The hidden `transaction-amount-type` span is NOT used — confirmed
    # from two real captured dumps that it reads the literal string
    # "Debit" on every single row regardless of actual direction (see
    # module docstring). The real signal is the credit-sign/debit-sign
    # icon rendered right next to the amount, which varies correctly per
    # row in both dumps — same credit-icon.svg/debit-icon.svg idiom
    # fetch_creditcard.py already reads correctly via its `<img alt="...
    # icon">`, just via a CSS class here instead of an alt attribute.
    sign_icon = item.locator(
        'div[id^="transaction-amount-"] .credit-sign, '
        'div[id^="transaction-amount-"] .debit-sign'
    )
    if sign_icon.count() > 0:
        icon_class = sign_icon.first.get_attribute("class") or ""
        dr_cr_text = "Credit" if "credit-sign" in icon_class else "Debit"
    else:
        dr_cr_text = ""

    return {
        "date_text": date_text,
        "description_text": description_text,
        "amount_text": amount_text,
        "dr_cr_text": dr_cr_text,
        "closing_balance_text": closing_balance_text,
    }
