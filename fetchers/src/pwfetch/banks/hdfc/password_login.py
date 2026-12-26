"""HDFC password login: customer ID and password saved in Pennywise, then an
OTP by SMS only, asked for as a `need_otp` message (guard.ASK). Ported from the
old hdfc-statement-fetcher; the OTP clipboard and terminal code are gone.

Safety rules: a refused customer ID or password stops at once (a retry can
lock the account); at most 3 wrong codes; no code within 5 minutes ends the
run. App Notification in the Kavach popup is never chosen. Login counts as
done only when the dashboard shows. Never printed: the password, the OTP.
"""
from __future__ import annotations

import random
import re
import time
from contextlib import suppress

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Page
from playwright.sync_api import TimeoutError as PlaywrightTimeoutError

from .. import guard
from ..guard import ActionNeeded, FetchError, dump, fail, read_otp
from . import config, popups
from .login import DASHBOARD_READY, _wait_for_dashboard

USERNAME_INPUT = "#username"
PASSWORD_INPUT = "#password"
LOGIN_BUTTON = "#kc-login"
# "Please verify yourself / Get an OTP using:". HDFC keeps a hidden template
# (#mfa-channel-selection-modal-body[hidden]) and shows a copy in #bb-alert-dialog,
# so ids repeat: always use the visible match.
CHANNEL_OPTIONS = "#channel-selection-options"
SMS_ONLY_RADIO = "#channel-SMS"                       # value=SMS; #channel-BOTH is SMS and email
SMS_ONLY_LABEL = 'label[for="channel-SMS"]'
GET_OTP_BUTTON = "#mfa-get-otp-btn"
OTP_INPUT = "#otpValue"
OTP_SUBMIT_BUTTON = "#otp-submit-btn"
LOGIN_ERRORS = "#login-errors:visible, #password-errors:visible, #generalErrorMessage:visible"
OTP_DIGITS = 6
MAX_WRONG_OTPS = 3
OTP_WAIT_S = 300


def _visible(page: Page, selector: str):
    """The first visible match of `selector`, or None. HDFC repeats ids (a hidden
    template and a visible copy), so the first match is often the hidden one."""
    loc = page.locator(selector)
    for i in range(loc.count()):
        with suppress(PlaywrightError):
            if loc.nth(i).is_visible():
                return loc.nth(i)
    return None


def _shown(page: Page, selector: str) -> bool:
    return _visible(page, selector) is not None


def _wait_visible(page: Page, selector: str, timeout_s: float):
    """The first visible match of `selector` within `timeout_s` seconds, or None."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        found = _visible(page, selector)
        if found is not None:
            return found
        page.wait_for_timeout(300)
    return None


def _open_password_page(page: Page) -> None:
    """Loads the login page and waits for the customer ID box."""
    # Nothing is typed yet, so a page that only turns its wheel is opened one more time.
    for last in (False, True):
        with suppress(PlaywrightTimeoutError):
            page.goto(config.LOGIN_URL, wait_until="domcontentloaded", timeout=45_000)
        if _wait_visible(page, USERNAME_INPUT, 40) is not None:
            return
        popups.check_login_blockers(page)
        if not last:
            print("HDFC's login page only loads. Opening it once more.", flush=True)
            continue
        fail(page, config.OUTPUT_DIR, "login-page", "The HDFC login form didn't show")


# The Kavach verification popup (after the password): App Notification is the
# default and is never clicked, because it sends a prompt to the HDFC app and waits there.
KAVACH_POPUP = "#bb-alert-dialog"                      # "Verify It's You" (the saved page: role=alertdialog)
KAVACH_OTHER_METHOD = "#accordion-toggle-btn"          # "OR verify using other method" (its container starts hidden)
AUTHENTICATOR_ITEMS = "#accordion-authenticator-list > *, #authenticator-list > *"  # filled by JavaScript: "OTP Send Now"


def _kavach_showing(page: Page) -> bool:
    """True while HDFC's "Verify It's You" popup is on screen."""
    dialog = page.locator(KAVACH_POPUP)
    if dialog.count() == 0 or not dialog.first.is_visible():
        return False
    return bool(re.search(r"Verify It.s You|other method|App Notification", dialog.first.inner_text(), re.IGNORECASE))


def _pick_sms_only(labels: list[str]) -> int | None:
    """Index of the SMS-only option. None when only "SMS and email" (or no SMS) is offered."""
    for i, text in enumerate(labels):
        lowered = text.lower()
        if "sms" in lowered and "mail" not in lowered:
            return i
    return None


def password_login(page: Page, username: str, password: str, tick, status) -> None:
    """Types the customer ID and password once (a wrong password stops the run,
    so the account is not locked), picks OTP and SMS only, and types the OTP."""
    _open_password_page(page)
    popups.check_login_blockers(page)
    popups.close_cookie_banner(page)
    status("login", "Typing your HDFC customer ID and password…")
    page.locator(USERNAME_INPUT).press_sequentially(username, delay=random.uniform(60, 140))
    page.wait_for_timeout(random.uniform(400, 900))
    popups.check_login_blockers(page)  # "Another Login Detected!" can show here: Proceed Here
    page.locator(PASSWORD_INPUT).press_sequentially(password, delay=random.uniform(60, 140))
    page.wait_for_timeout(random.uniform(400, 900))
    guard.login_sent()
    page.locator(LOGIN_BUTTON).click()
    for _ in range(3):                      # Kavach popup, then at most one more screen
        step = _after_password(page)
        if step == "home":
            _wait_for_dashboard(page, tick, status)
            return
        if step != "kavach":
            break
        _choose_otp_method(page)
    _choose_sms_channel(page)
    _enter_otp(page, status)
    _wait_for_dashboard(page, tick, status)


# HDFC turns its wheel for a long time now and then, also when other banks are fetched at the same time.
AFTER_LOGIN_S = 90


def _after_password(page: Page) -> str:
    """"kavach" for the verification popup, "otp" or "channel" when HDFC asks for an OTP,
    "home" when it lets the user in. Stops at once when HDFC refuses the customer ID or password."""
    deadline = time.monotonic() + AFTER_LOGIN_S
    while time.monotonic() < deadline:
        popups.check_login_blockers(page)
        if "/retail-app/" in page.url:
            return "home"
        if _shown(page, OTP_INPUT):
            return "otp"
        if _shown(page, CHANNEL_OPTIONS):
            return "channel"
        if _kavach_showing(page):
            return "kavach"
        if page.locator(LOGIN_ERRORS).count():
            raise ActionNeeded("HDFC refused the customer ID or password. "
                               "Stopped after one try so the account doesn't lock.")
        page.wait_for_timeout(500)
    fail(page, config.OUTPUT_DIR, "after-password", f"HDFC showed nothing for {AFTER_LOGIN_S} seconds after the password. Try again in a few minutes")


def _choose_otp_method(page: Page) -> None:
    """Opens "OR verify using other method" in the Kavach popup and picks the OTP item.
    Waits for the next screen (SMS channel popup or OTP box) before it returns."""
    dump(page, config.OUTPUT_DIR, "kavach-popup")  # before the choice, for checking
    # The page has two copies of this id; only the visible one is on screen.
    toggle = page.locator(f"{KAVACH_OTHER_METHOD}:visible").first
    try:
        toggle.wait_for(state="visible", timeout=10_000)
    except PlaywrightTimeoutError:
        fail(page, config.OUTPUT_DIR, "kavach-other", "HDFC's popup has no 'other method' option")
    if toggle.get_attribute("aria-expanded") != "true":
        toggle.click()
    items = page.locator(AUTHENTICATOR_ITEMS).filter(has_text=re.compile(r"otp", re.IGNORECASE))
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        for i in range(items.count()):
            if items.nth(i).is_visible():
                items.nth(i).click()
                _wait_for_next_screen(page)
                return
        page.wait_for_timeout(300)
    fail(page, config.OUTPUT_DIR, "kavach-otp", "HDFC's verification popup has no OTP option")


def _wait_for_next_screen(page: Page) -> None:
    """Waits until the SMS channel popup or the OTP box shows (15 s)."""
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if _shown(page, CHANNEL_OPTIONS) or _shown(page, OTP_INPUT):
            return
        page.wait_for_timeout(300)
    seen = "the Verify It's You popup" if _kavach_showing(page) else "no known screen"
    fail(page, config.OUTPUT_DIR, "after-otp-method",
         f"HDFC did not show the SMS option or the OTP box after OTP was chosen (it shows {seen})")


def _choose_sms_channel(page: Page) -> None:
    """Picks "SMS Mobile number …" (SMS only, never SMS and email) in HDFC's
    "Get an OTP using:" popup and presses Get OTP."""
    if not _shown(page, CHANNEL_OPTIONS):
        return
    dump(page, config.OUTPUT_DIR, "channel-popup")  # before the choice, for checking
    label = _visible(page, SMS_ONLY_LABEL)
    if label is not None:
        label.click()
        radio = _visible(page, SMS_ONLY_RADIO) or page.locator(SMS_ONLY_RADIO).last
        with suppress(PlaywrightError):
            if not radio.is_checked():
                radio.check(force=True)
    else:
        # No #channel-SMS: read each visible radio's label text instead.
        radios = page.locator(f"{CHANNEL_OPTIONS} input[type=radio]")
        shown = [radios.nth(i) for i in range(radios.count()) if radios.nth(i).is_visible()
                 or _shown(page, f'label[for="{radios.nth(i).get_attribute("id")}"]')]
        labels = [r.evaluate("e => (document.querySelector(`label[for='${e.id}']`) || e.closest('label') "
                             "|| e.parentElement).innerText") for r in shown]
        index = _pick_sms_only(labels)
        if index is None:
            fail(page, config.OUTPUT_DIR, "channel-sms",
                 "HDFC's popup has no SMS-only option (" + " | ".join(labels)[:120] + ")")
        shown[index].check(force=True)
    button = _wait_visible(page, GET_OTP_BUTTON, 10)
    if button is None:
        fail(page, config.OUTPUT_DIR, "get-otp", "HDFC's Get OTP button did not show")
    page.wait_for_timeout(random.uniform(300, 700))
    button.click()


def _enter_otp(page: Page, status) -> None:
    """Shows the OTP prompt, types the code (typed or from the SMS clipboard)
    and submits it. At most MAX_WRONG_OTPS wrong codes."""
    box = _wait_visible(page, OTP_INPUT, 30)
    if box is None:
        fail(page, config.OUTPUT_DIR, "otp-page", "HDFC's OTP box did not appear")
    wrong = 0
    message = "Enter the OTP sent to your mobile by SMS."
    while True:
        status("otp", message)
        otp, _source = read_otp(message, OTP_DIGITS, OTP_WAIT_S, "")
        if otp is None:
            raise FetchError(f"No OTP came within {OTP_WAIT_S // 60} minutes.")
        if not otp.isdigit() or len(otp) != OTP_DIGITS:
            message = f"Enter the {OTP_DIGITS}-digit OTP. The last entry was empty or not {OTP_DIGITS} digits."
            continue
        box.press_sequentially(otp, delay=random.uniform(60, 140))
        del otp
        submit = _visible(page, OTP_SUBMIT_BUTTON)
        try:
            if submit is None:
                raise PlaywrightTimeoutError("no visible Submit button")
            submit.click(timeout=10_000)
        except PlaywrightTimeoutError:
            box.press("Enter")              # no Submit button, or it stayed disabled: Enter submits too
        status("otp", "Checking the OTP…")
        result = _otp_result(page)
        if result == "ok":
            return
        if result == "unknown":
            fail(page, config.OUTPUT_DIR, "after-otp", "HDFC did not confirm the OTP. Fetch again")
        box.fill("")
        wrong += 1
        if wrong >= MAX_WRONG_OTPS:
            raise ActionNeeded("Too many wrong codes; HDFC may block the login. Wait a while, then fetch again.")
        message = "That code was refused. Enter the new code."


def _otp_result(page: Page) -> str:
    """"ok" once HDFC lets the user in, "wrong" when the code box stays with an
    error, "unknown" after 45 s with neither."""
    deadline = time.monotonic() + 45
    while time.monotonic() < deadline:
        popups.check_login_blockers(page)
        if "/retail-app/" in page.url or page.locator(DASHBOARD_READY).count():
            return "ok"
        if _shown(page, OTP_INPUT) and page.locator(LOGIN_ERRORS).count():
            return "wrong"
        page.wait_for_timeout(500)
    return "unknown"
