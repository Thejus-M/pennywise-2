"""ICICI login: the saved user id and password first (when the bank has a
saved login), else, or when ICICI asks for a CAPTCHA or an OTP, a QR code
scanned with the ICICI app. A CAPTCHA or OTP is never answered here.

ICICI draws its code into a <canvas> on the login form's "QR code" tab. The
canvas is read every couple of seconds and each new code goes to the user's
job sheet as a `qr` message (`pwfetch.qr`). After a few codes ICICI leaves
the tab empty; selecting the tab again sometimes brings codes back, so that
is tried a few times before the fetch stops.
"""
from __future__ import annotations

import time
from typing import Callable

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import TimeoutError as PlaywrightTimeoutError

from ...qr import QrSender
from ..guard import FetchError, fail
from . import config, password_login, popups, reader


def is_logged_in(page) -> bool:
    """Off the login page, or the dashboard's words on it."""
    try:
        return (not reader._LOGGED_OUT_URL.search(page.url)
                or bool(reader._LOGGED_IN_TEXT.search(page.locator("body").inner_text())))
    except PlaywrightError:
        return False


def _open_qr_tab(page, qr: QrSender, tries: int = 3) -> bool:
    """Selects the QR tab and sends the first code. False when no code shows."""
    for attempt in range(tries):
        tab = page.locator(reader._QR_TAB)
        if tab.count() == 0:
            tab = page.get_by_text("QR Code", exact=True)
        if tab.count():
            try:
                tab.first.click(timeout=10_000)
                page.wait_for_selector(reader._QR_CANVAS, state="visible", timeout=20_000)
                page.wait_for_timeout(1200)  # let it finish drawing
                if qr.show(reader.capture_qr(page)):
                    return True
            except (PlaywrightError, PlaywrightTimeoutError):
                pass
        if attempt < tries - 1:
            page.wait_for_timeout(3000)
    return False


def qr_login(page, qr: QrSender, tick: Callable[[], None], status: Callable[[str, str], None]) -> None:
    """Opens the login page, shows each code and waits for the scan. `tick`
    is called about once a second (it reads stdin, so Cancel works)."""
    page.goto(config.LOGIN_URL, wait_until="domcontentloaded")
    page.wait_for_timeout(4000)
    popups.dismiss(page)
    if not _open_qr_tab(page, qr):
        fail(page, config.OUTPUT_DIR, "no-qr", "ICICI did not show a login QR")
    status("login", "Scan the QR code with the ICICI app.")
    deadline = time.monotonic() + config.LOGIN_TIMEOUT
    next_check = time.monotonic() + reader._QR_POLL_S
    empty_polls = revivals = 0
    while time.monotonic() < deadline:
        tick()
        popups.dismiss(page)  # a nag over the login form hides the code
        if is_logged_in(page):
            qr.forget()
            status("login", "Logged in. Opening your cards…")
            page.wait_for_timeout(2500)  # let the dashboard settle
            return
        if time.monotonic() >= next_check:
            next_check = time.monotonic() + reader._QR_POLL_S
            shot = reader.capture_qr(page)
            # Two empty reads in a row, so a canvas caught between redraws
            # does not spend a revival.
            empty_polls = 0 if shot else empty_polls + 1
            if empty_polls >= 2:
                if revivals >= reader._QR_REVIVALS:
                    raise FetchError("The login code expired and ICICI drew no new one. Fetch again.")
                revivals += 1
                empty_polls = 0
                shot = reader._ask_for_a_new_code(page)
            qr.show(shot)
        time.sleep(1.0)
    raise FetchError(f"The QR wasn't scanned within {config.LOGIN_TIMEOUT / 60:.0f} minutes. Fetch again.")


def credentials_login(page, user_id: str, password: str, status: Callable[[str, str], None]) -> bool:
    """Tries the saved login once. True when logged in. False (with the reason
    sent to the status line) when the QR login must be used instead. A refused
    password is never tried again in the same run."""
    page.goto(config.LOGIN_URL, wait_until="domcontentloaded")
    page.wait_for_timeout(4000)
    popups.dismiss(page)
    status("login", "Logging in to ICICI with the saved login…")
    state = password_login.password_login(page, user_id, password, is_logged_in)
    if state == "in":
        status("login", "Logged in. Opening your cards…")
        page.wait_for_timeout(2500)  # let the dashboard settle
        return True
    status("login", password_login.MESSAGES.get(state, "The saved login did not work. Scan the QR instead."))
    return False
