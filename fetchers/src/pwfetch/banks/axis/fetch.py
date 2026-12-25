"""Axis: password login with the login OTP (and the security questions Axis
asks for a new browser), then the savings account's detailed statement,
written as protocol lines (docs/PROTOCOL.md). Ported from the old
axis-statement-fetcher.

After the savings account it reads the credit cards: the CARDS menu, then each
card's own page (a new tab; see card.py) with its figures and its Transactions
list. A card that cannot be read is a warning; the savings lines are kept. The
Accounts page's "last ten" list adds the savings payments the statement does
not list yet (recent.py). The browser profile is kept between fetches (`session_state`), so Axis
sees the same device and asks its security questions less often.
"""
from __future__ import annotations
from ... import screen

import os
from contextlib import suppress
from datetime import date, timedelta
from pathlib import Path

from ...protocol import Channel, minor
from .. import guard
from ..guard import (ActionNeeded, FetchError, PlaywrightError, fail, install_page_guards,
                     launch_with_install)
from . import account, card, config, login, popups, recent, statements, transactions

_DESKTOP_USER_AGENT = (
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) "
    "Chrome/131.0.0.0 Safari/537.36"
)
HEADED = os.environ.get("AXIS_HEADED") == "1"
ACCOUNTS_NAV = "#navList1"
LOGOUT_BUTTON = ".logoutButtonDesktop"


def statement_lines(windows: list[list[transactions.Txn]]) -> list[transactions.Txn]:
    """The rows of every window read, oldest first. Windows come newest
    first and do not overlap; each window's rows are oldest first."""
    out: list[transactions.Txn] = []
    for rows in reversed(windows):
        out.extend(rows)
    return out


def _open_accounts(page) -> None:
    # A pop-up can come late, over a page that is already there: close it and try once more.
    for last in (False, True):
        try:
            popups.click(page, page.locator(ACCOUNTS_NAV))
            page.locator(account.BALANCE_SELECTOR).first.wait_for(state="visible", timeout=30000)
            popups.dismiss(page)
            return
        except PlaywrightError:
            if last:
                popups.dismiss(page)
                fail(page, config.OUTPUT_DIR, "accounts", "The Axis Accounts page didn't open")


def _read_window(ch: Channel, page, start: date, end: date, halvings: int = 2) -> list[transactions.Txn]:
    """Every row of one date window (the dates are already picked), checked.
    A read with rows missing is tried again with a new GO, then as two halves."""
    def busy():
        ch.poll()
        popups.dismiss(page)

    expected, problem = None, None
    for again in (False, True):
        if again:
            ch.send("progress", stage="savings", msg="Some Axis rows were missing; asking for the statement again…")
        if statements.submit(page, start, end) == "empty":
            return []
        expected = transactions.expected_count(page)
        try:
            rows = transactions.collect_all(page, on_page=busy, expected=expected,
                                            note=lambda m: ch.send("progress", stage="savings", msg=m))
            transactions.check_complete(rows, expected)
            days = [t.iso_date for t in rows]
            if days and not start.isoformat() <= min(days) <= max(days) <= end.isoformat():
                raise FetchError("Axis showed the rows of other dates; nothing was saved.")
            return rows
        except ActionNeeded:
            raise
        except FetchError as e:
            problem = e
    if not halvings or (end - start).days < 2:
        raise problem
    middle = start + (end - start) // 2
    out: list[transactions.Txn] = []
    for a, b in ((start, middle), (middle + timedelta(days=1), end)):
        ch.send("progress", stage="savings", msg=f"Reading fewer Axis days at once, {a:%d %b %Y} to {b:%d %b %Y}…")
        statements.set_date_range(page, a, b)
        out.extend(_read_window(ch, page, a, b, halvings - 1))
    transactions.check_complete(out, expected)  # the halves hold all of it and follow on
    return out


def _read_statement(ch: Channel, page, window_from: str | None) -> tuple[list[transactions.Txn], date | None]:
    """Every row from the planned windows, checked (count and running
    balance), and the first day read."""
    statements.open_statements_tab(page)
    statements.choose_detailed(page)
    since = date.fromisoformat(window_from) if window_from else None
    windows = statements.plan_windows(date.today(), since, full=since is None)
    read: list[list[transactions.Txn]] = []
    first_day = None
    for i, (start, end) in enumerate(windows):
        ch.send("progress", stage="savings", msg=f"Reading the Axis statement, {start:%b %Y} to {end:%b %Y}…")
        try:
            statements.set_date_range(page, start, end)
        except FetchError:
            if i == 0:
                raise
            break  # older than Axis lets you pick: the history ends here
        rows = _read_window(ch, page, start, end)
        if i == 0:
            screen.keep(page, "Statement")
        if i and not rows:
            break  # an empty older window: nothing further back
        read.append(rows)
        first_day = start
    return statement_lines(read), first_day


def _savings(ch: Channel, page, window_from: str | None) -> tuple[int, list[str]]:
    """Reads the savings account and sends it; nothing is sent unless all of it was read."""
    ch.send("progress", stage="savings", msg="Reading your Axis account…")
    _open_accounts(page)
    last4 = account.account_last4(page)
    balance = account.current_balance(page)
    screen.keep(page, "Accounts")
    latest = recent.rows(page)  # the list is on this page; the statement leaves it
    rows, first_day = _read_statement(ch, page, window_from)
    ref = f"axis:savings:{last4}"
    ch.send("account", ext_ref=ref, kind="savings", last4=last4, name=f"Axis savings ••{last4}",
            currency="INR")
    for i, t in enumerate(rows):
        ch.send("line", ext_ref=ref, posted_on=t.iso_date, text=t.description,
                amount_minor=minor(t.amount), balance_minor=minor(t.balance),
                status_hint="settled", ordinal=i, raw=t.raw_amount)
    pending = _send_recent(ch, ref, latest, rows)
    if pending:
        ch.send("progress", stage="savings", msg=f"{pending} recent payment(s) are not in the statement yet.")
    today = date.today().isoformat()
    if balance is not None:
        ch.send("balance", ext_ref=ref, as_of=today, amount_minor=minor(balance))
    if first_day is not None:
        # Every window was read whole and its balances add up.
        ch.send("window", ext_ref=ref, **{"from": first_day.isoformat(), "to": today}, complete=True)
    return len(rows), [] if balance is not None else ["The Axis balance could not be read."]


def _send_recent(ch: Channel, ref: str, latest: list[dict] | None, rows: list[transactions.Txn]) -> int:
    """The savings payments the Accounts page shows but the statement does not list yet: sent as pending
    lines after the statement's own, so a payment made minutes ago is not missed until the next fetch."""
    if not latest:
        return 0
    missing = recent.missing_from_statement(latest, rows)
    for i, r in enumerate(missing):
        ch.send("line", ext_ref=ref, posted_on=r["iso_date"], text=r["description"], amount_minor=minor(r["amount"]),
                status_hint="pending", ordinal=100_000 + i, raw=f"{r['amount']:.2f}")
    return len(missing)


def _send_card(ch: Channel, last4: str, network: str, overview: dict, rows: list[dict], announced: int | None) -> list[str]:
    """One card, as protocol lines. Returns warnings."""
    warnings: list[str] = []
    ref = f"axis:card:{last4}"
    today = date.today().isoformat()
    ch.send("account", ext_ref=ref, kind="credit_card", last4=last4, name=f"Axis card ••{last4}",
            currency="INR", network=network, quiet=not rows)
    ch.send("card_state", ext_ref=ref, as_of=today, outstanding=overview.get("outstanding"),
            unbilled=overview.get("unbilled"), unsettled=None, credits=None, available=overview.get("available"),
            limit=overview.get("limit"), status_text="" if overview.get("bill_generated") else "No bill generated")
    for i, r in enumerate(rows):
        ch.send("line", ext_ref=ref, posted_on=r["iso"], text=r["text"], amount_minor=r["amount_minor"],
                status_hint="settled", ordinal=i, raw=r["raw"])
    if overview.get("outstanding") is not None:
        # What you owe is a negative balance on a card account.
        ch.send("balance", ext_ref=ref, as_of=today, amount_minor=-overview["outstanding"])
    else:
        why = overview.get("why_no_owed") or "the page did not show it"
        warnings.append(f"Axis card ••{last4}: the amount owed could not be read ({why}).")
    if rows:
        complete = announced is not None and announced == len(rows)
        days = sorted(r["iso"] for r in rows)
        ch.send("window", ext_ref=ref, **{"from": days[0], "to": days[-1]}, complete=complete)
        if not complete:
            warnings.append(f"Axis card ••{last4}: the page announces {announced if announced is not None else 'no number of'} "
                            f"payments and {len(rows)} were read; some may be missing.")
    return warnings


def _cards(ch: Channel, context, page, warnings: list[str]) -> tuple[int, int]:
    """Every credit card, one after the other: (cards read, cards listed). A card that fails is a warning
    and is still sent as an account with no payments ("quiet"), so the owner can map it; the next card is
    still tried."""
    if os.environ.get("AXIS_CARD") == "0":
        return 0, 0
    ch.send("progress", stage="card", msg="Looking for your Axis credit cards…")
    try:
        found = card.list_cards(page)
    except ActionNeeded:
        raise
    except (FetchError, *PlaywrightError):
        warnings.append("The Axis card list did not open, so cards were not read this time.")
        return 0, 0
    done = 0
    for c in found:
        last4 = c["last4"]
        ch.send("progress", stage="card", msg=f"Opening the Axis card ••{last4}…")
        tab = None
        try:
            tab = card.open_card_tab(ch, context, page, last4)
            overview, rows, announced = card.read_card(ch, tab)
            screen.keep(tab, f"Card ••{last4}")
            if overview.get("last4") not in (None, last4):
                raise FetchError(f"The Axis card page showed another card than ••{last4}.")
            warnings += _send_card(ch, last4, c["network"], overview, rows, announced)
            done += 1
        except ActionNeeded:
            raise
        except (FetchError, *PlaywrightError) as e:
            why = e.message if isinstance(e, FetchError) else "the page did not answer"
            warnings.append(f"Axis card ••{last4} was not read: {why}")
            ch.send("account", ext_ref=f"axis:card:{last4}", kind="credit_card", last4=last4,
                    name=f"Axis card ••{last4}", currency="INR", network=c["network"], quiet=True)
        finally:
            if tab is not None:
                with suppress(Exception):
                    tab.close()
                screen.show(page)  # back to the NetBanking tab
    return done, len(found)


def _read_all(ch: Channel, context, page, window_from: str | None) -> tuple[dict, list[str]]:
    """The cards first, then the savings account; one failing never hides the other."""
    warnings: list[str] = []
    read, listed = _cards(ch, context, page, warnings)
    count, savings_error = 0, None
    try:
        count, savings_warnings = _savings(ch, page, window_from)
        warnings += savings_warnings
    except ActionNeeded:
        raise
    except (FetchError, *PlaywrightError) as e:
        savings_error = e
        why = str(e) if isinstance(e, FetchError) else "the page did not answer"
        warnings.append(f"The Axis savings account was not updated: {why}")
    if savings_error is not None and not listed:
        raise savings_error
    return {"savings": count, "cards": read}, warnings


def run(ch: Channel, hello: dict, workdir: Path, ask) -> dict:
    from patchright.sync_api import sync_playwright  # real-browser patches; its errors are caught by guard.PlaywrightError

    from ... import profile

    creds = hello.get("credentials") or {}
    username, password = creds.get("username", ""), creds.get("password", "")
    if not username or not password:
        raise ActionNeeded("The Axis customer ID or password is missing.")
    config.configure(username, password, workdir, lambda s, m: ch.send("progress", stage=s, msg=m))
    guard.ASK = ask
    window_from = (hello.get("window") or {}).get("from")

    profile_dir = workdir / "profile"
    if profile.unpack(hello.get("session_state"), profile_dir):
        ch.send("progress", stage="starting", msg="Using this device's saved Axis browser.")

    with sync_playwright() as p:
        context = launch_with_install(lambda: p.chromium.launch_persistent_context(
            str(profile_dir), headless=not HEADED, channel="chromium",
            args=["--disable-blink-features=AutomationControlled"], user_agent=_DESKTOP_USER_AGENT,
            viewport={"width": 1366, "height": 900}, device_scale_factor=3),
            lambda s, m, **_: ch.send("progress", stage=s, msg=m))
        page = context.pages[0] if context.pages else context.new_page()
        screen.attach(page, ch.send)  # live view for the owner
        install_page_guards(context, page)
        logged_in = False
        try:
            ch.send("progress", stage="login", msg="Logging in to Axis…")
            login.open_login_page(page)
            # Set first: a cancel during the login still tries the logout.
            logged_in = True
            login.login(page)
            screen.logged_in(page, "Axis")

            counts, warnings = _read_all(ch, context, page, window_from)
        finally:
            if logged_in:
                screen.last(page)
                from ...logout import log_out
                log_out(page, (LOGOUT_BUTTON,), lambda m: ch.send("progress", stage="logout", msg=m), "Axis")
                with suppress(Exception):
                    popups.dismiss(page)
            with suppress(Exception):
                context.close()
    # Only after a whole fetch: a half-done login must not replace a good profile.
    state = profile.pack(profile_dir)
    if state:
        ch.send("session_state", b64=state)
    return {"counts": counts, "warnings": warnings}
