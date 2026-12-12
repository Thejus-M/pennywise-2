"""HDFC login by QR code only (scan with the HDFC app). No user id,
password, OTP or CAPTCHA is ever typed.

The QR image on HDFC's login page is a `data:image/png;base64,` source
(`img#qrImage`). Each new image is sent to the user's job sheet as a `qr`
message (`pwfetch.qr`); HDFC rotates the code on a timer, and when its
"Refresh QR Code" button shows, it is clicked (a few times at most).
"""
from __future__ import annotations

import random
import time
from contextlib import suppress
from typing import Callable

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Page, TimeoutError as PlaywrightTimeoutError

from ...qr import QrSender, png_from_data_url
from ..guard import FetchError, fail, first_line
from . import config, popups
from .browser import click_via_js, looks_logged_out

# A person needs time to open the app and scan.
QR_LOGIN_TIMEOUT_S = 240
# HDFC's QR session limit is 300 s; at most this many "Refresh QR" clicks.
MAX_QR_REFRESHES = 3
# How long one code is shown before HDFC replaces it: HDFC does not say. This
# first guess is replaced by the time between two codes once one is seen.
FIRST_QR_TTL_S = 60
# After the scan: how long post-login pages may take to reach the dashboard.
POST_LOGIN_TIMEOUT_S = 90
# How long HDFC may sit on its authenticate step after a scan.
AFTER_SCAN_LIMIT_S = 90

# The "Cards" menu button: on every page after login.
DASHBOARD_READY = "#bb-menu-header-cards-button"
QR_IMAGE = "img#qrImage"
QR_TILE = '.desktop-only .qr-container[role="button"]'
QR_REFRESH = "#qrRefresh"


def qr_login(page: Page, qr: QrSender, tick: Callable[[], None], status: Callable[[str, str], None]) -> None:
    """Opens the login page, shows each QR code, waits for the scan and then
    for the dashboard. `tick` is called about once a second (it reads stdin,
    so Cancel stops the wait at once)."""
    _open_login_page(page)
    popups.check_login_blockers(page)
    popups.close_cookie_banner(page)
    qr_img = _open_qr(page)
    status("login", "Scan the QR code with the HDFC app.")
    _wait_for_scan(page, qr_img, qr, tick, status)
    _wait_for_dashboard(page, tick, status)


def abandon_session(page: Page) -> None:
    """A run that stops after the scan leaves a live session at HDFC, and
    HDFC then refuses the next login until it times out. HDFC logs out on a
    full page load, so one load of the login page ends it. Never raises."""
    with suppress(Exception):
        if "login-actions" in page.url or "/retail-app/" in page.url:
            page.goto(config.LOGIN_URL, wait_until="domcontentloaded", timeout=15_000)
            page.wait_for_timeout(1500)


def _open_login_page(page: Page) -> None:
    """Loads the login page (two retries on a network failure) and waits for
    the QR tile, the QR itself, or a blocking message."""
    for pause in (10, 30, None):
        try:
            response = page.goto(config.LOGIN_URL, wait_until="domcontentloaded", timeout=45_000)
            if response is not None and response.status >= 400:
                raise FetchError(f"HDFC returned HTTP {response.status} (blocked or down). Try again later.")
            page.wait_for_selector(
                f"{QR_TILE}:visible, {QR_IMAGE}:visible, "
                "#bb-blackout-modal-body:visible, #anti-bot-error-modal-body:visible", timeout=30_000)
            return
        except PlaywrightTimeoutError:
            if pause is None:
                fail(page, config.OUTPUT_DIR, "login-page", "The HDFC login page didn't show the QR option")
        except PlaywrightError as exc:
            if pause is None:
                raise FetchError(f"Can't reach HDFC NetBanking ({first_line(exc, 80)}).")
        time.sleep(pause)


def _open_qr(page: Page):
    """Clicks the desktop QR tile (when the QR is not showing yet) and returns
    the QR image locator. A click that shows nothing is tried again after a
    person-paced pause and a reload of the login page (nothing is logged in
    yet, so a reload is safe)."""
    qr_img = page.locator(f"{QR_IMAGE}:visible").first
    if qr_img.count():
        return qr_img
    for attempt in range(3):
        if attempt:
            time.sleep(random.uniform(4, 9))
            _open_login_page(page)
            popups.close_cookie_banner(page)
        with suppress(PlaywrightError):
            page.wait_for_load_state("networkidle", timeout=10_000)
        tile = page.locator(f"{QR_TILE}:visible")
        if tile.count() == 0:
            fail(page, config.OUTPUT_DIR, "qr-tile", "HDFC's login page has no QR login option right now")
        tile.first.click(timeout=10_000)
        try:
            qr_img.wait_for(state="visible", timeout=15_000)
            return qr_img
        except PlaywrightTimeoutError:
            popups.check_login_blockers(page)
            print(f"The QR didn't appear (try {attempt + 1} of 3).", flush=True)
    fail(page, config.OUTPUT_DIR, "qr-image",
         "HDFC's page doesn't show the QR after 3 tries. HDFC may be limiting QR logins for a while: "
         "wait 15 to 30 minutes, then fetch again")


def _wait_for_scan(page: Page, qr_img, qr: QrSender, tick, status) -> None:
    """Sends each new code and waits until HDFC leaves the login page.
    Error and blocking messages stop the wait at once."""
    deadline = time.monotonic() + QR_LOGIN_TIMEOUT_S
    refreshes = 0
    shown_at: float | None = None
    after_scan_since: float | None = None
    while "/retail-app/" not in page.url:
        tick()
        if time.monotonic() > deadline:
            raise FetchError(f"The QR wasn't scanned within {QR_LOGIN_TIMEOUT_S // 60} minutes. Fetch again.")
        popups.check_login_blockers(page)
        # After a scan HDFC moves to login-actions/authenticate. Staying there
        # means it asks for something this loop does not know.
        if "login-actions/authenticate" in page.url:
            if after_scan_since is None:
                after_scan_since = time.monotonic()
                status("login", "QR scanned. Waiting for HDFC to let you in…")
            with suppress(PlaywrightError):
                popups.dismiss(page)
            if time.monotonic() - after_scan_since > AFTER_SCAN_LIMIT_S:
                fail(page, config.OUTPUT_DIR, "after-scan",
                     f"HDFC did not let you in {AFTER_SCAN_LIMIT_S} seconds after the QR was scanned")
        else:
            after_scan_since = None
        error = page.locator("#generalErrorMessage:visible")
        if error.count():
            raise FetchError("HDFC showed a login error. Fetch again.")
        if page.locator(f"{QR_REFRESH}:visible").count():
            if refreshes >= MAX_QR_REFRESHES:
                raise FetchError("The QR expired without being scanned. Fetch again.")
            click_via_js(page, QR_REFRESH)
            refreshes += 1
        try:
            src = qr_img.get_attribute("src", timeout=1000) if qr_img.count() else None
        except PlaywrightError:
            src = None
        png = png_from_data_url(src)
        now = time.monotonic()
        ttl = None
        if shown_at is not None:
            # HDFC's real rotation time, measured on the code before this one.
            ttl = max(15.0, now - shown_at)
        if qr.show(png, ttl if ttl is not None else FIRST_QR_TTL_S):
            if ttl is not None:
                qr.ttl_s = ttl
            shown_at = now
        page.wait_for_timeout(1000)
    qr.forget()


def _wait_for_dashboard(page: Page, tick, status) -> None:
    """Waits for the dashboard after the scan, closing post-login nags."""
    status("login", "Logged in. Opening your accounts…")
    deadline = time.monotonic() + POST_LOGIN_TIMEOUT_S
    while not page.locator(DASHBOARD_READY).count():
        tick()
        if time.monotonic() > deadline:
            fail(page, config.OUTPUT_DIR, "dashboard",
                 f"HDFC's dashboard did not show within {POST_LOGIN_TIMEOUT_S} seconds of the scan")
        popups.dismiss(page)  # password-expiry reminders, offers, KYC nags
        if looks_logged_out(page) and "/retail-app/" not in page.url:
            raise FetchError("HDFC returned to the login page right after the scan. Fetch again.")
        page.wait_for_timeout(1000)
