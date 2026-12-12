"""Scrapes the credit card statement table. Same no-goto()/manual-click
approach as fetch_savings.py — see its docstring for why.

Real markup (confirmed from a captured, authenticated page dump of the
"Card Summary" page's "Unbilled Transactions" -> "Settled" tab — a real
<table>, not the div-grid this used to target). HDFC renders the same
rows twice for responsive layout (once as a "d-none d-md-table" desktop
<tr>, once as a "d-table d-md-none" mobile-card <tr> with a totally
different cell structure) — the selector below must pin to the desktop
variant only, or it double-counts rows and chokes on the mobile ones'
mismatched column count:

  <table aria-label="Settled transactions table">
    <tbody>
      <tr class="d-none d-md-table w-100 table-data-row ...">
        <td class="pt-3 px-3 align-top"><!----></td>                 <!-- 0: checkbox, empty -->
        <td class="py-3 px-2 align-top date-font"><span> 01 Oct 2026</span></td>  <!-- 1: date -->
        <td class="py-3 px-2 align-top">
          <div><span bbtexttruncate=""> Upi-Some Shop </span></div>        <!-- 2: details -->
        </td>
        <td class="... text-end"><bb-custom-amount-ui>...₹100.00...</bb-custom-amount-ui></td>  <!-- 3: amount -->
        <td class="p-0 align-top"><img alt="debit icon" .../></td>               <!-- 4: dr/cr icon -->
      </tr>

Notes:
- Debit/credit isn't a text label here, it's the icon's `alt` attribute
  ("debit icon" / "credit icon") — parse_amount() matches "debit"/"credit"
  as whole words case-insensitively, so passing the alt text straight
  through works.
- This is the "Settled" sub-tab only (there's also an "Unsettled" one);
  not scraped here. Rows load via infinite scroll — only what's already
  rendered on screen is read, same "whatever's visible" approach as
  fetch_savings.py.
- The masked card number isn't present on this Card Summary / Unbilled
  Transactions page at all — it's read earlier, per-card, from the
  credit card LIST page's tiles (see `navigate.list_creditcard_tiles()`)
  and passed in here as `last4`, since there can be more than one card.
- Older rows load via a real infinite-scroll container (confirmed
  markup: <bb-infinite-scroll-ui> wrapping a `.infinite-scroll-wrapper`
  div with `tabindex="0"`) — scrolling that div to its bottom triggers
  Angular to append more rows; there's no page-numbered pagination here.
- Above the table, a "Total Spent" / "Total Credited" summary (confirmed
  real markup — see `fetch_creditcard_summary()`):

    <div class="card-overview ...">
      <span class="bb-subtitle info-text-color">Total Spent</span>
      <bb-custom-amount-ui>...₹1,000.00...</bb-custom-amount-ui>
    </div>

- `fetch_creditcard_overview()` reads billing-cycle info from the card's
  Overview tab — confirmed real markup (captured from two cards):

    <div class="col-12">
      <label for="unbilled-amount">Unbilled Amount ...</label>
      <div class="bb-stack align-items-center">
        <p><bb-custom-amount-ui>...₹1,000.00...</bb-custom-amount-ui></p>
        <p><a ...>View Transactions</a></p>
      </div>
    </div>
    <div class="col-12">
      <label for="total-outstanding-amount">Total Outstanding ...</label>
      <div class="bb-stack align-items-center">
        <p id="total-outstanding-amount"><bb-custom-amount-ui>...(amount, a
          leading <span class="sign">-</span> if in credit)...</bb-custom-amount-ui></p>
      </div>
    </div>
    <div class="col-12">
      <label for="upcoming-payment-label">Upcoming Payment</label>
      <span class="ms-2"><bb-badge-ui><span class="badge ...">Fully Paid</span></bb-badge-ui></span>
      <p id="upcoming-payment"><bb-custom-amount-ui>...₹0.00...</bb-custom-amount-ui></p>
    </div>
    ...
    <div class="last-payment-made ...">
      <p class="bb-subtitle">
        <span>Last Payment: </span><span><bb-custom-amount-ui>...₹1,000.00...</bb-custom-amount-ui></span>
        <span> on </span><span> 1st Sept 2026 </span>
      </p>
    </div>

  Note: "Unbilled Amount" here and "Total Spent" on the Unbilled
  Transactions page (above) are the same figure — confirmed identical
  on both cards. "Unbilled Amount" is the more reliable of the two: it's
  always rendered (even as ₹0.00), whereas the "Total Spent" summary
  card only renders when there's at least one settled transaction (on
  a card that had none this cycle, "Total Spent" was
  simply absent while "Unbilled Amount" still showed ₹0.00) — so
  `spent_this_cycle` in the final result prefers "Unbilled Amount",
  falling back to "Total Spent" only if that's somehow missing.
  No due-date/statement-date field was found anywhere on either card's
  Overview tab — both cards currently show "Upcoming Payment" as ₹0.00
  with no bill due, so it's unconfirmed whether/where a due date would
  appear once a bill with a nonzero amount is outstanding.
"""
from __future__ import annotations

import re

from playwright.sync_api import Page, TimeoutError as PlaywrightTimeoutError

from . import config
from ..guard import FetchError
from . import fetch_savings
from .parse_rows import make_row_id, parse_date

ROW_SELECTOR = 'table[aria-label="Settled transactions table"] tr.table-data-row.d-md-table'
INFINITE_SCROLL_CONTAINER = ".infinite-scroll-wrapper"
MAX_SCROLLS = 80  # safety cap; 90 days of history is nowhere near this many scrolls

# Confirmed real markup (captured from a card, which had no
# settled transactions this billing cycle): when there's nothing to show,
# the table doesn't render at all — an info alert does instead:
#   <bb-alert-ui modifier="info">...<p>You've got no settled transactions
#   yet!</p>...</bb-alert-ui>
# A legitimate empty state, not a selector mismatch — must be checked
# before treating `count == 0` as something to warn/dump about.
NO_SETTLED_TRANSACTIONS_SELECTOR = 'bb-alert-ui:has-text("no settled transactions")'

_LAST_PAYMENT_RE = re.compile(r"Last Payment:\s*(.+?)\s+on\s+(.+)", re.IGNORECASE)


def _scroll_for_more(page: Page, before_count: int) -> bool:
    """Scrolls the infinite-scroll container to its bottom and waits for
    more rows to load. Returns False if there's no such container, or no
    new rows appeared (end of data)."""
    container = page.locator(INFINITE_SCROLL_CONTAINER)
    if container.count() == 0:
        return False

    container.first.evaluate(
        "el => { el.scrollTop = el.scrollHeight; "
        "el.dispatchEvent(new Event('scroll')); }"
    )
    try:
        page.wait_for_function(
            "([sel, before]) => document.querySelectorAll(sel).length > before",
            arg=[ROW_SELECTOR, before_count],
            timeout=5000,
        )
        return True
    except PlaywrightTimeoutError:
        return False


def fetch_creditcard_rows(
    page: Page,
    *,
    last4: str = "",
    existing_ids: set[str] | None = None,
    cutoff_date: str | None = None,
    known_stop_before: str | None = None,
) -> list[dict]:
    """Scrapes credit card statement rows, scrolling HDFC's infinite-scroll
    container to load further rows, stopping as soon as any of these is
    true:
      - a row older than `cutoff_date` (ISO 'YYYY-MM-DD') is reached —
        rows are newest-first, so everything after it is older too;
      - a row whose id (computed the same way normalize_row() would,
        using `last4`) is already in `existing_ids` — meaning this and
        everything after it was already fetched on a previous run;
      - scrolling loads no new rows (end of data).
    Caller must have already navigated here via a real in-app click —
    never page.goto() here (see fetch_savings.py docstring).
    """
    existing_ids = existing_ids or set()
    rows = page.locator(ROW_SELECTOR)
    count = rows.count()

    if count == 0:
        if page.locator(NO_SETTLED_TRANSACTIONS_SELECTOR).count() > 0:
            print("No settled transactions this cycle for this card.")
            return []

        config.ensure_output_dir()
        debug_path = config.OUTPUT_DIR / "debug_creditcard.html"
        debug_path.write_text(page.content(), encoding="utf-8")

        # Neither rows nor HDFC's "no settled transactions" message: the
        # wrong tab or changed markup. Reporting 0 rows here would silently
        # skip the card (it did once), so stop instead.
        if page.locator(fetch_savings.ROW_SELECTOR).count() > 0:
            raise FetchError(
                "No credit card rows found, and this looks like the savings "
                "account page — the card page wasn't reached."
            )
        raise FetchError(
            "The card's Settled transactions table wasn't found "
            f"(page saved to output/{debug_path.name})."
        )

    all_raw: list[dict] = []
    processed = 0

    for _ in range(MAX_SCROLLS):
        rows = page.locator(ROW_SELECTOR)
        count = rows.count()

        stop = False
        for i in range(processed, count):
            raw = _extract_row(rows.nth(i))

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
            # a row saved while the page showed no debit/credit mark has the id of an empty mark
            plain = make_row_id(raw["date_text"], raw["description_text"], raw["amount_text"], "", last4)
            if row_id in existing_ids or plain in existing_ids:
                # Rows are listed by transaction date, but post late (card
                # spends settle days later), so a new row can sit below a
                # saved one. With `known_stop_before` (ISO date), saved rows
                # are skipped and the walk only stops at a saved row older
                # than it. Without it: stop at the first saved row.
                if known_stop_before is None or (date_iso and date_iso < known_stop_before):
                    stop = True
                    break
                processed += 1
                continue

            all_raw.append(raw)
            processed += 1

        if stop:
            break

        if not _scroll_for_more(page, count):
            break  # no infinite-scroll container, or no new rows loaded

    return all_raw


def fetch_creditcard_summary(page: Page) -> dict:
    """Reads the 'Total Spent' / 'Total Credited' summary cards shown
    above the Settled transactions table (confirmed real markup — see
    module docstring). Returns raw displayed text (e.g. '₹1,000.00'),
    or "" for whichever isn't found."""

    def _amount_near(label: str) -> str:
        container = page.locator(".card-overview", has_text=label)
        if container.count() == 0:
            return ""
        amt = container.first.locator("bb-custom-amount-ui")
        return amt.first.inner_text().strip() if amt.count() > 0 else ""

    return {
        "spent_this_cycle": _amount_near("Total Spent"),
        "credited_this_cycle": _amount_near("Total Credited"),
    }


def _col12_block(page: Page, label_text: str):
    """Finds the <label> containing `label_text` and returns its
    surrounding .col-12 block (or its immediate parent, as a fallback) —
    the shared container that also holds that section's amount/badge.
    Returns None if no such label exists."""
    label = page.locator("label", has_text=label_text)
    if label.count() == 0:
        return None
    block = label.first.locator(
        "xpath=ancestor::div[contains(concat(' ', normalize-space(@class), ' '), ' col-12 ')][1]"
    )
    if block.count() == 0:
        block = label.first.locator("xpath=..")
    return block.first


def _amount_near_label(page: Page, label_text: str) -> str:
    block = _col12_block(page, label_text)
    if block is None:
        return ""
    amt = block.locator("bb-custom-amount-ui")
    return amt.first.inner_text().strip() if amt.count() > 0 else ""


# The "Outstanding Summary" accordion, the second block on the Overview tab:
# how the total splits into the bill already generated, what has been paid
# against it, and the spend that becomes next month's bill. Anchored on the
# accordion's own arialabel so one card's block can't be read off another's.
_OUTSTANDING_ROWS = ("bb-credit-card-accordion-card[arialabel='Outstanding Summary'] "
                     ".outstanding-summary div.row")
# Matched as lowercase substrings of the row's label column.
_OUTSTANDING_LABELS = (
    ("last_statement_amount", "last statement amount"),
    ("unbilled_credits", "credits (unbilled)"),
    ("unbilled_purchases", "purchases and other debits"),
    ("unsettled_amount", "loans and/or unsettled"),
)


def _clean(text: str | None) -> str:
    """Collapse the markup's non-breaking spaces and line breaks."""
    return " ".join((text or "").replace("\xa0", " ").split())


def _outstanding_summary(page: Page) -> dict:
    """The four rows of the Outstanding Summary block, as display strings:
    "₹1,000.00" and, for a credit, "- ₹500.00" (the minus is a separate
    span before the amount, so reading the whole value column keeps it).
    They add up: last statement - credits + purchases + unsettled = Total
    Outstanding. A row that isn't there stays "", like every other field
    here. Reads text_content, not inner_text: the accordion ships collapsed,
    and a hidden element's inner_text is empty."""
    found = {key: "" for key, _ in _OUTSTANDING_LABELS}
    rows = page.locator(_OUTSTANDING_ROWS)
    for i in range(min(rows.count(), 12)):
        columns = rows.nth(i).locator("xpath=./div")
        if columns.count() < 2:
            continue
        label = _clean(columns.nth(0).text_content()).lower()
        for key, needle in _OUTSTANDING_LABELS:
            if needle in label and not found[key]:
                found[key] = _clean(columns.nth(1).text_content())
    return found


# The card's limit, from two places on the Overview tab: the available
# figure printed on the card visual itself, and the total in the "Credit
# Limit" accordion's header. Both cards of this account report the same two
# numbers — the limit is one shared pool, not one limit each (confirmed:
# total minus available equals the two cards' outstanding added together).
_AVAILABLE_LIMIT = ".bb-custom-payment-card p.available-limit bb-custom-amount-ui"
_CREDIT_LIMIT_TOTAL = ".card-detail-credit-limit bb-custom-amount-ui"


def _limits(page: Page) -> dict:
    """{"credit_limit_total": "₹1,00,000.00", "available_limit": "₹90,000.00"},
    either value "" when its element isn't on the page. text_content for the
    same reason as the Outstanding Summary block: these accordions render
    collapsed."""
    out = {}
    for key, selector in (("credit_limit_total", _CREDIT_LIMIT_TOTAL),
                          ("available_limit", _AVAILABLE_LIMIT)):
        found = page.locator(selector)
        out[key] = _clean(found.first.text_content()) if found.count() else ""
    return out


def _badge_near_label(page: Page, label_text: str) -> str:
    block = _col12_block(page, label_text)
    if block is None:
        return ""
    badge = block.locator("bb-badge-ui .badge")
    return badge.first.inner_text().strip() if badge.count() > 0 else ""


def _last_payment(page: Page) -> tuple[str, str]:
    container = page.locator(".last-payment-made")
    if container.count() == 0:
        return "", ""
    text = " ".join(container.first.inner_text().split())  # collapse whitespace/newlines
    match = _LAST_PAYMENT_RE.search(text)
    if not match:
        return "", ""
    return match.group(1).strip(), match.group(2).strip()


def fetch_creditcard_overview(page: Page, debug_suffix: str = "") -> dict:
    """Scrapes billing-cycle info from the card's Overview tab — confirmed
    real markup (see module docstring): "Total Outstanding", "Unbilled
    Amount", "Upcoming Payment" (with a status badge), and the "Last
    Payment: ₹X on DATE" line. Always dumps the page (not just on
    failure), so a gap — e.g. HDFC wording a field differently for a
    card state not yet observed, like an actual overdue bill — can be
    fixed from real markup the same way everything else here was.
    """
    config.ensure_output_dir()
    suffix = f"_{debug_suffix}" if debug_suffix else ""
    debug_path = config.OUTPUT_DIR / f"debug_overview{suffix}.html"
    debug_path.write_text(page.content(), encoding="utf-8")

    last_payment_amount, last_payment_date = _last_payment(page)

    overview = {
        "unbilled_amount": _amount_near_label(page, "Unbilled Amount"),
        "total_outstanding": _amount_near_label(page, "Total Outstanding"),
        "upcoming_payment_due": _amount_near_label(page, "Upcoming Payment"),
        "payment_status": _badge_near_label(page, "Upcoming Payment"),
        "last_payment_amount": last_payment_amount,
        "last_payment_date": last_payment_date,
        # "Billing cycle : 12th of every month" (header) and "Due on 1st Nov"
        # (beside the Upcoming Payment amount): the bill's generation day and
        # last day to pay. The dates are worked out in txdb.ingest.bill_dates.
        "billing_cycle": _first_text(page, "p:has-text('Billing cycle')"),
        "due_text": _first_text(page, "span.bb-subtitle:has-text('Due on')"),
    }
    # last_statement_amount / unbilled_credits / unbilled_purchases /
    # unsettled_amount: the split behind "Total Outstanding".
    overview.update(_outstanding_summary(page))
    overview.update(_limits(page))
    return overview


def _first_text(page: Page, selector: str) -> str:
    loc = page.locator(selector)
    return " ".join(loc.first.inner_text().split()) if loc.count() else ""


UNSETTLED_ROW_SELECTOR = (
    'bb-credit-card-unbilled-unsettled-transactions tr.table-data-row.d-md-table'
)


def fetch_creditcard_unsettled_rows(page: Page) -> list[dict]:
    """Reads the current cycle's Unsettled transactions table — confirmed
    real markup (captured from both cards): 4 desktop cells, date / merchant
    / amount / dr-cr icon (no checkbox column, unlike the Settled table).
    The mobile duplicate rows are excluded via the d-md-table selector.
    Returns raw dicts in the same shape as fetch_creditcard_rows."""
    rows = page.locator(UNSETTLED_ROW_SELECTOR)
    out = []
    for i in range(rows.count()):
        cells = rows.nth(i).locator("td")
        out.append({
            "date_text": cells.nth(0).inner_text().strip(),
            "description_text": cells.nth(1).inner_text().strip().splitlines()[0].strip(),
            "amount_text": cells.nth(2).inner_text().strip(),
            "dr_cr_text": _row_mark(rows.nth(i), cells, icon_cell=3, amount_cell=2),
        })
    return out


def dump_unsettled_transactions(page: Page, debug_suffix: str = "") -> None:
    """Dumps the Unsettled sub-tab of Unbilled Transactions — no parsing
    yet. Recent card spends in the current cycle live here, not in the
    Settled table fetch_creditcard_rows reads, which is why they're
    missing. Captured first so the real table markup can be confirmed
    before writing a parser for it."""
    config.ensure_output_dir()
    suffix = f"_{debug_suffix}" if debug_suffix else ""
    debug_path = config.OUTPUT_DIR / f"debug_unsettled{suffix}.html"
    debug_path.write_text(page.content(), encoding="utf-8")
    print(f"  Dumped Unsettled tab to {debug_path} (for recent card spends).")


def dump_past_statements(page: Page, debug_suffix: str = "") -> None:
    """Dumps the card's "Past Statements" tab — no parsing yet. The
    Overview tab (fetch_creditcard_overview, above) has no bill-
    generation-date or due-date field (confirmed: neither appears
    anywhere in a captured Overview dump — see that function's
    docstring), and a statement list is the most likely place those
    actually live. Captured here the same way every other field in this
    project was first confirmed — from real markup — rather than guessing
    selectors blind. Once a real dump shows the shape, this becomes real
    extraction like fetch_creditcard_overview()."""
    config.ensure_output_dir()
    suffix = f"_{debug_suffix}" if debug_suffix else ""
    debug_path = config.OUTPUT_DIR / f"debug_past_statements{suffix}.html"
    debug_path.write_text(page.content(), encoding="utf-8")
    print(f"  Dumped Past Statements tab to {debug_path} (for bill generation/due date fields).")


# Where a row says debit or credit: the icon's alt ("debit icon"), else any class, aria-label, title or
# image name in the mark cell or the amount cell with "debit"/"credit" in it, else "Cr"/"Dr" or a sign
# in the amount text. "" when the page shows none of these (main.py then uses the saved row's sign).
_MARK_JS = """(cells) => {
  const words = [];
  for (const c of cells) {
    for (const el of [c, ...c.querySelectorAll('*')]) {
      for (const a of ['alt', 'class', 'aria-label', 'title', 'src', 'data-type']) {
        const v = el.getAttribute && el.getAttribute(a);
        if (v) words.push(v);
      }
    }
  }
  return words.join(' ');
}"""


def _row_mark(row, cells, icon_cell: int = 4, amount_cell: int = 3) -> str:
    icon = cells.nth(icon_cell).locator("img")
    if icon.count() > 0 and (icon.first.get_attribute("alt") or "").strip():
        return icon.first.get_attribute("alt") or ""
    try:
        attrs = row.locator("td").evaluate_all(_MARK_JS)
    except Exception:
        attrs = ""
    has_debit = bool(re.search(r"debit", attrs, re.I))
    has_credit = bool(re.search(r"credit(?!-card)", attrs, re.I))
    if has_debit != has_credit:
        return "debit icon" if has_debit else "credit icon"
    amount_text = cells.nth(amount_cell).inner_text()
    if re.search(r"\bCr\b|^\s*\+", amount_text):
        return "credit icon"
    if re.search(r"\bDr\b|^\s*-", amount_text):
        return "debit icon"
    return ""


def _extract_row(row) -> dict:
    cells = row.locator("td")
    date_text = cells.nth(1).inner_text().strip()
    description_text = cells.nth(2).inner_text().strip().splitlines()[0].strip()
    amount_text = cells.nth(3).inner_text().strip()

    dr_cr_text = _row_mark(row, cells)

    return {
        "date_text": date_text,
        "description_text": description_text,
        "amount_text": amount_text,
        "dr_cr_text": dr_cr_text,
    }
