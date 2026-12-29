"""ICICI: the saved login (user id and password) or a QR login, then every
credit card on the card page, written as protocol lines (docs/PROTOCOL.md).
Ported from the old icici-statement-fetcher.

The old fetcher read credit cards only (the profile it was written for has
no savings account at ICICI), so this one does too.
"""
from __future__ import annotations
from ... import screen

import os
import re
from contextlib import suppress
from datetime import date, datetime
from pathlib import Path

from playwright.sync_api import Error as PlaywrightError

from ...network import card_network
from ...protocol import Channel, minor
from ...qr import QrSender
from ..guard import FetchError, install_page_guards, launch_with_install
from . import config, login, popups, reader, statements

_DESKTOP_USER_AGENT = (
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) "
    "Chrome/131.0.0.0 Safari/537.36"
)
HEADED = os.environ.get("ICICI_HEADED") == "1"
CARD_MENU = "CARDS"
CARD_ITEM = re.compile(r"credit card", re.I)
PILLS = "#cardPillContainer .pill"
EYE = re.compile(r"eye", re.I)


def money(text: str | None) -> float | None:
    """"₹1,234.50" or "-₹40" -> rupees; None when there is no figure."""
    m = re.search(r"(-)?\s*₹?\s*([\d,]+(?:\.\d+)?)", text or "")
    if not m:
        return None
    value = float(m.group(2).replace(",", ""))
    return -value if m.group(1) else value


def card_lines(txns: list[dict], window_from: str | None) -> tuple[list[dict], list[str]]:
    """The rows to send, oldest first, as {date, text, amount (signed)}, and
    warnings. "Pending" rows are left out: they change before they settle.
    Rows from before `window_from` are already saved and are left out too."""
    warnings = []
    out = []
    for t in reversed(txns):
        if t.get("status") == "Pending":
            continue
        if window_from and t["date"] < window_from:
            continue
        signed = -t["amount"] if t["direction"] == "debit" else t["amount"]
        if signed == 0:
            continue
        out.append({"date": t["date"], "text": t["merchant"] or "Card line", "amount": signed,
                    "raw": f"{t.get('sign', '')}₹{t['amount']}"})
    if any(not t.get("sign_certain", True) for t in txns):
        warnings.append("Some ICICI card lines had no clear debit or credit mark; check their signs.")
    return out, warnings


def card_balance(card: dict) -> tuple[int | None, bool]:
    """(What the card owes now in paise, is it worked out?). ICICI prints no
    total, but the limit less what is left of it is one, below zero when the
    card holds money. "Amount due" plus "spent this cycle" is only a guess: a
    credit from the last cycle is in neither, so it is marked as worked out."""
    limit, left = money(card.get("totalLimit")), money(card.get("availableLimit"))
    if limit and left is not None:
        return minor(limit) - minor(left), False
    # "Total spent" is the page's word for all that is owed now, the bill too:
    # the bill, plus the spends since, less what was paid.
    due, spent = money(card.get("totalDue")), money(card.get("spentThisCycle"))
    if due is None and spent is None:
        return None, True
    return minor(spent if spent is not None else due), True


def not_billed(card: dict, owed: int | None) -> int | None:
    """What belongs to the next bill: all that is owed, less what the page asks for now."""
    due = money(card.get("totalDue"))
    return max(owed - minor(due), 0) if owed is not None and due is not None else None


def card_bill(card: dict) -> dict:
    """The last bill: {due_on, statement_minor, min_due_minor}; each None when not shown.
    The bill's own amount when the page has it, else what the page still asks for."""
    due = None
    if card.get("dueText"):
        with suppress(ValueError):
            due = datetime.strptime(card["dueText"], "Due on %d %b %Y").date().isoformat()
    asked, least = money(card.get("totalDue")), money(card.get("minimumDue"))
    amount = (money(card.get("statementAmount")) or asked) if asked else None
    return {"due_on": due, "statement_minor": minor(amount) if amount else None,
            "min_due_minor": minor(least) if due and least else None}


def _open_card_page(ch: Channel, page) -> None:
    ch.send("progress", stage="card", msg="Opening your ICICI credit cards…")
    popups.dismiss(page)
    items = reader.open_menu(page, CARD_MENU)
    target = next((i for i in items if CARD_ITEM.search(i)), None)
    if not target:
        raise FetchError("No credit card entry in ICICI's CARDS menu.")
    if not reader._click(page.get_by_text(re.compile(rf"^\s*{re.escape(target)}\s*$", re.I)), target):
        raise FetchError("Could not open ICICI's credit card page.")
    if reader.wait_for_card_page(page):
        reader.wait_for_transactions(page)
    popups.dismiss(page)


def _pill_last4(page, index: int) -> str | None:
    """The last four in the name of a card of the row: title="<name>-<last4>"."""
    pill = page.locator(PILLS).nth(index)
    with suppress(PlaywrightError):
        name = pill.locator("[title]").first
        words = (name.get_attribute("title", timeout=2000) if name.count() else "") or pill.inner_text(timeout=2000)
        if m := re.search(r"-\s?(\d{4})\s*(?!\d)", words):
            return m.group(1)
    return None


def _full_name(page, last4: str) -> str:
    """The card's whole name from the row, where the words on the page are cut short ("Test Sh...")."""
    with suppress(PlaywrightError, AttributeError):
        name = page.locator(f"{PILLS} [title$='{last4}']").first
        if name.count():
            return re.sub(r"\s*-\s?\d{4}\s*$", "", name.get_attribute("title", timeout=2000) or "")
    return ""


def _drawn(page) -> tuple[dict, list]:
    """What the page shows of a card now: its figures and its rows."""
    figures = reader.card_details(reader._text(page))
    return {k: v for k, v in figures.items() if k not in ("last4", "number", "cardName")}, reader.rows_now(page)


def _all_of_it(page, before: tuple[dict, list], wait_s: float) -> None:
    """The page draws the face, the figures and the rows one by one, and keeps those of the card before until
    then. So: until both are new and stand still for some reads. Two cards can owe nothing both, have no rows
    both, or have one equal row: then the whole wait counts. Only rows of the card before, or its debt to the
    rupee, are never right."""
    last, same = None, 0
    for _ in range(int(wait_s) + 1):
        now = _drawn(page)
        same = same + 1 if now == last else 0
        new = now[0] != before[0] and now[1] != before[1] and not any(r in before[1] for r in now[1])
        if new and same >= 3:
            return
        last = now
        page.wait_for_timeout(1000)
    if last[1] and all(r in before[1] for r in last[1]):
        raise FetchError("the page kept the payments of the card before it, so this card was not read.")
    if last[0] == before[0] and money(last[0].get("totalDue")):
        raise FetchError("the page kept the figures of the card before it, so this card was not read.")


def _show_card(page, index: int, wait_s: float = 20) -> None:
    """Clicks the card's pill (never the eye toggle, which asks for an OTP), and waits until its face is there:
    the page keeps the card before it for some seconds."""
    pill = page.locator(PILLS).nth(index)
    if EYE.search(pill.get_attribute("class") or ""):
        raise FetchError("A card pill looks like the eye toggle; not clicked.")
    want = _pill_last4(page, index)
    face, before = reader.open_card(page), _drawn(page)
    for _ in range(2):
        if not reader._click(pill, f"card pill {index + 1}"):
            raise FetchError(f"Could not open card {index + 1} of ICICI's card list.")
        if reader.wait_for_card_page(page, timeout=30):
            reader.wait_for_transactions(page)
        page.wait_for_timeout(2000)
        popups.dismiss(page)
        for _ in range(int(wait_s)):
            shown = reader.open_card(page)
            if want is None or shown == want:
                # No face at the start: the page still drew the card that is open.
                if face is not None and shown != face:
                    _all_of_it(page, before, wait_s)
                return
            page.wait_for_timeout(1000)
    if shown is None:
        raise FetchError("the page did not say which card it shows, so it was not read.")
    raise FetchError(f"the page stayed on card ••{shown}, so card ••{want} was not read.")


def _pills(page) -> int:
    try:
        return page.locator(PILLS).count()
    except PlaywrightError:
        return 0


def _not_read(known: list[str], seen: set[str], told: list[str]) -> list[str]:
    """A warning for each card of the vault that this login did not read, unless one names it already."""
    return [f"ICICI card ••{c} was not read in this fetch. Does this login still show it?"
            for c in known if c not in seen and not any(f"••{c}" in w for w in told)]


def _read_one(ch: Channel, page, window_from: str | None, seen: set[str],
              first_day: dict[str, str] | None = None, bills: dict[str, dict] | None = None) -> tuple[int, list[str]]:
    text = reader._text(page)
    card = {**reader.card_details(text), **reader.bill_breakdown(page)}
    screen.keep(page, f"Card ••{card.get('last4') or '?'}")
    last4 = card.get("last4")
    if not last4:
        raise FetchError("ICICI's card page did not show a card number.")
    if last4 in seen:
        # Never in silence: a card was left out like this for weeks.
        return 0, [f"ICICI showed card ••{last4} two times, so one of your cards may not be read."]
    seen.add(last4)
    ch.send("progress", stage="card", msg=f"Reading ICICI card ••{last4}…")
    if window_from:
        age = (date.today() - date.fromisoformat(window_from)).days + 1
        txns, _complete = reader.load_all_transactions(page, max_age_days=max(age, 1))
    else:
        # The first fetch: every row the page still lists.
        txns, _complete = reader.load_all_transactions(page, max_clicks=1000, max_age_days=10**6)
    # The page changed under the read: the figures are of one card and the rows of another.
    if (shown := reader.open_card(page)) and shown != last4:
        raise FetchError(f"the page went from card ••{last4} to ••{shown} during the read, so it was not saved.")
    lines, warnings = card_lines(txns, window_from)
    if first_day is not None and lines:
        first_day[last4] = lines[0]["date"]

    ref = f"icici:card:{last4}"
    # The page can cut the card's name short; its number (first four shown) still tells.
    number = card.get("number", "")
    ch.send("account", ext_ref=ref, kind="credit_card", last4=last4, name=f"ICICI card ••{last4}", currency="INR",
            network=card_network(_full_name(page, last4) or card.get("cardName"), number if number.endswith(last4) else ""))

    def fig(key: str) -> int | None:
        v = money(card.get(key))
        return minor(v) if v is not None else None

    owed, guessed = card_balance(card)
    ch.send("card_state", ext_ref=ref, as_of=date.today().isoformat(), outstanding=owed,
            unbilled=not_billed(card, owed), unsettled=None, credits=None,
            available=fig("availableLimit"), limit=fig("totalLimit"), status_text=card.get("dueText", ""),
            estimated=guessed)
    bill = card_bill(card)
    if bill["statement_minor"]:
        # The closing day goes with the bill's own amount only: without it the amount is
        # what is still asked for, and the store must know that (a part payment).
        closed = reader.last_close(text) if card.get("statementAmount") else None
        ch.send("card_cycle", ext_ref=ref, period_from=None, period_to=closed, **bill)
    if bills is not None:
        bills[last4] = bill
    for i, ln in enumerate(lines):
        ch.send("line", ext_ref=ref, posted_on=ln["date"], text=ln["text"], amount_minor=minor(ln["amount"]),
                status_hint="settled", ordinal=i, raw=ln["raw"])
    if owed is not None:
        # What you owe is a negative balance on a card account.
        ch.send("balance", ext_ref=ref, as_of=date.today().isoformat(), amount_minor=-owed)
    if lines:
        ch.send("window", ext_ref=ref, **{"from": lines[0]["date"], "to": lines[-1]["date"]}, complete=_complete)
    return len(lines), warnings


def needs_statements(window_from: str | None) -> bool:
    """Past statements only on a full read ("Fetch all history", or the
    first fetch). A normal fetch reads only the days after the last saved one."""
    return not window_from


def before_saved(rows: list[dict], *days: str | None) -> list[dict]:
    """Only rows before every given day (the page's first line, the first
    saved day): days already saved are never sent again."""
    cut = min((d for d in days if d), default=None)
    return [r for r in rows if cut is None or r["date"] < cut]


def _older_statements(ch: Channel, page, cards: list[str], first_day: dict[str, str],
                      warnings: list[str], history: dict | None = None, bills: dict[str, dict] | None = None) -> int:
    """Lines from past statements, only for days before the card page's
    first line and before the first saved day. Returns lines sent."""
    history = history or {}
    closed: dict[str, str] = {}
    rows = statements.read_all(page, cards, lambda s, m: ch.send("progress", stage=s, msg=m), closed)
    # The statement list is the only place that says when a card's bill closes.
    for last4, day in closed.items():
        bill = (bills or {}).get(last4) or {"due_on": None, "statement_minor": None, "min_due_minor": None}
        ch.send("card_cycle", ext_ref=f"icici:card:{last4}", period_from=None, period_to=day, **bill)
    sent = 0
    for last4 in cards:
        older = before_saved(rows.get(last4, []), first_day.get(last4), history.get(last4))
        if not rows.get(last4):
            warnings.append(f"ICICI card ••{last4}: older statements could not be read.")
        if not older:
            continue
        ref = f"icici:card:{last4}"
        for i, r in enumerate(older):
            ch.send("line", ext_ref=ref, posted_on=r["date"], text=r["text"], amount_minor=minor(r["amount"]),
                    status_hint="settled", ordinal=100_000 + i, raw=r["raw"])
        ch.send("window", ext_ref=ref, **{"from": older[0]["date"], "to": older[-1]["date"]}, complete=True)
        sent += len(older)
    ch.send("progress", stage="statements", msg=f"Older statements: {sent} payments added.")
    return sent


def _log_out(page) -> None:
    """Best effort, so the next login is not refused as a second session."""
    with suppress(PlaywrightError):
        link = page.get_by_text(re.compile(r"^\s*log ?out\s*$", re.I)).first
        if link.count():
            link.click(timeout=5000)
            page.wait_for_timeout(3000)


def run(ch: Channel, hello: dict, workdir: Path) -> dict:
    from playwright.sync_api import sync_playwright

    config.configure(workdir)
    window_from = (hello.get("window") or {}).get("from")
    qr = QrSender(ch.send, config.QR_TTL_S, bank="icici")
    counts = {"cards": 0}
    warnings: list[str] = []

    def status(stage: str, msg: str) -> None:
        ch.send("progress", stage=stage, msg=msg)

    with sync_playwright() as p:
        status("starting", "Opening ICICI net banking…")
        b = launch_with_install(lambda: p.chromium.launch(
            headless=not HEADED, channel="chromium",
            args=["--disable-blink-features=AutomationControlled"]), lambda s, m, **_: status(s, m))
        context = b.new_context(user_agent=_DESKTOP_USER_AGENT, viewport={"width": 1366, "height": 900},
                                device_scale_factor=2)
        page = context.new_page()
        screen.attach(page, ch.send)  # live view for the owner
        install_page_guards(context, page)
        page.set_default_timeout(30_000)
        logged_in = False
        try:
            # Set first: a cancel just after the scan still tries the logout.
            logged_in = True
            creds = hello.get("credentials") or {}
            user_id, password = creds.get("username", ""), creds.get("password", "")
            if not (user_id and password and login.credentials_login(page, user_id, password, status)):
                login.qr_login(page, qr, ch.poll, status)
            screen.logged_in(page, "ICICI")
            _open_card_page(ch, page)
            seen: set[str] = set()
            first_day: dict[str, str] = {}
            bills: dict[str, dict] = {}
            n = _pills(page)
            for i in range(max(n, 1)):
                try:
                    if n > 1:
                        _show_card(page, i)
                    got, notes = _read_one(ch, page, window_from, seen, first_day, bills)
                    counts["cards"] += got
                    warnings.extend(notes)
                except FetchError as exc:
                    if n <= 1:
                        raise
                    screen.trouble(page, f"Card {i + 1} was not read")
                    warnings.append(f"ICICI card {i + 1}: {exc.message}")
            if not seen:
                raise FetchError("No ICICI card could be read.")
            warnings.extend(_not_read(hello.get("open_cards") or [], seen, warnings))
            history = hello.get("history_from") or {}
            if needs_statements(window_from):
                # Full read only: the card page lists only recent months;
                # older ones come from the past statements.
                counts["cards"] += _older_statements(ch, page, sorted(seen), first_day, warnings, history, bills)
        finally:
            screen.last(page)
            if logged_in:
                ch.send("progress", stage="logout", msg="Logging out of ICICI…")
                _log_out(page)
            with suppress(Exception):
                context.close()
            with suppress(Exception):
                b.close()
    return {"counts": counts, "warnings": list(dict.fromkeys(warnings))}
