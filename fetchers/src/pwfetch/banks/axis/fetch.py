"""Axis: password login with the login OTP (and the security questions Axis
asks for a new browser), then the savings account's detailed statement,
written as protocol lines (docs/PROTOCOL.md). Ported from the old
axis-statement-fetcher.

Credit cards: the main site's CARDS menu lists them, so each one shows in
Pennywise (cards.py). Their payments are on a site that refuses automated
browsers, so they are not read here. The browser profile is kept between fetches (`session_state`), so Axis
sees the same device and asks its security questions less often.
"""
from __future__ import annotations
from ... import screen

import os
from contextlib import suppress
from datetime import date
from pathlib import Path

from playwright.sync_api import Error as PlaywrightError

from ...protocol import Channel, minor
from .. import guard
from ..guard import ActionNeeded, FetchError, fail, install_page_guards, launch_with_install
from . import account, cards, config, login, popups, statements, transactions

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
    popups.dismiss(page)
    try:
        page.locator(ACCOUNTS_NAV).click(timeout=15000)
        page.locator(account.BALANCE_SELECTOR).first.wait_for(state="visible", timeout=30000)
    except Exception:
        popups.dismiss(page)
        fail(page, config.OUTPUT_DIR, "accounts", "The Axis Accounts page didn't open")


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
        if statements.submit(page) == "empty":
            rows = []
        else:
            expected = transactions.expected_count(page)
            for last_try in (False, True):
                rows = transactions.collect_all(
                    page, on_page=lambda: (ch.poll(), popups.dismiss(page)), expected=expected)
                try:
                    transactions.check_complete(rows, expected)
                    break
                except FetchError:
                    if last_try:
                        raise
                    ch.send("progress", stage="savings", msg="Some Axis rows were missing; reading them again…")
        if i and not rows:
            break  # an empty older window: nothing further back
        read.append(rows)
        first_day = start
    return statement_lines(read), first_day


def run(ch: Channel, hello: dict, workdir: Path, ask) -> dict:
    from playwright.sync_api import sync_playwright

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

            ch.send("progress", stage="savings", msg="Reading your Axis account…")
            _open_accounts(page)
            last4 = account.account_last4(page)
            balance = account.current_balance(page)
            rows, first_day = _read_statement(ch, page, window_from)

            ref = f"axis:savings:{last4}"
            ch.send("account", ext_ref=ref, kind="savings", last4=last4, name=f"Axis savings ••{last4}",
                    currency="INR")
            for i, t in enumerate(rows):
                ch.send("line", ext_ref=ref, posted_on=t.iso_date, text=t.description,
                        amount_minor=minor(t.amount), balance_minor=minor(t.balance),
                        status_hint="settled", ordinal=i, raw=t.raw_amount)
            today = date.today().isoformat()
            if balance is not None:
                ch.send("balance", ext_ref=ref, as_of=today, amount_minor=minor(balance))
            if first_day is not None:
                # Every window was read whole and its balances add up.
                ch.send("window", ext_ref=ref, **{"from": first_day.isoformat(), "to": today}, complete=True)
            warnings = [] if balance is not None else ["The Axis balance could not be read."]
            found = 0
            try:
                ch.send("progress", stage="card", msg="Looking for your Axis credit cards…")
                for c in cards.list_cards(page):
                    # quiet: this read lists the card only, no payment is expected.
                    ch.send("account", ext_ref=f"axis:card:{c['last4']}", kind="credit_card", last4=c["last4"],
                            name=f"Axis card ••{c['last4']}", currency="INR", network=c["network"], quiet=True)
                    found += 1
            except ActionNeeded:
                raise
            except (FetchError, PlaywrightError):
                # The savings lines are read: keep them.
                warnings.append("The Axis card list did not open, so cards were not checked this time.")
        finally:
            if logged_in:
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
    return {"counts": {"savings": len(rows), "cards": found}, "warnings": warnings}
