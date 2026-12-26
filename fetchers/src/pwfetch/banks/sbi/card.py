"""Reads the credit card: the bill summary and the card's transactions.

Both SBI card pages are read the same way, because the figures move but the
words beside them do not:

  * YONO's card page (home/landingPage/creditCards/...), which is where the
    fetch normally lands. It prints the card as

        Linked Cards / RuPay / XXXX XXXX XXXX 7001 / ₹ 1234.56
        Current Outstanding as on / 05 NOV 2026
        Statement Details - / Generated on / 03 NOV 2026
        Account Overview / Due Date / 21 NOV 2026
        Minimum Amount Due / ₹ 413.00 / Total Amount Due / ₹ 413.00

    and its Transactions page is a real table, the same component the
    savings statement uses: <td>s, a `negative` class on the amount cell,
    select#rowsPerPage and .pagination button.nav.
  * sbicard.com, when the fallback login is used.

So a figure is found by the words printed with it, looking on the label's
own line, then the next, then the one before (YONO prints "₹ 1234.56" above
"Current Outstanding as on"). Transactions come from the table when there is
one, with the sign taken from the amount cell's class, and from the shape of
a statement line when there is not.

Money out is negative, as everywhere else in the database.
"""
from __future__ import annotations

import os
import re
from contextlib import suppress
from dataclasses import dataclass, field
from datetime import date, datetime, timedelta

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Page

from . import config
from ..guard import FetchError, dump, mask_digits

# A figure is money only when it carries a currency mark or two decimals.
# Without that rule the "2026" of "05 NOV 2026" reads as ₹2,026.
_MONEY_TOKEN = (r"(?:[-+]\s*)?(?:₹|Rs\.?|INR)\s*(?:[-+]\s*)?[\d,]+(?:\.\d{1,2})?"
                r"|(?:[-+]\s*)?[\d,]+\.\d{2}")
_MONEY_RE = re.compile(_MONEY_TOKEN, re.I)
_DIGITS_RE = re.compile(r"[\d,]+(?:\.\d{1,2})?")
_DATE_TEXT = r"\d{1,2}[\s/.-](?:\d{1,2}|[A-Za-z]{3,9})[,\s/.-]+\d{2,4}|\d{4}-\d{2}-\d{2}"
_DATE_RE = re.compile(_DATE_TEXT)
_DATE_FORMATS = ("%d %b %Y", "%d %B %Y", "%d %b %y", "%d/%m/%Y", "%d/%m/%y", "%d-%m-%Y", "%d-%m-%y",
                 "%d.%m.%Y", "%Y-%m-%d", "%d-%b-%Y", "%d-%b-%y")
# "05 Nov 25  AMAZON PAY INDIA  - ₹ 1,234.00" / "... 1,234.00 D"
_ROW_RE = re.compile(
    rf"^(?P<date>{_DATE_TEXT})\s+(?P<desc>.+?)\s+(?P<money>{_MONEY_TOKEN})"
    r"\s*(?P<drcr>C\.?R\.?|D\.?R\.?|C|D)?\.?$", re.I)
_NOT_A_ROW = re.compile(r"^(total|opening|closing|statement|minimum|amount due|previous balance)\b", re.I)


@dataclass
class CardTxn:
    date: str            # as the page prints it
    iso: str             # YYYY-MM-DD
    description: str
    amount: float        # negative = money out
    raw_amount: str
    dr_cr: str = ""
    unbilled: bool = False
    # "class" (the amount cell said so), "sign" (- or + printed),
    # "marker" (a Dr/Cr letter), "text" (the description said so) or
    # "assumed". Only assumed rows are second-guessed; see _resolve_signs.
    sign_source: str = "assumed"


@dataclass
class Card:
    last4: str = ""
    name: str = ""
    network: str = ""
    overview: dict = field(default_factory=dict)
    billed: list = field(default_factory=list)
    unbilled: list = field(default_factory=list)
    unbilled_seen: bool = False


def _clean(text: str) -> str:
    return " ".join((text or "").replace("\xa0", " ").split())


def _lines(text: str) -> list[str]:
    return [line for line in (_clean(x) for x in (text or "").splitlines()) if line]


def parse_date(text: str) -> str | None:
    cleaned = re.sub(r"\bSept\b", "Sep", _clean(text), flags=re.I).replace(",", " ")
    cleaned = " ".join(cleaned.split())
    for fmt in _DATE_FORMATS:
        try:
            return datetime.strptime(cleaned, fmt).strftime("%Y-%m-%d")
        except ValueError:
            continue
    return None


def money_value(text: str) -> float | None:
    """The number in a money string, unsigned. None when there is none."""
    match = _DIGITS_RE.search(_clean(text).replace("₹", " "))
    if not match:
        return None
    try:
        return abs(float(match.group().replace(",", "")))
    except ValueError:
        return None


def parse_amount(amount_text: str, dr_cr: str = "", description: str = "") -> tuple[float, str]:
    """Signed amount, and where the sign came from. Money out is negative."""
    value = money_value(amount_text)
    if value is None:
        raise ValueError(f"No amount in {amount_text!r}")
    text = _clean(amount_text)
    # A sign anywhere before the first digit, whichever side of the rupee
    # mark it sits on: YONO prints "- ₹ 104.19", other pages "₹ -104.19".
    first_digit = re.search(r"\d", text)
    head = text[: first_digit.start()] if first_digit else text
    if "-" in head:
        return -value, "sign"
    if "+" in head:
        return value, "sign"
    marker = _clean(dr_cr).upper().replace(".", "")
    if marker in ("D", "DR", "DEBIT"):
        return -value, "marker"
    if marker in ("C", "CR", "CREDIT"):
        return value, "marker"
    if re.search(r"\b(payment received|payment thank|refund|reversal|cashback|credit received)\b",
                 description, re.I):
        return value, "text"
    return -value, "assumed"


def _resolve_signs(rows: list[CardTxn]) -> None:
    """A page that prints a sign on any row prints one on every row it means
    to; an amount left bare on such a page is money in. Without this rule a
    payment into the card, printed plainly while every charge carries "-",
    would be saved as another charge."""
    printed = [r for r in rows if r.sign_source in ("sign", "class", "marker")]
    if not printed:
        return
    for row in rows:
        if row.sign_source == "assumed":
            row.amount = abs(row.amount)
            row.sign_source = "unsigned-on-a-signed-page"
            print(f"{row.iso} {row.description[:40]}: no sign printed on a page that signs its rows; "
                  "read as money in.", flush=True)


# --- transactions, from the table ------------------------------------------

TABLE_ROWS = "table tbody tr"
ROWS_PER_PAGE = "select#rowsPerPage"
PAGINATION_NEXT = ".pagination button.nav:has-text('Next')"
ACTIVE_PAGE = ".pagination button.active-page"
MAX_PAGES = 200
# The card face's own "View More" opens the card, it does not lengthen the
# list, so it is never clicked as a pager.
MORE_BUTTONS = ("Load More", "Show More", "View all transactions")


def _cells(page: Page) -> list[list[list[str]]]:
    """[[text, class], ...] per cell, per row."""
    try:
        return page.locator(TABLE_ROWS).evaluate_all(
            "rows => rows.map(r => [...r.querySelectorAll('td')]"
            ".map(c => [c.innerText || '', c.className || '']))")
    except PlaywrightError:
        return []


def _row_from_cells(cells: list[list[str]]) -> CardTxn | None:
    """One table row: the first cell that is a date, the last that is money,
    and the text between them. The amount cell's own class carries the sign
    on YONO ("negative"), which beats reading it off the text."""
    if len(cells) < 2:
        return None
    texts = [_clean(c[0]) for c in cells]
    classes = [(c[1] or "").lower() for c in cells]
    date_at = next((i for i, t in enumerate(texts) if _DATE_RE.fullmatch(t) and parse_date(t)), None)
    money_at = next((i for i in range(len(texts) - 1, -1, -1) if _MONEY_RE.fullmatch(texts[i])), None)
    if date_at is None or money_at is None or money_at == date_at:
        return None
    description = " ".join(t for i, t in enumerate(texts)
                           if i not in (date_at, money_at) and t and not _MONEY_RE.fullmatch(t))
    if not description:
        return None
    amount, source = parse_amount(texts[money_at], "", description)
    if "negative" in classes[money_at]:
        amount, source = -abs(amount), "class"
    elif "positive" in classes[money_at]:
        amount, source = abs(amount), "class"
    return CardTxn(date=texts[date_at], iso=parse_date(texts[date_at]), description=description,
                   amount=amount, raw_amount=texts[money_at], sign_source=source)


def _rows_on_page(page: Page) -> list[CardTxn]:
    return [row for row in (_row_from_cells(cells) for cells in _cells(page)) if row]


def _show_max_rows(page: Page) -> None:
    """20 rows a page instead of 10, when the card page offers the choice."""
    select = page.locator(ROWS_PER_PAGE)
    if not select.count():
        return
    try:
        values = select.first.locator("option").evaluate_all("os => os.map(o => o.value)")
        biggest = max((v for v in values if v.strip().isdigit()), key=lambda v: int(v), default=None)
        if biggest:
            select.first.select_option(biggest)
            page.wait_for_timeout(1500)
    except PlaywrightError as exc:
        print(f"Couldn't change the card's rows per page ({type(exc).__name__}).", flush=True)


def _next_page(page: Page) -> bool:
    """Click Next, and say whether a next page was there to click."""
    button = page.locator(PAGINATION_NEXT)
    if not button.count():
        return False
    first = button.first
    try:
        classes = first.get_attribute("class") or ""
        if "disabled" in classes or not first.is_enabled():
            return False
        before = page.locator(TABLE_ROWS).first.inner_text()
        first.click(timeout=10000)
        page.wait_for_function(
            "([sel, before]) => { const r = document.querySelector(sel); return r && r.innerText !== before; }",
            arg=[TABLE_ROWS, before], timeout=15000)
        return True
    except PlaywrightError:
        return False


def _read_table(page: Page) -> list[CardTxn]:
    if not page.locator(TABLE_ROWS).count():
        return []
    _show_max_rows(page)
    rows: list[CardTxn] = []
    for _ in range(MAX_PAGES):
        rows.extend(_rows_on_page(page))
        if not _next_page(page):
            break
    return rows


# --- transactions, from anything else ---------------------------------------

ROW_SELECTORS = ("[class*='transaction'] [class*='row']", "[class*='txn'] [class*='row']",
                 "[class*='transaction-list'] li", ".accordion-body li, .card-body li")


def _parse_line(line: str) -> CardTxn | None:
    text = _clean(line)
    if not text or _NOT_A_ROW.match(text):
        return None
    match = _ROW_RE.match(text)
    if not match:
        return None
    iso = parse_date(match.group("date"))
    description = _clean(match.group("desc")).rstrip("-+").strip()
    if not iso or not description:
        return None
    amount, source = parse_amount(match.group("money"), match.group("drcr") or "", description)
    return CardTxn(date=_clean(match.group("date")), iso=iso, description=description, amount=amount,
                   raw_amount=_clean(f"{match.group('money')} {match.group('drcr') or ''}"),
                   dr_cr=_clean(match.group("drcr") or ""), sign_source=source)


def _rows_from_dom(page: Page) -> list[CardTxn]:
    for selector in ROW_SELECTORS:
        try:
            texts = page.locator(selector).evaluate_all("els => els.map(e => e.innerText || '')")
        except PlaywrightError:
            continue
        rows = [t for t in (_parse_line(x.replace("\t", "  ").replace("\n", "  ")) for x in texts) if t]
        if rows:
            return rows
    return []


def _rows_from_text(page: Page) -> list[CardTxn]:
    try:
        return [t for t in (_parse_line(line) for line in page.locator("body").inner_text().splitlines()) if t]
    except PlaywrightError:
        return []


def _expand(page: Page) -> None:
    for _ in range(20):
        for label in MORE_BUTTONS:
            loc = page.locator(f"a:has-text('{label}'), button:has-text('{label}')")
            try:
                if loc.count() and loc.first.is_visible():
                    loc.first.click(timeout=5000)
                    page.wait_for_timeout(1500)
                    break
            except PlaywrightError:
                continue
        else:
            return


def _dedupe(rows: list[CardTxn]) -> list[CardTxn]:
    seen, out = set(), []
    for row in rows:
        key = (row.iso, row.description, round(row.amount, 2))
        if key not in seen:
            seen.add(key)
            out.append(row)
    return out


def read_rows(page: Page) -> list[CardTxn]:
    """Every transaction the page holds, paging through it."""
    rows = _read_table(page)
    if not rows:
        _expand(page)
        rows = _rows_from_dom(page) or _rows_from_text(page)
    rows = _dedupe(rows)
    _resolve_signs(rows)
    return rows


# --- the bill summary -------------------------------------------------------

# label -> the wordings that introduce it, most specific first.
FIGURES = (
    ("total_outstanding", (r"current outstanding(?: as on)?", r"total outstanding(?: amount)?",
                           r"total amount due")),
    ("upcoming_payment_due", (r"total amount due", r"amount due", r"current outstanding(?: as on)?")),
    ("last_statement_amount", (r"total amount due", r"last statement(?: amount)?", r"statement amount")),
    ("minimum_due", (r"min(?:imum)? amount due", r"min(?:imum)? due")),
    ("unbilled_amount", (r"unbilled (?:transactions|amount|spends)", r"unbilled")),
    ("available_limit", (r"available credit limit", r"available limit")),
    ("credit_limit_total", (r"total credit limit", r"credit limit")),
    ("last_payment_amount", (r"last payment(?: amount)?", r"payment received")),
)
DUE_DATE_LABELS = (r"(?:payment )?due date", r"due by", r"pay by")
STATEMENT_DATE_LABELS = (r"statement date", r"bill date", r"generated on", r"statement generated on")
LAST4_RE = (re.compile(r"(?:[Xx*•]\s*){4,}\s*(\d{4})"),
            re.compile(r"ending (?:with |in )?(\d{4})", re.I),
            re.compile(r"\b\d{4}\s+[Xx*•]{4}\s+[Xx*•]{4}\s+(\d{4})\b"))
NETWORK_RE = re.compile(r"\b(rupay|visa|mastercard|master card|amex|american express|diners)\b", re.I)
PRODUCT_RE = re.compile(r"SimplyCLICK|SimplySAVE|Cashback|PRIME|ELITE|IRCTC|BPCL|Pulse|Tata Neu|Air India|"
                        r"Club Vistara|Miles|Reliance|Shaurya|Aurum|Apollo|Unnati|Ola |Yatra|Etihad|Paytm|"
                        r"Delhi Metro|Fabindia|Titan|Krishi|Doctor|Advantage|Platinum|Gold|Silver", re.I)
GENERIC_NAMES = {"sbi card", "my sbi card", "credit card", "my credit card", "linked cards"}


def _labelled(lines: list[str], patterns, wanted) -> str:
    """The value printed with a label: on the label's own line, then the next
    two lines, then the line before it — YONO prints the outstanding amount
    above "Current Outstanding as on", and the amounts due below their
    labels.

    The label has to open its line or follow a separator, which is what
    keeps the "credit limit" of "Looking for a higher credit limit?" from
    counting as one while "Statement Details - Generated on 03 NOV 2026"
    still does."""
    for pattern in patterns:
        for i, line in enumerate(lines):
            match = re.search(rf"(?:^|[-–—:|·•]\s*){pattern}\b\s*[:\-]?\s*", line, re.I)
            if not match:
                continue
            for candidate in (line[match.end():], *lines[i + 1:i + 3], lines[i - 1] if i else ""):
                found = wanted.search(candidate)
                if found:
                    return _clean(found.group(0))
    return ""


def _card_name(lines: list[str], network: str) -> str:
    for line in lines:
        if len(line) <= 60 and PRODUCT_RE.search(line) and re.search(r"\bcard\b", line, re.I):
            return line
    for line in lines:
        if len(line) <= 60 and re.search(r"\bSBI Card\b", line, re.I) and line.lower() not in GENERIC_NAMES:
            return line
    # No product name printed, which is what YONO gives for this card: no
    # name at all. "RuPay Credit Card" was worse than nothing — the widget
    # shows the network as a mark and the row already sits under BILLS, so
    # the words only crowded out the one thing that identifies the card,
    # its last four digits. The network is saved on the account instead.
    return ""


def _ordinal(day: int) -> str:
    return "th" if 11 <= day % 100 <= 13 else {1: "st", 2: "nd", 3: "rd"}.get(day % 10, "th")


# How the page says a bill is settled. NOT confirmed against a real paid page yet (no capture of
# one exists: see `save_summary_text`); the zero / blank due check in summary_from_text is the
# other way a paid bill shows. "Pay Now", "Schedule Payments" and "payment history" are not paid.
PAID_WORDING = re.compile(
    r"\b(?:bill paid|fully paid|paid in full|no (?:dues?|payment due|amount due)|"
    r"payment (?:successful|received)|paid)\b", re.I)     # "Nil" is not here: a nil due reads as no money, so NO DUES
_NOT_PAID_WORDING = re.compile(r"pay now|schedule|payment history|pay bill|make a payment|how to pay", re.I)
_DUE_LABEL = re.compile(r"(?:total|minimum|min)\.?\s*amount due|amount due|min(?:imum)? due", re.I)


def paid_wording(lines: list[str]) -> str:
    """The paid wording printed beside the bill's due lines (within two lines either side), or ''."""
    for i, line in enumerate(lines):
        if not _DUE_LABEL.search(line):
            continue
        for near in lines[max(0, i - 2): i + 4]:
            if _NOT_PAID_WORDING.search(near):
                continue
            m = PAID_WORDING.search(near)
            if m:
                return m.group(0)
    return ""


def summary_from_text(text: str) -> dict:
    """The bill, in the shape txdb's set_card_cycle takes — the same one the
    HDFC and ICICI cards are saved in."""
    lines = _lines(text)
    out = {name: _labelled(lines, patterns, _MONEY_RE) for name, patterns in FIGURES}

    due_date = _labelled(lines, DUE_DATE_LABELS, _DATE_RE)
    statement_date = _labelled(lines, STATEMENT_DATE_LABELS, _DATE_RE)
    if parse_date(due_date):
        # txdb reads the due date out of HDFC's wording; hand it that wording.
        out["due_text"] = f"Due on {datetime.fromisoformat(parse_date(due_date)):%d %b %Y}"
    if parse_date(statement_date):
        day = datetime.fromisoformat(parse_date(statement_date)).day
        out["billing_cycle"] = f"{day}{_ordinal(day)} of every month"
        # which bill the page shows: YONO still showed the 1-Nov bill on 8-Dec, and "paid" was about that one
        out["billed_on"] = parse_date(statement_date)

    # What is outstanding beyond the bill already raised is this cycle's
    # spend — next month's bill. SBI prints the two totals but not the
    # difference, and the widget needs it to work out what to pay now.
    outstanding, billed = money_value(out["total_outstanding"]), money_value(out["last_statement_amount"])
    if not out["unbilled_amount"] and outstanding is not None and billed is not None:
        unbilled = round(max(outstanding - billed, 0.0), 2)
        out["unbilled_amount"] = out["unbilled_purchases"] = f"₹ {unbilled:,.2f}"

    due = out.get("upcoming_payment_due") or out.get("total_outstanding")
    if paid_wording(lines):
        # The page says the bill is settled. SBI's "Current Outstanding" already has the payment taken
        # off, so everything still outstanding is this cycle's spend (next bill), and nothing is due now.
        out["payment_status"] = "PAID"
        out["upcoming_payment_due"] = out["minimum_due"] = "₹ 0.00"
        if outstanding is not None:
            out["unbilled_amount"] = out["unbilled_purchases"] = f"₹ {outstanding:,.2f}"
    else:
        out["payment_status"] = "NO DUES" if not money_value(due or "") else "AMOUNT DUE"
    network = NETWORK_RE.search(text)
    out["network"] = _clean(network.group(1)).upper().replace(" ", "") if network else ""
    out["name"] = _card_name(lines, out["network"])
    out["last4"] = next((m.group(1) for m in (p.search(text) for p in LAST4_RE) if m), "")
    return out


def read_summary(page: Page) -> dict:
    text = page.locator("body").inner_text()
    save_summary_text(text)
    return summary_from_text(text)


def save_summary_text(text: str, keep: int = 5) -> None:
    """Keep the text of the card summary page, newest `keep`, so what the page says about a paid bill
    can be read from a real capture (pages are otherwise dumped only when a step fails). Private file."""
    folder = config.OUTPUT_DIR / "debug"
    try:
        folder.mkdir(parents=True, exist_ok=True)
        path = folder / f"{datetime.now():%Y%m%d-%H%M%S}-card-summary.txt"
        path.write_text(text, encoding="utf-8")
        os.chmod(path, 0o600)
        for old in sorted(folder.glob("*-card-summary.txt"), key=lambda p: p.stat().st_mtime, reverse=True)[keep:]:
            old.unlink()
    except OSError:
        pass                                    # a capture is a convenience, never a reason to fail


def last_payment(rows: list) -> tuple[str, str]:
    """(amount, date) of the newest payment received among the card's rows, as the widget shows them
    ("₹ 412.35", "06 Nov 2026"); ("", "") when there is none. A payment is money in whose text says so."""
    pays = [r for r in rows if r.amount > 0 and re.search(r"payment|received|thank", r.description, re.I)]
    if not pays:
        return "", ""
    newest = max(pays, key=lambda r: r.iso)
    return f"₹ {newest.amount:,.2f}", f"{datetime.fromisoformat(newest.iso):%d %b %Y}"


# --- getting to the transactions --------------------------------------------

TRANSACTIONS_LINK = re.compile(r"^view transactions$|^transactions$|^transaction history$|"
                               r"^view all transactions$", re.I)


def _click_text(page: Page, pattern: re.Pattern) -> bool:
    for selector in ("a", "button", "span[tabindex]", "[role='tab']", "li"):
        loc = page.locator(selector)
        for i in range(min(loc.count(), 60)):
            item = loc.nth(i)
            try:
                if not item.is_visible():
                    continue
                label = _clean(item.inner_text(timeout=1000))
            except PlaywrightError:
                continue
            if label and len(label) < 60 and pattern.search(label):
                try:
                    item.click(timeout=8000)
                    page.wait_for_load_state("domcontentloaded", timeout=20000)
                    page.wait_for_timeout(2500)
                    return True
                except PlaywrightError:
                    continue
    return False


# YONO's own card pages. The list is a component of its own, which SBI fills some seconds after the
# page opens, or never: then the page stays without it, or shows an error box over it. A click on the
# card asks for it again.
YONO_CARD = "app-credit-cards, app-cc-landing-page"
YONO_LIST = "app-cc-transaction-history"
YONO_ROWS = "app-transaction-columns table tbody tr"
YONO_FACE = ".cc-card.active:visible"
YONO_ERROR = "app-error-pop-up:visible"
LIST_TRIES = 3
LIST_WAIT_MS = 20000


def _yono_list(page: Page, on_status=None) -> None:
    """Click the card, then its transactions, and wait until the list is there."""
    say = lambda m: on_status and on_status("reading-transactions", m)  # noqa: E731
    said = ""
    for n in range(1, LIST_TRIES + 1):
        face = page.locator(YONO_FACE).first
        if face.count():
            with suppress(PlaywrightError):
                face.scroll_into_view_if_needed(timeout=5000)
                face.click(timeout=8000)
                page.wait_for_timeout(1000)
        if not page.locator(YONO_LIST).count():
            say("Opening the transactions of the SBI card…")
            _click_text(page, TRANSACTIONS_LINK)
        say(f"Waiting for the list of the SBI card{f' (try {n} of {LIST_TRIES})' if n > 1 else ''}…")
        with suppress(PlaywrightError):
            page.locator(f"{YONO_ROWS}, {YONO_ERROR}").first.wait_for(state="visible", timeout=LIST_WAIT_MS)
        box = page.locator(YONO_ERROR).first
        if box.count():
            said = mask_digits(_clean(box.inner_text(timeout=3000)))[:120]
            say(f"SBI said: {said}")
            with suppress(PlaywrightError):
                box.locator("button:visible").first.click(timeout=5000)
            page.wait_for_timeout(3000 * n)
            continue
        if page.locator(YONO_ROWS).count():
            page.wait_for_timeout(1000)
            return
    if said:
        raise FetchError(f"SBI did not show the card's transactions, {LIST_TRIES} times. SBI said: \"{said}\"")
    raise FetchError(f"SBI opened the card, but its list of transactions did not come, {LIST_TRIES} times. "
                     f"Try again later (page saved to output/{dump(page, config.OUTPUT_DIR, 'card-list')}).")


def open_transactions(page: Page, on_status=None) -> bool:
    if page.locator(YONO_CARD).count():
        _yono_list(page, on_status)
        return True
    return _click_text(page, TRANSACTIONS_LINK)


VIEW_MORE = re.compile(r"^\s*view more\s*$", re.I)
SHOW_BUTTON = re.compile(r"^\s*(view transactions|search|submit|apply|go|view|show|proceed)\s*$", re.I)
# The View more dialog: "Search by Duration" (Last 90 / Last 180 days) caps
# the From-To range ("From and To date should be within selected duration").
LONGEST = re.compile(r"last\s*180\s*days", re.I)
RANGE_ERROR = re.compile(r"should be within|invalid date|enter (a )?valid", re.I)
CHUNK_DAYS = 179
CUSTOM = re.compile(r"custom", re.I)
# A full read goes back one year at a time, at most this many years, and
# stops after this many years in a row with no new row.
MAX_YEARS = 12
EMPTY_YEARS_TO_STOP = 3  # ranges of 180 days


def _date_inputs(page: Page):
    """The From and To date fields of the custom range, in page order."""
    loc = page.locator(
        "input[type=date]:visible, input[matdatepicker]:visible, input[placeholder*='date' i]:visible, "
        "input[placeholder*='from' i]:visible, input[placeholder*='to' i]:visible, "
        "input[formcontrolname*='date' i]:visible, input[aria-label*='date' i]:visible")
    return [loc.nth(i) for i in range(min(loc.count(), 4))]


def _type_date(page: Page, box, d: date) -> bool:
    """Put `d` in the field as DD/MM/YYYY (what SBI's dialog shows) and check
    the field holds exactly that. fill() first (sets the whole value), then
    key by key."""
    kind = (box.get_attribute("type") or "").lower()
    if kind == "date":
        box.fill(d.isoformat())
        return box.input_value() == d.isoformat()
    want = d.strftime("%d/%m/%Y")
    for how in ("fill", "type"):
        try:
            box.click(timeout=5000)
            page.keyboard.press("Control+A")
            page.keyboard.press("Backspace")
            if how == "fill":
                box.fill(want)
            else:
                box.type(want, delay=60)
            box.dispatch_event("input")
            box.dispatch_event("change")
            box.evaluate("e => e.blur()")
            page.wait_for_timeout(400)
            if box.input_value().strip() == want:
                return True
        except PlaywrightError:
            continue
    return False


def _open_custom(page: Page) -> bool:
    """'View more', then a 'Custom' choice when the range is a list."""
    from ... import probe
    if not _click_text(page, VIEW_MORE):
        return bool(_date_inputs(page))
    probe.snap(page, "sbi", "card-viewmore")
    longest = page.locator("label:visible, mat-radio-button:visible, [role=radio]:visible").filter(has_text=LONGEST).first
    if longest.count():
        with suppress(PlaywrightError):
            longest.click(timeout=5000)
            page.wait_for_timeout(800)
    probe._panel(page, "sbi", "card-viewmore-panels")
    if not _date_inputs(page):
        sel = page.locator("select:visible:has(option)").filter(has_text=CUSTOM).first
        if sel.count():
            with suppress(PlaywrightError):
                sel.select_option(label=next(o for o in sel.locator("option").all_inner_texts() if CUSTOM.search(o)))
        else:
            _click_text(page, CUSTOM)
        page.wait_for_timeout(1500)
        probe.snap(page, "sbi", "card-custom")
    return len(_date_inputs(page)) >= 2


CAL_TOGGLE = "mat-datepicker-toggle button, button[aria-label*='calendar' i], .mat-datepicker-toggle"
CAL_PREV = ".mat-calendar-previous-button, button[aria-label*='previous' i]"
CAL_DAY = ".mat-calendar-body-cell:not(.mat-calendar-body-disabled), td[role=gridcell]:not([aria-disabled=true]) button:not([disabled])"


def _parse_cell(label: str) -> date | None:
    label = " ".join(label.replace(",", " ").split())
    for fmt in ("%B %d %Y", "%d %B %Y", "%b %d %Y", "%d %b %Y", "%d/%m/%Y"):
        try:
            return datetime.strptime(label, fmt).date()
        except ValueError:
            continue
    return None


CAL_NEXT = ".mat-calendar-next-button, button[aria-label*='next' i]"
# The day cells of the open calendar: label, and whether it can be picked.
# A disabled day has the calendar's disabled mark, or is clearly dimmer than
# the brightest day of the month (the colour change the eye sees).
_DAYS_JS = r"""
(ref) => {
  const cells = [...document.querySelectorAll('.mat-calendar-body-cell, .cdk-overlay-container td[role=gridcell]')];
  const lum = (c) => { const m = (c || '').match(/[\d.]+/g) || [0, 0, 0, 1];
    const a = m.length > 3 ? +m[3] : 1; return (0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2]) * a; };
  const info = cells.map((c) => {
    const t = c.querySelector('.mat-calendar-body-cell-content') || c;
    const st = getComputedStyle(t);
    return { label: c.getAttribute('aria-label') || c.innerText.trim(),
             marked: c.classList.contains('mat-calendar-body-disabled') || c.getAttribute('aria-disabled') === 'true'
                     || !!c.querySelector('button[disabled]'),
             lum: lum(st.color) * (+st.opacity || 1) };
  });
  const top = Math.max(ref || 0, ...info.map((i) => i.lum));
  return { top, days: info.map((i) => ({ label: i.label, enabled: !i.marked && i.lum >= top * 0.75 })) };
}
"""


_BRIGHT = [0.0]  # the brightest day seen in this calendar: the "can pick" colour


def _first_bright(page: Page) -> date | None:
    r = page.evaluate(_DAYS_JS, _BRIGHT[0])
    _BRIGHT[0] = r["top"]
    for d in r["days"]:
        if d["enabled"]:
            got = _parse_cell(d["label"])
            if got:
                return got
    return None


def oldest_selectable(page: Page) -> date | None:
    """The From calendar, paged back month by month while the month still
    has a day that can be picked (bright). At the first month with none, one
    month forward again; its first bright day is the oldest date SBI shows.
    Nothing is fixed: each account finds its own limit. None when no
    calendar opens."""
    from ... import probe
    try:
        toggle = page.locator(CAL_TOGGLE).first
        if not toggle.count():
            return None
        toggle.click(timeout=5000)
        page.wait_for_timeout(800)
        probe.snap(page, "sbi", "card-calendar")
        _BRIGHT[0] = 0.0
        found = _first_bright(page)
        prev, nxt = page.locator(CAL_PREV).first, page.locator(CAL_NEXT).first
        for _ in range(200):  # at most ~16 years of months
            if not prev.count() or not prev.is_enabled():
                break
            prev.click(timeout=3000)
            page.wait_for_timeout(250)
            here = _first_bright(page)
            if here is None:
                # No bright day this month: the month after held the oldest one.
                with suppress(PlaywrightError):
                    nxt.click(timeout=3000)
                break
            found = here
        page.keyboard.press("Escape")
        page.wait_for_timeout(400)
        return found
    except PlaywrightError:
        with suppress(PlaywrightError):
            page.keyboard.press("Escape")
        return None


def _show_range(page: Page, start: date, end: date, n: int) -> list[CardTxn] | None:
    """Rows of start..end, or None when the dates were not taken."""
    from ... import probe
    boxes = _date_inputs(page)
    if len(boxes) < 2 or not (_type_date(page, boxes[0], start) and _type_date(page, boxes[1], end)):
        probe.snap(page, "sbi", f"card-range-{n}-refused")
        return None
    page.wait_for_timeout(500)
    if RANGE_ERROR.search(page.locator("body").inner_text()):
        probe.snap(page, "sbi", f"card-range-{n}-refused")
        return None
    btn = page.locator("button:visible").filter(has_text=SHOW_BUTTON).first
    if not btn.count() or not btn.is_enabled():
        probe.snap(page, "sbi", f"card-range-{n}-refused")
        return None
    with suppress(PlaywrightError):
        btn.click(timeout=8000)
    page.wait_for_timeout(4000)
    if n < 2:
        probe.snap(page, "sbi", f"card-range-{n}-shown")
        probe.shape(page, "sbi", f"card-range-{n}-shape")
    return read_rows(page)


def read_older_periods(page: Page, seen: list[CardTxn], on_status=None) -> list[CardTxn]:
    """Older card payments: View transactions > View more > custom dates,
    180 days at a time going back (the dialog's longest duration), until two ranges in a row bring nothing
    new, the site refuses the dates, or MAX_YEARS. Rows already read are
    left out. Never raises."""
    keys = {(r.iso, r.description, round(r.amount, 2)) for r in seen}
    out: list[CardTxn] = []
    try:
        if not _open_custom(page):
            if on_status:
                on_status("reading-transactions", "No custom date range was found; only the current statement was read.")
            return out
        oldest = oldest_selectable(page)
        if on_status and oldest:
            on_status("reading-transactions", f"Card: SBI shows payments from {oldest:%d %b %Y}.")
        end = date.today() - timedelta(days=1)
        empty = 0
        for n in range(MAX_YEARS * 2):
            if n and len(_date_inputs(page)) < 2 and not _open_custom(page):
                break  # the dialog closed after the last range and did not open again
            if oldest and end < oldest:
                break  # reached the oldest date the calendar offers
            start = end - timedelta(days=CHUNK_DAYS)
            if oldest and start < oldest:
                start = oldest
            if on_status:
                on_status("reading-transactions", f"Card: reading {start:%d %b %Y} to {end:%d %b %Y}…")
            rows = _show_range(page, start, end, n)
            if rows is None:
                if on_status:
                    on_status("reading-transactions", "SBI did not take the dates; older card payments were not read.")
                break
            fresh = []
            for r in rows:
                k = (r.iso, r.description, round(r.amount, 2))
                if k not in keys:
                    keys.add(k)
                    fresh.append(r)
            out += fresh
            empty = 0 if fresh else empty + 1
            # With the calendar's oldest date known, empty ranges do not end
            # the walk: a quiet half-year is not the start of the card.
            if not oldest and empty >= EMPTY_YEARS_TO_STOP:
                break
            end = start - timedelta(days=1)
    except Exception:  # noqa: BLE001 - the current statement is still saved
        if on_status:
            on_status("reading-transactions", "Older card payments could not all be read.")
    return out


def read_card(page: Page, on_status=None, full: bool = False) -> Card:
    """The summary off the card page, then its transactions. `full`: also
    every older statement period the site shows."""
    summary = read_summary(page)
    card = Card(last4=summary.pop("last4", ""), name=summary.get("name", ""),
                network=summary.pop("network", ""), overview=summary)

    if on_status:
        on_status("reading-transactions", "Reading the credit card's transactions…")
    open_transactions(page, on_status)
    if not card.last4:
        card.last4 = summary_from_text(page.locator("body").inner_text()).get("last4", "")

    if _click_text(page, re.compile(r"^unbilled", re.I)):
        card.unbilled_seen = True
        card.unbilled = read_rows(page)
        for row in card.unbilled:
            row.unbilled = True
    if _click_text(page, re.compile(r"^billed$|^billed transactions$", re.I)):
        card.billed = read_rows(page)
    if not card.billed and not card.unbilled:
        card.billed = read_rows(page)
    if full:
        card.billed += read_older_periods(page, card.billed + card.unbilled, on_status)
    if not card.billed and not card.unbilled:
        print("No card transactions could be read; page saved to "
              f"output/{dump(page, config.OUTPUT_DIR, 'card-transactions')}", flush=True)
    # The site prints no last payment on the summary page; it is the newest payment row.
    if not card.overview.get("last_payment_amount"):
        amount, day = last_payment(card.billed + card.unbilled)
        if amount:
            card.overview["last_payment_amount"], card.overview["last_payment_date"] = amount, day
    return card


def print_table(rows: list[CardTxn]) -> None:
    if not rows:
        print("No new card transactions.")
        return
    width = min(max(len(r.description) for r in rows), 60)
    header = f"{'Date':<12}  {'Description':<{width}}  {'Amount':>13}  Sign"
    print(header)
    print("-" * len(header))
    for r in rows:
        description = r.description if len(r.description) <= width else r.description[: width - 1] + "…"
        print(f"{r.iso:<12}  {description:<{width}}  {r.amount:>13,.2f}  {r.sign_source}")
