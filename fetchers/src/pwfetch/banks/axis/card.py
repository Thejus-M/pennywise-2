"""The Axis credit card: list the cards, open one card page, read its figures and
its transactions.

NetBanking opens the card site (olive.axis.bank.in) in a NEW tab through a
one-time link, sometimes well over 25 seconds after the click. The link works
once, so a card is clicked once. Axis may stop an automated browser on that
site (it sends the tab to /link-broken): that is reported as a warning, never
as a failed fetch. Nothing on the card page is clicked except the page tour's
Skip and the Transactions item of its left menu; never Pay Bill, EMI or Log Out.

Ported from the owner's working script (axis-card-open.py). The pure readers
(parse_overview, parse_rows, card_last4s) have tests on synthetic pages."""
from __future__ import annotations

import re
import time
from datetime import date
from decimal import Decimal

from playwright.sync_api import Page

from ... import screen
from .. import guard
from ..guard import FetchError
from . import human, popups

CARDS_MENU = "#navList5"
CARD_FLYOUT = "app-cards-flyout"
CARD_TILE = "app-cards-flyout .dbcard-container"
CARD_OPEN = "[id$='CC_CCLANDP']"
CARD_NUMBER = re.compile(r"\b\d{4}-X{4}-X{4}-(\d{4})\b")
NETWORKS = (("visa", "visa"), ("master", "mastercard"), ("rupay", "rupay"), ("amex", "amex"),
            ("american express", "amex"), ("diners", "diners"))
TAB_WAIT_S = 90
MAX_SCROLLS = 60

_AMOUNT = re.compile(r"([+-]?)\s*₹\s*([\d,]+(?:\.\d+)?)(\s*[KkLl]\b)?")
_DAY = re.compile(r"^(\d{1,2}) ([A-Z][a-z]{2})(?: (\d{4}))?$")
_MONTHS = {m: i for i, m in enumerate(
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"], 1)}

TEXT_NODES = """() => {
  const out = [], w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (w.nextNode()) {
    const n = w.currentNode, tag = n.parentElement ? n.parentElement.tagName : '';
    if (tag !== 'SCRIPT' && tag !== 'STYLE' && tag !== 'NOSCRIPT') out.push(n.textContent);
  }
  return out;
}"""

# The Transactions page lists one .transaction-row per payment; a credit has a .credited mark.
ROWS_JS = """() => [...document.querySelectorAll('.transaction-row')].map(r => {
  const t = sel => { const e = r.querySelector(sel); return e ? (e.textContent || '').replace(/\\s+/g, ' ').trim() : ''; };
  const amount = r.querySelector('.formatted-amount-container');
  return {day: t('.transaction-date'), month: t('.transaction-month'), merchant: t('.description'),
          sub: (r.textContent || '').replace(/\\s+/g, ' '),
          amount: amount ? (amount.textContent || '').replace(/\\s+/g, '') : '',
          credited: !!r.querySelector('.credited')};
})"""


# ---------------------------------------------------------------- pure readers

def to_minor(text: str) -> int | None:
    """'₹1,234.50' -> 123450 paise (the sign on the page is kept)."""
    m = _AMOUNT.search((text or "").replace("\xa0", " "))
    if not m or m.group(3):  # "₹4.93K" is rounded: not money to keep
        return None
    minor = int((Decimal(m.group(2).replace(",", "")) * 100).to_integral_value())
    return -minor if m.group(1) == "-" else minor


def card_last4s(tile_texts: list[str]) -> list[dict]:
    """[{last4, network}] from the card tiles of the CARDS menu; the full number is never kept."""
    out, seen = [], set()
    for text in tile_texts:
        m = CARD_NUMBER.search(text or "")
        if not m or m.group(1) in seen:
            continue
        seen.add(m.group(1))
        low = (text or "").lower()
        out.append({"last4": m.group(1), "network": next((n for k, n in NETWORKS if k in low), "")})
    return out


def _value_after(lines: list[str], label: str, start: int = 0, window: int = 4) -> int | None:
    for i in range(start, len(lines)):
        if lines[i].lower() == label.lower():
            for ln in lines[i + 1: i + 1 + window]:
                if _AMOUNT.search(ln):
                    return to_minor(ln)
            return None
    return None


def rounded_figure(text: str) -> tuple[int, int] | None:
    """A headline figure -> (paise, the size of its last digit in paise): "₹4.93K" -> (493000, 1000).
    Only good for a check, never as money. Lakhs are None: one step there is ₹1,000 or more."""
    m = re.search(r"([+-]?)\s*₹\s*([\d,]+)(?:\.(\d+))?\s*([A-Za-z]*)", (text or "").replace("\xa0", " "))
    if not m or m.group(4).upper() not in ("", "K"):
        return None
    unit = Decimal(100_000 if m.group(4) else 100)
    decimals = m.group(3) or ""
    value = int(Decimal(m.group(2).replace(",", "") + "." + (decimals or "0")) * unit)
    step = max(1, int(unit / 10 ** len(decimals)))
    return (-value if m.group(1) == "-" else value), step


def headline_limit(lines: list[str]) -> int | None:
    """The card's total limit from the headline "Available Limit ₹4.9K /₹60K", in paise. A limit is a whole number
    of thousands, so unlike the other figures of the headline this one is not rounded."""
    at = next((i for i, ln in enumerate(lines) if ln.lower().startswith("available limit")), None)
    if at is None:
        return None
    # The unit is beside the figure, or alone on the next line. Any other word there is the next label.
    m = re.search(r"/\s*₹\s*([\d,]+(?:\.\d+)?)(?: *([A-Za-z]+)|\s*\n\s*(K|L|CR)\s*(?:\n|$))?",
                  "\n".join(lines[at: at + 5]).replace("\xa0", " "), re.I)
    if not m:
        return None
    unit = {"": 100, "K": 100_000, "L": 10_000_000, "CR": 1_000_000_000}.get((m.group(2) or m.group(3) or "").upper())
    if unit is None or (unit > 100_000 and "." in m.group(1)):  # "₹12.3L" can be a rounded ₹12,34,000
        return None
    return int(Decimal(m.group(1).replace(",", "")) * unit) or None


def owed_from_rows(overview: dict, rows: list[dict], announced: int | None) -> tuple[int | None, str]:
    """(what is owed, "") as the net sum of the card's payments, else (None, why not).

    Before the first bill every payment of the card is in the list, so spends minus credits is what is
    owed. It counts only when the whole list was read, no bill exists (a bill's amount is not in the
    list) and the page's own rounded headline says the same."""
    if overview.get("bill_generated"):
        return None, "a bill exists, so the payment list alone does not give it"
    if announced is None or announced != len(rows):
        return None, f"{len(rows)} of {announced if announced is not None else '?'} payments were read"
    if overview.get("outstanding_rounded") is None:
        return None, "the page showed no figure to check the payment list against"
    owed = -sum(r["amount_minor"] for r in rows)
    value, step = overview["outstanding_rounded"]
    if abs(owed - value) > step:
        return None, "the payment list and the page's figure disagree"
    return owed, ""


def parse_overview(lines: list[str]) -> dict:
    """The card page's text lines -> {last4, outstanding, unbilled, available, limit, bill_generated}
    in paise (None when the page does not show one). Read by label, not by position."""
    out: dict = {"last4": None}
    for ln in lines:
        m = re.fullmatch(r"[•*·]{2,}\s*(\d{4})", ln)
        if m:
            out["last4"] = m.group(1)
            break
    info = next((i for i, ln in enumerate(lines) if ln == "Credit Limit Information"), None)
    if info is not None:  # the panel with the exact figures
        for label, key in (("Unbilled Transactions", "unbilled"), ("Total Outstanding", "outstanding"),
                           ("Available Credit Limit", "available"), ("Credit Limit", "limit")):
            out[key] = _value_after(lines, label, info)
    else:  # the headline shows rounded figures ("₹9.99K"): not used as money
        out.update(unbilled=None, outstanding=None, available=None, limit=None)
    out["limit"] = out["limit"] or headline_limit(lines)
    head = next((i for i, ln in enumerate(lines) if ln == "Total Outstanding"), None)
    out["outstanding_rounded"] = None
    if head is not None and (info is None or head < info):
        out["outstanding_rounded"] = next((f for f in map(rounded_figure, lines[head + 1: head + 3]) if f), None)
    out["bill_generated"] = not any(ln.lower().startswith("no bill generated") for ln in lines)
    return out


def _iso_day(day: str, month: str, today: date) -> str | None:
    """The page shows no year: the latest such day that is not after tomorrow (the owner's day can be
    one ahead of UTC)."""
    if not day.isdigit() or month not in _MONTHS:
        return None
    d, mo = int(day), _MONTHS[month]
    for year in (today.year, today.year - 1):
        try:
            candidate = date(year, mo, d)
        except ValueError:
            continue
        if (candidate - today).days <= 1:
            return candidate.isoformat()
    return None


def parse_rows(raw: list[dict], today: date) -> list[dict]:
    """The Transactions page rows -> [{iso, text, amount_minor, ref, raw}]. As in every other bank, money out
    is negative: a purchase is negative, a credit (cashback, refund, payment) is positive. A row whose day or
    amount cannot be read is dropped, never guessed."""
    out = []
    for r in raw or []:
        iso = _iso_day((r.get("day") or "").strip(), (r.get("month") or "").strip(), today)
        m = re.search(r"([\d,]+(?:\.\d+)?)", (r.get("amount") or "").replace("₹", ""))
        text = " ".join((r.get("merchant") or "").split())
        if iso is None or m is None or not text:
            continue
        minor = int((Decimal(m.group(1).replace(",", "")) * 100).to_integral_value())
        if minor == 0:
            continue
        ref = re.search(r"Ref\s*#?\s*:?\s*(\d+)", r.get("sub") or "", re.I)
        out.append({"iso": iso, "text": text, "amount_minor": minor if r.get("credited") else -minor,
                    "ref": ref.group(1) if ref else None, "raw": (r.get("amount") or "").strip()})
    return out


def dedupe(rows: list[dict]) -> list[dict]:
    """One transaction is one reference number (the page shows it twice in each row, and a list can be
    read again while it loads). Rows with no reference are all kept: two equal payments are two payments."""
    seen, out = set(), []
    for r in rows:
        if r["ref"]:
            if r["ref"] in seen:
                continue
            seen.add(r["ref"])
        out.append(r)
    return out


# ---------------------------------------------------------------- browser steps

def text_lines(page: Page) -> list[str]:
    return [" ".join(t.split()) for t in page.evaluate(TEXT_NODES) if t.strip()]


def list_cards(page: Page) -> list[dict]:
    """Open the CARDS menu and read the cards it shows."""
    popups.click(page, page.locator(CARDS_MENU))
    page.locator(CARD_FLYOUT).wait_for(state="visible", timeout=20000)
    tiles = page.locator(CARD_TILE)
    return card_last4s([tiles.nth(i).inner_text() for i in range(tiles.count())])


def open_card_tab(ch, context, page: Page, last4: str) -> Page:
    """Click the card once and wait for the card site's tab (up to TAB_WAIT_S)."""
    popups.dismiss(page)
    if not page.locator(CARD_TILE).first.is_visible():
        popups.click(page, page.locator(CARDS_MENU))
        page.locator(CARD_FLYOUT).wait_for(state="visible", timeout=20000)
    row = page.locator(CARD_OPEN).filter(has_text=last4)
    target = next((row.nth(i) for i in range(row.count()) if row.nth(i).is_visible()), None)
    if target is None:
        tile = page.locator(CARD_TILE).filter(has_text=last4)
        target = next((tile.nth(i) for i in range(tile.count()) if tile.nth(i).is_visible()), None)
    if target is None:
        raise FetchError(f"The Axis card ••{last4} is not on the CARDS menu.")
    tabs: list[Page] = []

    def on_page(opened: Page) -> None:  # a plain function: Playwright cannot tag a built-in like list.append
        tabs.append(opened)

    context.on("page", on_page)
    try:
        with guard.keep_new_pages(context):
            human.click(target)
            deadline, told = time.monotonic() + TAB_WAIT_S, time.monotonic()
            while not tabs and time.monotonic() < deadline:
                ch.poll()  # a cancel stops the wait
                page.wait_for_timeout(500)
                if time.monotonic() - told >= 15:
                    told = time.monotonic()
                    ch.send("progress", stage="card", msg=f"Waiting for the Axis card page ••{last4}…")
    finally:
        context.remove_listener("page", on_page)
    if not tabs:
        raise FetchError(f"Axis did not open the card page for ••{last4}.")
    tab = tabs[-1]
    guard.install_dialog_guard(tab)
    tab.set_default_timeout(20000)
    screen.show(tab)  # the owner's live view follows the card tab
    return tab


def skip_tour(tab: Page, wait_s: float = 0) -> None:
    """Close the card page's tour ("Did you know?" … Skip), which covers the page. It can start some
    seconds after the page: `wait_s` is how long to wait for it."""
    btn = tab.locator("#skipLimitInfo").or_(
        tab.locator("button, [role=button], a").filter(has_text=re.compile(r"^\s*skip\s*$", re.I)))
    deadline = time.monotonic() + wait_s
    closed = 0
    while closed < 4:
        shown = [btn.nth(i) for i in range(btn.count()) if btn.nth(i).is_visible()]
        if not shown:
            if closed or time.monotonic() >= deadline:
                return
            tab.wait_for_timeout(300)
            continue
        try:
            human.click(shown[0])
        except Exception:
            shown[0].click(force=True, timeout=3000)
        closed += 1
        tab.wait_for_timeout(800)


def _open_transactions(tab: Page) -> None:
    """Click Transactions in the card page's left menu (a bottom bar on a narrow window); check that
    the page really changed, trying the plain click first and the others only if nothing moved."""
    nav = tab.locator(".navbar__link--transactions button, button[aria-label^='Transactions']")
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline and not any(nav.nth(i).is_visible() for i in range(nav.count())):
        tab.wait_for_timeout(300)
    shown = [nav.nth(i) for i in range(nav.count()) if nav.nth(i).is_visible()]
    if not shown:
        raise FetchError("The Axis card page has no Transactions item.")
    el, before = shown[0], tab.url
    el.scroll_into_view_if_needed(timeout=5000)

    def opened() -> bool:
        label = el.get_attribute("aria-label") or "" if el.count() else ""
        return "current page" in label.lower() or tab.url != before

    for do in (lambda: human.click(el), lambda: el.click(force=True, timeout=5000),
               lambda: el.evaluate("e => e.click()"), lambda: el.dispatch_event("click")):
        try:
            do()
        except Exception:
            continue
        tab.wait_for_timeout(2500)
        if opened():
            return
        skip_tour(tab)
    raise FetchError("Nothing opened the Transactions page of the Axis card.")


# The exact figures sit in a drawer ("Credit Limit Information") behind the headline. Each row is a section with a labelled button and a value.
DRAWER_JS = """() => [...document.querySelectorAll('.credit-limit-info__card section')].map(s => {
  const b = s.querySelector('button.credit-limit-info__table-label'), v = s.querySelector('.credit-limit-info__table-value');
  return {label: b ? (b.getAttribute('aria-label') || b.textContent || '').trim() : '',
          value: v ? (v.textContent || '').replace(/\\s+/g, '') : ''};
})"""
DRAWER_KEYS = (("unbilled", "unbilled"), ("total outstanding", "outstanding"),
               ("available credit limit", "available"), ("credit limit", "limit"))


def parse_drawer(rows: list[dict]) -> dict:
    """The drawer's rows -> {unbilled, outstanding, available, limit} in paise (a missing or rounded one is None)."""
    out: dict = {}
    for r in rows or []:
        label = (r.get("label") or "").strip().lower()
        for needle, key in DRAWER_KEYS:
            if label.startswith(needle) and key not in out:
                out[key] = to_minor(r.get("value") or "")
                break
    return out


DRAWER_WAIT_S = 10


def read_overview(ch, tab: Page) -> dict:
    """The card's figures. The headline shows only a rounded one (₹4.93K); the exact ones are in the
    drawer behind it. One bounded try to open the drawer: when it stays shut, `outstanding` is None and
    read_card works it out from the payment list."""
    skip_tour(tab, wait_s=5)
    overview = parse_overview(text_lines(tab))
    if overview["outstanding"] is not None:
        return overview
    head = tab.locator("#credit-limit-details").get_by_text("Total Outstanding", exact=True)
    try:
        if head.count():
            human.click(head.first)
            deadline = time.monotonic() + DRAWER_WAIT_S
            exact: dict = {}
            while exact.get("outstanding") is None and time.monotonic() < deadline:
                ch.poll()
                tab.wait_for_timeout(500)
                exact = parse_drawer(tab.evaluate(DRAWER_JS))  # it can open empty and fill later
            tab.keyboard.press("Escape")  # leave the page as it was
            tab.wait_for_timeout(500)
            overview = parse_overview(text_lines(tab))  # the page has had time to fill
            overview.update({k: v for k, v in exact.items() if v is not None})
    except guard.PlaywrightError:
        pass
    return overview


def read_card(ch, tab: Page, today: date | None = None) -> tuple[dict, list[dict], int | None]:
    """(overview, rows, the count the page announces). Loads the whole list: scrolls to its end and
    presses a Load more button until the page stops growing."""
    today = today or date.today()
    if "/link-broken" in tab.url:
        raise FetchError("Axis stopped the card page (its check for automated browsers). Fetch again.")
    try:
        tab.wait_for_load_state("domcontentloaded", timeout=60000)
    except Exception:
        pass
    tab.wait_for_timeout(3000)
    skip_tour(tab)
    overview = read_overview(ch, tab)
    _open_transactions(tab)
    tab.wait_for_timeout(2000)
    seen = same = 0
    for _ in range(MAX_SCROLLS):
        ch.poll()
        n = tab.locator(".transaction-row").count()
        tab.evaluate("() => { for (const e of document.querySelectorAll('*')) if (e.scrollHeight > e.clientHeight + 50) "
                     "e.scrollTop = e.scrollHeight; window.scrollTo(0, document.body.scrollHeight); }")
        more = tab.locator("button, [role=button]").filter(
            has_text=re.compile(r"^\s*(load more|view more|show more|see more)\s*$", re.I))
        if more.count() and more.first.is_visible():
            human.click(more.first)
        tab.wait_for_timeout(600)
        same = same + 1 if n == seen else 0
        seen = n
        if same >= 2:
            break
    announced = re.search(r"All Transactions\s*\(\s*(\d+)\s*\)", " ".join(text_lines(tab)))
    rows = dedupe(parse_rows(tab.evaluate(ROWS_JS), today))
    count = int(announced.group(1)) if announced else None
    if overview["outstanding"] is None:
        overview["outstanding"], overview["why_no_owed"] = owed_from_rows(overview, rows, count)
    return overview, rows, count
