"""ICICI pages, ported from the old icici-statement-fetcher's probe.py:
the login QR on its canvas, the sidenav menus, the credit card page's
figures and its transaction list. Only the parts a fetch uses are kept.

Never `page.goto()` an in-app route once logged in (ICICI ends the session,
as HDFC does), and never click the card page's eye toggle: it unmasks the
card number and asks for an OTP for data this fetcher does not need.
"""
from __future__ import annotations

import re
import time
from datetime import date

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import TimeoutError as PlaywrightTimeoutError

from . import popups

# Login is done when the page stops being the login page. Checked against
# the URL and against the text, because a bank's SPA often keeps the URL
# while swapping the whole view.
_LOGGED_OUT_URL = re.compile(r"login|signin|sign-in", re.I)
_LOGGED_IN_TEXT = re.compile(r"log ?out|sign ?out|dashboard|my accounts|account summary", re.I)

# The login page opens on the User ID tab; the QR is only drawn once its
# own tab is selected, into a <canvas>. Confirmed live: the tabs are
# <button class="tab-btn" data-tts="User ID" | "Mobile No" | "QR code">.
_QR_TAB = "button.tab-btn[data-tts='QR code']"
_QR_CANVAS = "canvas"
# How often the canvas is re-screenshotted while waiting for the scan.
# ICICI replaces the code every 30 seconds, so this is about noticing a
# redraw quickly, not about keeping up with one.
_QR_POLL_S = 2.0
# After about four codes (90-120 seconds, measured) ICICI removes the
# canvas altogether: no refresh button, no "expired" message, just the QR
# tab sitting empty. Clicking the tab again sometimes starts a fresh run of
# codes — it did once out of four live runs, and the others found no canvas
# at all 8 seconds after the click — so the wait tries this many times and
# then tells the widget the code is dead rather than leaving a retired one
# in the popup.
_QR_REVIVALS = 3
# How many seconds to keep screenshotting after a revival click before
# giving up on it: the component redraws asynchronously.
_QR_REVIVAL_TRIES = 8


def _text(page) -> str:
    """The page's visible text, or "" if the page has gone (the site closes
    it on us often enough that every caller has to cope)."""
    try:
        return " ".join(page.locator("body").inner_text().split())
    except PlaywrightError:
        return ""



# The canvas as a PNG data URL: its own pixels, so the bytes are the same
# for the same code (a screenshot could differ by anti-aliasing).
_CANVAS_PNG_JS = """(c) => { try { return c.toDataURL('image/png'); } catch (e) { return ''; } }"""


def capture_qr(page) -> bytes:
    """The QR canvas as PNG bytes, or b"" once it has gone (login done, the
    page navigating, the canvas detached). Never raises: the wait loop asks
    for this every couple of seconds and a missed read is not a failed
    login. The canvas's own PNG first; a screenshot when the canvas will not
    give one."""
    from ...qr import png_from_data_url

    try:
        canvas = page.locator(_QR_CANVAS).first
        if not canvas.count():
            return b""
        png = png_from_data_url(canvas.evaluate(_CANVAS_PNG_JS))
        return png or canvas.screenshot(timeout=5000)
    except (PlaywrightError, PlaywrightTimeoutError):
        return b""


def _ask_for_a_new_code(page) -> bytes:
    """Re-selects the QR tab, which makes ICICI draw codes again after it
    has given up, and returns the new canvas (b"" if nothing came back).

    The canvas is screenshotted again each second rather than waited for
    with wait_for_selector: on a live page the visibility wait timed out
    while a plain screenshot a second or two after the click returned the
    new code."""
    try:
        tab = page.locator(_QR_TAB)
        if not tab.count():
            return b""
        _click(tab, "the QR tab")
        for attempt in range(_QR_REVIVAL_TRIES):
            page.wait_for_timeout(1000)
            shot = capture_qr(page)
            if shot:
                return shot
            if attempt == _QR_REVIVAL_TRIES - 1:
                print(f"      (nothing drawn {_QR_REVIVAL_TRIES}s after the click; "
                      f"{page.locator(_QR_CANVAS).count()} canvas element(s) on the page)",
                      flush=True)
    except (PlaywrightError, PlaywrightTimeoutError):
        pass
    return b""



def _visible(locator):
    """The visible match, falling back to the first — the sidenav exists
    twice over, and the hidden copy is the one text matching finds."""
    try:
        shown = locator.locator("visible=true")
        if shown.count():
            return shown.first
    except PlaywrightError:
        pass
    return locator.first


def _click(locator, what: str) -> bool:
    """Click, and if Playwright will not (hidden, covered, mid-animation),
    dispatch the element's own click. Returns whether either worked."""
    target = _visible(locator)
    try:
        target.scroll_into_view_if_needed(timeout=3000)
    except (PlaywrightError, PlaywrightTimeoutError):
        pass
    try:
        target.click(timeout=6000)
        return True
    except (PlaywrightError, PlaywrightTimeoutError) as exc:
        print(f"    click refused ({str(exc).splitlines()[0][:60]}); closing popups and trying again",
              flush=True)
    # Most refusals are a modal over the page: close it and click for real.
    if popups.dismiss(target.page):
        try:
            target.click(timeout=6000)
            return True
        except (PlaywrightError, PlaywrightTimeoutError):
            pass
    print("    dispatching the click directly", flush=True)
    try:
        target.evaluate("el => el.click()")
        return True
    except PlaywrightError as exc:
        print(f"    could not click {what}: {str(exc).splitlines()[0][:70]}", flush=True)
        return False


def _menu_items(page) -> list:
    try:
        items = page.locator("[role=menuitem], [role=menu] a, .dropdown a, .submenu a, "
                             "[class*=menu i] a, [class*=dropdown i] a").all_inner_texts()
    except PlaywrightError:
        return []
    return [" ".join(i.split()) for i in items if i.strip()][:40]


def open_menu(page, label: str) -> list:
    """Opens a top-nav menu (hover first: several only open that way) and
    returns the items it revealed."""
    try:
        # innerText is the rendered text, so "Accounts" in the markup
        # arrives here as "ACCOUNTS"; match either.
        nav = page.get_by_text(re.compile(rf"^{re.escape(label)}$", re.I))
        if nav.count() == 0:
            return []
        shown = _visible(nav)
        try:
            shown.hover(timeout=5000)
            page.wait_for_timeout(700)
        except (PlaywrightError, PlaywrightTimeoutError):
            pass
        items = _menu_items(page)
        if not items:
            _click(nav, label)
            page.wait_for_timeout(1200)
            items = _menu_items(page)
        return items
    except (PlaywrightError, PlaywrightTimeoutError):
        return []



#   "Test Card RuPay -1234 ₹ 0 Min amount due ₹0 … 1111 **** **** 1234 …
#    Total spent + ₹10 C.R. Total amount due ₹0
#    Available credit limit ₹1,000 … ₹1,000 TOTAL CARD LIMIT"
_CARD_FIELDS = (
    # The card's name and last four are read by _read_card(), not a pattern:
    # the name is whatever title-case words (and acronyms such as ICICI or
    # VISA) sit in front of "-1234", with the all-caps nav dropped.
    ("number", re.compile(r"(\d{4}(?:\s+\*{4}){2}\s+\d{4})")),
    ("holder", re.compile(r"([A-Z][A-Z ]{4,30})\s+\d{4}(?:\s+\*{4})")),
    # Wordings differ between cards and page versions, so each figure has a few
    # spellings and the rupee mark is optional ("Rs", "INR" or nothing at all).
    ("minimumDue", re.compile(r"Min(?:imum)?\.? (?:amount )?due\s*[:\-]?\s*(?:₹|Rs\.?|INR)?\s?([\d,]+(?:\.\d{2})?)", re.I)),
    ("totalDue", re.compile(r"(?<!Min )(?<!Min\. )(?<!Minimum )(?:Total (?:amount )?due|Total outstanding|Amount due|Outstanding (?:amount|balance))\s*[:\-]?\s*(?:₹|Rs\.?|INR)?\s?([\d,]+(?:\.\d{2})?)", re.I)),
    ("spentThisCycle", re.compile(r"Total spent\s*([+-])?\s*₹\s?([\d,]+(?:\.\d{2})?)\s*(C\.R\.|D\.R\.)?", re.I)),
    ("availableLimit", re.compile(r"Available (?:credit )?limit\s*[:\-]?\s*(?:₹|Rs\.?|INR)?\s?([\d,]+(?:\.\d{2})?)", re.I)),
    # The strict original first; the looser wordings only when it found nothing, and never
    # the "Available credit limit" figure.
    ("totalLimit", re.compile(r"₹\s?([\d,]+(?:\.\d{2})?)\s*TOTAL CARD LIMIT", re.I)),
    ("totalLimit", re.compile(r"(?:₹|Rs\.?|INR)?\s?([\d,]+(?:\.\d{2})?)\s*TOTAL (?:CARD |CREDIT )?LIMIT", re.I)),
    ("totalLimit", re.compile(r"(?<!Available )(?:Total |Card |Credit )limit\s*[:\-]?\s*(?:₹|Rs\.?|INR)?\s?([\d,]+(?:\.\d{2})?)", re.I)),
)
_FACE = re.compile(r"\d{4}(?:\s+\*{4}){2}\s+(\d{4})(?!\d)")
_NO_TRANSACTIONS = re.compile(r"no transactions in this billing cycle", re.I)
_DUE_IN = re.compile(r"DUE IN\s+\d+\s+days?\s+([A-Za-z]{3})[A-Za-z]*\.?\s+(\d{1,2}),?\s+(\d{4})", re.I)


# Capitals that belong to a card's name; any other all-caps word in front of
# it is the page's nav ("CUSTOMER SERVICE Test Card RuPay -1234").
_NAME_ACRONYMS = {"ICICI", "VISA", "HDFC", "SBI", "AXIS", "UPI", "RUPAY", "MASTERCARD", "AMEX", "NFC"}
_CARD_LAST4 = re.compile(r"(?<![\d*])-\s?(\d{4})(?!\d)")


def _read_card(text: str, last4: str | None = None) -> dict:
    """"Test Shop ICICI Bank VISA -1234 ₹ 0", "Test ... -1234" (the chip
    cut by CSS) and "Test Card RuPay -5678 ₹ 0" -> name and last four. The row of
    cards names every card, whichever one is open: `last4` says which one is meant."""
    for m in _CARD_LAST4.finditer(text):
        if last4 and m.group(1) != last4:
            continue
        before = re.sub(r"(?:\.{2,}|…)\s*$", "", text[:m.start()].rstrip()).split()
        words: list[str] = []
        for word in reversed(before[-8:]):
            if not word.isalpha() or (word.isupper() and word not in _NAME_ACRONYMS):
                break
            words.append(word)
        if words:
            return {"cardName": " ".join(reversed(words)), "last4": m.group(1)}
    return {}


def card_details(text: str) -> dict:
    """The card's figures, read out of the page's visible text. Only what
    is actually there — a field the page did not print is left out rather
    than guessed, so the gap is visible in the printout."""
    # The number on the face of the card is the open card's. The first name on the page is only
    # the first card of the row: with two cards the second one was taken for the first.
    face = _FACE.search(text)
    found: dict = _read_card(text, face.group(1) if face else None)
    if face:
        found["last4"] = face.group(1)
    for name, pattern in _CARD_FIELDS:
        if name in found:
            continue                      # an earlier, stricter spelling already read it
        m = pattern.search(text)
        if not m:
            continue
        if name == "spentThisCycle":
            sign, amount, marker = m.group(1) or "", m.group(2), (m.group(3) or "").upper()
            # "+ ₹10 C.R." is money the bank owes back, not spend.
            found["spentThisCycle"] = f"{'-' if marker == 'C.R.' else sign}₹{amount}"
        else:
            value = next((g for g in m.groups() if g), None)
            if value is None:
                continue
            found[name] = value if name in ("number", "holder") else f"₹{value}"
    if "last4" not in found and found.get("number"):
        found["last4"] = found["number"][-4:]       # the masked number ends in the last four
    if _NO_TRANSACTIONS.search(text):
        found["transactionsThisCycle"] = "none"
    due = _DUE_IN.search(text)
    if due:                               # "DUE IN 17 days Nov 30, 2026" -> "Due on 30 Nov 2026"
        found["dueText"] = f"Due on {int(due.group(2))} {due.group(1).title()} {due.group(3)}"
    return found


def open_card(page) -> str | None:
    """The last four of the card that is open now, from its face."""
    m = _FACE.search(_text(page))
    return m.group(1) if m else None


_CYCLE = re.compile(r"Billing cycle\s*\(\s*(\d{1,2})\s+([A-Za-z]{3})[a-z]*\s*-\s*\d{1,2}\s+[A-Za-z]{3}", re.I)
_STATEMENT = re.compile(r"Total statement amount\s*₹\s?([\d,]+(?:\.\d{1,2})?)\s*Amount paid\s*₹\s?([\d,]+(?:\.\d{1,2})?)", re.I)


def last_close(text: str, today: date | None = None) -> str | None:
    """"Billing cycle(15 Nov - 16 Dec)" on the CURRENT tab: the cycle that runs
    now. Its first day is the day the last bill closed."""
    today = today or _today()
    m = _CYCLE.search(text)
    month = _MONTHS.get(m.group(2).title()) if m else None
    if not month:
        return None
    for year in (today.year, today.year - 1):
        try:
            d = date(year, month, int(m.group(1)))
        except ValueError:
            continue
        if d <= today:
            return d.isoformat() if (today - d).days <= 62 else None
    return None


def bill_breakdown(page) -> dict:
    """The page's own "Amount Due Breakdown": {statementAmount, amountPaid}. It
    is in the page also while its small window is closed; nothing is clicked."""
    try:
        text = page.evaluate("() => document.body.textContent || ''")
    except PlaywrightError:
        return {}
    m = _STATEMENT.search(re.sub(r"\s+", " ", text))
    return {"statementAmount": f"₹{m.group(1)}", "amountPaid": f"₹{m.group(2)}"} if m else {}


# No OTP step here, deliberately. Earlier runs kept hitting one, and it
# turned out the probe summoned it itself by clicking the card page's eye
# toggle, which unmasks the card number and expiry. Nothing this fetcher
# needs is behind an OTP, so there is nothing to type: if a future page
# does ask for one, add the step then, rather than carrying code for a
# prompt that only ever fired by mistake.



# --- the card page fills in in stages -------------------------------------------
# A fixed pause read the page while it still showed only the nav. These wait
# for the content itself.

_PAGE_READY_FIGURE = re.compile(r"Total amount due|Available credit limit", re.I)
_PAGE_READY_CARD = re.compile(r"-\s?\d{4}")
_DATE_LEAF = re.compile(r"^\d{1,2} [A-Z][a-z]{2}$")

_DATE_LEAVES_JS = r"""() => {
  const rendered = e => { const r = e.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden'; };
  const DATE = /^\d{1,2} [A-Z][a-z]{2}$/;
  return [...document.querySelectorAll('body *')]
    .filter(e => e.children.length === 0 && DATE.test((e.textContent || '').trim()) && rendered(e))
    .map(e => e.textContent.trim());
}"""


def date_leaves(page) -> list[str]:
    try:
        return page.evaluate(_DATE_LEAVES_JS)
    except PlaywrightError:
        return []


def rows_now(page) -> list:
    """The rows on the page as they are, to see that they change."""
    try:
        return page.evaluate(_ROWS_JS) or []
    except PlaywrightError:
        return []


def wait_for_card_page(page, timeout: float = 45.0, poll: float = 1.0) -> bool:
    """Until the page shows a figure label and a card number. Prints what
    happened; returns whether the content arrived."""
    start = time.monotonic()
    while True:
        text = _text(page)
        if _PAGE_READY_FIGURE.search(text) and _PAGE_READY_CARD.search(text):
            print(f"  card page content ready after {time.monotonic() - start:.0f} s", flush=True)
            return True
        if time.monotonic() - start >= timeout:
            print(f"  the card page was still empty after {timeout:.0f} s", flush=True)
            return False
        page.wait_for_timeout(int(poll * 1000))


def wait_for_transactions(page, timeout: float = 15.0, poll: float = 1.0) -> bool:
    """Until the first transaction row (a date leaf) or the page's own
    "no transactions" text is there."""
    start = time.monotonic()
    while True:
        if date_leaves(page) or _NO_TRANSACTIONS.search(_text(page)):
            return True
        if time.monotonic() - start >= timeout:
            print(f"  no transaction row appeared within {timeout:.0f} s", flush=True)
            return False
        page.wait_for_timeout(int(poll * 1000))


# --- transactions ---------------------------------------------------------------

_MONTHS = {m: i for i, m in enumerate(
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"], 1)}
_STATUS_WORDS = ("Unbilled", "Billed", "Received", "Pending")
_AMOUNT = re.compile(r"([+\-−–])?\s*₹\s*([\d,]+(?:\.\d+)?)")
_REWARDS = re.compile(r"Rewards\s*:?\s*([+\-]?\s*\d+)", re.I)
_CREDIT_NAME = re.compile(r"received|payment", re.I)


def _today() -> date:
    return date.today()


# Each transaction row, found by structure: a leaf holding "7 Nov", then the
# nearest ancestor with exactly one such leaf, a rupee amount and the
# status/rewards line (else the nearest with just the amount). Class names
# are not used. The amount's own computed colour carries the direction.
_ROWS_JS = r"""() => {
  const DATE = /^\d{1,2} [A-Z][a-z]{2}$/;
  const isDate = e => e.children.length === 0 && DATE.test((e.textContent || '').trim());
  const rendered = e => { const r = e.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden'; };
  const leaves = [...document.querySelectorAll('body *')].filter(e => isDate(e) && rendered(e));
  const out = [];
  for (const d of leaves) {
    let el = d.parentElement, row = null, bare = null;
    while (el && el !== document.body) {
      const n = [...el.querySelectorAll('*')].filter(isDate).length;
      if (n > 1) break;
      const t = el.innerText || '';
      if (n === 1 && t.includes('₹')) {
        // the date and amount often share a small wrapper that lacks the name:
        // keep climbing until the status / rewards line is inside too
        if (/Rewards|Unbilled|Billed|Received|Pending/i.test(t)) { row = el; break; }
        bare = bare || el;
      }
      el = el.parentElement;
    }
    row = row || bare;
    if (!row) continue;
    const amounts = [...row.querySelectorAll('*')].filter(
      e => (e.textContent || '').includes('₹') && ![...e.children].some(c => (c.textContent || '').includes('₹')));
    const a = amounts[0];
    out.push({
      date: d.textContent.trim(),
      lines: (row.innerText || '').split('\n').map(s => s.trim()).filter(Boolean),
      color: a ? getComputedStyle(a).color : '',
      // The bank's own number of the payment. It is on the page but not shown.
      ref: ((row.querySelector('[class*=billNumber]') || {}).textContent || '').replace(/\D/g, ''),
    });
  }
  return out;
}"""


def _rgb(color: str):
    m = re.match(r"rgba?\(\s*(\d+)[ ,]+(\d+)[ ,]+(\d+)", color or "")
    return tuple(int(x) for x in m.groups()) if m else None


def _colour_direction(color: str) -> str | None:
    """red-ish (r > g) = debit, green-ish (g > r) = credit, grey = None."""
    rgb = _rgb(color)
    if not rgb or rgb[0] == rgb[1]:
        return None
    return "debit" if rgb[0] > rgb[1] else "credit"


def parse_row(raw: dict) -> dict | None:
    """One scraped row ({date, lines, color}) -> merchant, amount (positive),
    direction and the rest. None when it has no readable amount."""
    lines = raw.get("lines") or []
    amount_line = next((l for l in lines if "₹" in l), None)
    m = _AMOUNT.search(amount_line or "")
    if not m:
        return None
    sign, amount = m.group(1) or "", float(m.group(2).replace(",", ""))
    if not sign:                                      # a sign printed on a line of its own
        i = lines.index(amount_line)
        if i and lines[i - 1] in ("+", "-", "−", "–"):
            sign = lines[i - 1]
    status = next((w for l in lines for w in _STATUS_WORDS if re.search(rf"\b{w}\b", l, re.I)), "")
    status = status.capitalize()
    r = next((_REWARDS.search(l) for l in lines if "rewards" in l.lower()), None)
    rewards = int(re.sub(r"\s+", "", r.group(1))) if r else None
    name = next((l for l in lines if l != raw.get("date") and "₹" not in l and "rewards" not in l.lower()
                 and l not in ("+", "-", "−", "–") and not _DATE_LEAF.match(l)
                 and l.capitalize() not in _STATUS_WORDS), "")
    name = re.sub(r"\s*(?:-\s*)?(?:\.{3}|…)\s*$", "", name).strip()
    by_colour = _colour_direction(raw.get("color", ""))
    by_words = "credit" if (status == "Received" or _CREDIT_NAME.search(name) or sign == "+") else "debit"
    if by_colour is None:
        direction, certain = by_words, False
    elif by_colour == by_words:
        direction, certain = by_colour, True
    else:                                             # the signals disagree: the status word decides
        direction, certain = ("credit" if status == "Received" else "debit"), False
    return {"merchant": name, "date_text": raw["date"], "amount": amount, "direction": direction,
            "sign_certain": certain, "sign": sign, "status": status, "rewards": rewards, "color": raw.get("color", ""),
            "ref": raw.get("ref") or ""}


def assign_years(date_texts: list[str], today: date | None = None) -> list[date | None]:
    """"7 Nov" has no year. The list is newest first: start from this year
    (a date still ahead of today is last year's); when the month number goes
    up while walking down the list, the year drops by one."""
    today = today or _today()
    year, prev_month, out = today.year, None, []
    for text in date_texts:
        day_s, mon = text.split()
        month = _MONTHS.get(mon)
        if month is None:
            out.append(None)
            continue
        if prev_month is not None and month > prev_month:
            year -= 1
        try:
            d = date(year, month, int(day_s))
            if prev_month is None and d > today:
                year -= 1
                d = date(year, month, int(day_s))
        except ValueError:
            d = None
        prev_month = month
        out.append(d)
    return out


def _letters(name: str) -> str:
    return re.sub(r"[^a-z]", "", name.lower())


def _key(row: dict) -> tuple:
    """(day-month text, signed amount, first 8 letters of the name): the
    same row has the same key in a pass that shows a truncated name and in
    one that shows the full name."""
    signed = -row["amount"] if row["direction"] == "debit" else row["amount"]
    return (row["date_text"], round(signed, 2), _letters(row["merchant"])[:8])


def _jumps_back_up(text: str, before: str) -> bool:
    """The list is newest first. True when this day is newer than the row above
    it, so the page started to repeat itself. December below January is only
    the year before."""
    def at(t: str) -> tuple[int, int]:
        day_s, mon = t.split()
        return _MONTHS.get(mon) or 0, int(day_s)
    (month, day_), (month0, day0) = at(text), at(before)
    return (month, day_) > (month0, day0) and month - month0 <= 6


def dedupe_passes(rows: list[dict]) -> list[dict]:
    """The page can hold the list several times over: the loader appends it
    again, the button was pressed twice, or the next page begins with rows of
    the last one. Split the sequence into passes. A new pass starts where the
    first row's key, and the second's, come round again, or where a row that
    was seen comes again out of the order of the days. Then merge the passes as
    a multiset union, in the order of the days: per key the largest count seen
    in any one pass, and the longest name seen. Two genuine identical rows
    survive; a repeat adds nothing."""
    if not rows:
        return []
    keys = [_key(r) for r in rows]
    starts = [0]
    for i in range(1, len(rows)):
        whole = keys[i] == keys[0] and not (len(rows) - i >= 2 and keys[i + 1] != keys[1])
        part = keys[i] in keys[starts[-1]:i] and _jumps_back_up(rows[i]["date_text"], rows[i - 1]["date_text"])
        if whole or part:
            starts.append(i)
    out: list[dict] = []
    for a, b in zip(starts, starts[1:] + [len(rows)]):
        used: set[int] = set()                     # rows of `out` that this pass has met
        at = -1                                    # where the row above stands in `out`
        for r in rows[a:b]:
            k, ref = _key(r), r.get("ref") or ""
            # Two different numbers of the bank are two payments, however equal the rest is.
            same = [n for n, o in enumerate(out) if id(o) not in used and _key(o) == k
                    and (not ref or not o.get("ref") or o["ref"] == ref)]
            if same:
                at = next((n for n in same if ref and out[n].get("ref") == ref), same[0])
                if ref and not out[at].get("ref"):
                    out[at]["ref"] = ref
            else:
                at += 1
                out.insert(at, dict(r))
            used.add(id(out[at]))
    best_name: dict[tuple, str] = {}
    for r in rows:
        k = _key(r)
        if len(r["merchant"]) > len(best_name.get(k, "")):
            best_name[k] = r["merchant"]
    return [{**r, "merchant": best_name.get(_key(r), r["merchant"])} for r in out]


def one_of_each(rows: list[dict]) -> list[dict]:
    """After a bill closes, the page shows some payments in two places: under
    "Unbilled" and under "Billed". Such a pair is one payment, and the billed
    row stays. Rows with the bank's own number: the same number is the same
    payment, another number is another one. Rows without it: the same day,
    amount and name, one in each place. Two equal rows in one place are two
    payments."""
    drop: set[int] = set()
    for i, r in enumerate(rows):
        for j in range(i + 1, len(rows)):
            o = rows[j]
            if i in drop or j in drop:
                continue
            refs = r.get("ref") or "", o.get("ref") or ""
            places = {r.get("status"), o.get("status")}
            # The bank's own number: one payment, also when the two places give it another day.
            one = all(refs) and refs[0] == refs[1] and _key(r)[1] == _key(o)[1] and _key(r)[2][:4] == _key(o)[2][:4]
            if _key(r) != _key(o) and not one:
                continue
            if all(refs):
                if refs[0] != refs[1]:
                    continue
            elif places != {"Billed", "Unbilled"}:
                continue
            gone, stays = (i, j) if o.get("status") == "Billed" else (j, i)
            drop.add(gone)
            if len(rows[gone]["merchant"]) > len(rows[stays]["merchant"]):
                rows[stays] = {**rows[stays], "merchant": rows[gone]["merchant"]}
    return [r for i, r in enumerate(rows) if i not in drop]


def _scrape(page) -> list[dict]:
    try:
        scraped = page.evaluate(_ROWS_JS)
    except PlaywrightError:
        return []
    return [row for row in (parse_row(raw) for raw in scraped) if row is not None]


def unique_count(page) -> int:
    return len(dedupe_passes(_scrape(page)))


def read_transactions(page, today: date | None = None, max_age_days: int = 400) -> list[dict]:
    """The transaction rows on screen now, newest first, each with
    merchant, date (ISO), amount (positive), direction ('debit'/'credit'),
    sign_certain, status and rewards. Repeated passes of the list are
    merged first (see dedupe_passes); years are assigned afterwards."""
    raw_rows = _scrape(page)
    parsed = one_of_each(dedupe_passes(raw_rows))
    if len(parsed) != len(raw_rows):
        print(f"  the page held {len(raw_rows)} rows in the DOM; {len(parsed)} are unique", flush=True)
    dates = assign_years([r["date_text"] for r in parsed], today)
    today = today or _today()
    rows = []
    for row, d in zip(parsed, dates):
        if d is None:
            continue
        rows.append({**row, "date": d.isoformat()})
    return rows


_MORE = re.compile(r"view more transactions", re.I)
_MORE_SELECTOR = "div.viewMoreTransaction button"


def _more_button(page):
    """The VIEW MORE button: the real selector first, the text as fallback.
    None when no rendered one is there."""
    for loc in (page.locator(_MORE_SELECTOR), page.get_by_text(_MORE)):
        try:
            shown = loc.locator("visible=true")
            if shown.count():
                return shown.first
        except PlaywrightError:
            continue
    return None


def load_all_transactions(page, max_clicks: int = 40, max_age_days: int = 400) -> tuple[list[dict], bool]:
    """Reads the list, pressing VIEW MORE TRANSACTIONS until the button goes,
    a press adds no UNIQUE row (the DOM count is not trusted: the page may
    repeat the list), `max_clicks` or the oldest row is more than
    `max_age_days` old. Returns (rows, complete): complete only when the
    button went, so the whole cycle was read."""
    complete = False
    for click in range(max_clicks + 1):
        button = _more_button(page)
        if button is None:
            complete = True
            break
        if click == max_clicks:
            print(f"  stopped after {max_clicks} presses of VIEW MORE", flush=True)
            break
        unique = read_transactions(page, max_age_days=10**6)
        if unique and (_today() - date.fromisoformat(unique[-1]["date"])).days > max_age_days:
            break
        before = len(unique)
        if not _click(button, "VIEW MORE TRANSACTIONS"):
            break
        for _ in range(8):
            page.wait_for_timeout(1000)
            if unique_count(page) > before:
                break
        else:
            print(f"  VIEW MORE added no unique rows (still {before}); stopping", flush=True)
            break
    return read_transactions(page, max_age_days=max_age_days), complete

