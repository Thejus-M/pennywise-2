"""YONO SBI web login: username and password from .env, the CAPTCHA
shown to the owner, who types it (never read by the machine), then the OTP typed at the terminal or sent on stdin by the widget.
Selectors confirmed from saved pages (output/debug_*.html).

Safety rules:
- Only a wrong CAPTCHA is retried. A rejected password or a locked user
  stops at once, so the account is never locked by retries.
- At most 3 wrong OTPs; no OTP within 10 minutes ends the run; the OTP is
  taken from the clipboard (sms-otp-clip copies each OTP SMS there) or typed;
  the widget can send "resend" for a new OTP.
- The password is only typed into an SBI host.
- Login counts as done only once the dashboard's Accounts menu is visible.

Usage (login only, for testing): .venv/bin/python -m src.login"""
import base64
import re
import subprocess
import sys
import time
from urllib.parse import urlparse

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Page, TimeoutError as PlaywrightTimeoutError

from . import config, popups, secq
from .. import guard
from ..guard import ActionNeeded, FetchError, drain_stdin, fail, first_line, read_clipboard, read_line, read_otp

# Angular Material page: the mat-input-N ids are not stable, so match on labels.
LOGIN_TAB = 'button:has-text("Username / Password")'
USERNAME_INPUT = "input[aria-label='UserName']"
PASSWORD_INPUT = "mat-form-field:has-text('Password') input"
CAPTCHA_INPUT = "input[aria-label='enterCaptchaLabel']"
CAPTCHA_IMAGE = "img[src^='data:image']"
CAPTCHA_REFRESH = "app-captcha-input button.iconbtn:has(img[alt='refresh'])"
LOGIN_BUTTON = 'button:text-is("Login")'
INLINE_ERRORS = "mat-error:visible, simple-snack-bar:visible, .mat-mdc-snack-bar-label:visible, [role='alert']:visible"
# OTP modal: six one-digit boxes, "Proceed" (disabled until full), a
# "Resend OTP" link (class "disabled" while its timer runs). The modal's
# greeting contains the user's name, so only the subheading is shown.
OTP_DIALOG = "dff-mpin-dialog .otp-mpin-modal-container"
OTP_HEADER = "dff-mpin-dialog #dialogue_heading, dff-mpin-dialog .mpinSubHeader"
OTP_INPUTS = "dff-mpin-dialog dff-mpin input.input-value-otp"
OTP_SUBMIT_BUTTON = "dff-mpin-dialog button.otp-submit-btn"
OTP_RESEND = "dff-mpin-dialog .d-inline:has-text('Resend OTP'):not(.disabled)"
DASHBOARD_READY = "a.menu-header-text[aria-label='Accounts']"
SBI_HOSTS = (".sbi.bank.in", ".onlinesbi.sbi", ".sbi")

MAX_SUBMITS = 10
FILL_TRIES = 3
# The owner's answer for "I cannot read this picture".
NEW_PICTURE = "refresh"
MAX_WRONG_OTPS = 3
MAX_RESENDS = 2
OTP_WAIT_S = 600


def _visible(page: Page, selector: str) -> bool:
    loc = page.locator(selector)
    return loc.count() > 0 and loc.first.is_visible()


def _check_host(page: Page) -> None:
    host = urlparse(page.url).hostname or ""
    if not host.endswith(SBI_HOSTS):
        fail(page, config.OUTPUT_DIR, "login-host", f"The login page is on an unexpected site ({host}); stopped before typing the password")


def open_login_page(page: Page) -> None:
    """Opens the login page (retrying network failures twice) and shows the
    username/password form."""
    pauses = (10, 30)
    for attempt in range(len(pauses) + 1):
        last = attempt == len(pauses)
        try:
            response = page.goto(config.LOGIN_URL, wait_until="domcontentloaded", timeout=60000)
        except PlaywrightError as exc:
            if last:
                raise FetchError(f"Can't reach SBI ({first_line(exc, 80)}).")
            time.sleep(pauses[attempt])
            continue
        if response is not None and response.status >= 500:
            raise FetchError(f"SBI returned HTTP {response.status}. Try again later.")
        try:
            page.locator(f"{USERNAME_INPUT}, {LOGIN_TAB}").first.wait_for(state="visible", timeout=60000)
            break
        except PlaywrightTimeoutError:
            if re.search(r"maintenance|temporarily unavailable", page.locator("body").inner_text(), re.I):
                raise FetchError("SBI is under maintenance. Try again later.")
            if last:
                fail(page, config.OUTPUT_DIR, "login-page", "The SBI login page didn't load")
            time.sleep(pauses[attempt])
    popups.dismiss(page)
    if not _visible(page, USERNAME_INPUT):
        page.locator(LOGIN_TAB).first.click()
        page.locator(USERNAME_INPUT).wait_for(state="visible", timeout=20000)
    _check_host(page)


def login(page: Page) -> None:
    _enter_password_and_captcha(page)
    if not secq.answer(page):  # SBI may ask before the OTP...
        _enter_otp(page)
    elif _visible(page, OTP_INPUTS):
        _enter_otp(page)
    secq.answer(page)  # ...or after it.
    config.status("logging-in", "Logged in. Opening your account…")
    popups.dismiss(page)  # offers, feedback, app prompts after login


def _captcha_ready(page: Page, timeout_ms: int) -> bool:
    """A CAPTCHA image that has really loaded (a data: image with pixels)."""
    try:
        page.wait_for_function(
            "sel => [...document.querySelectorAll(sel)].some(i => i.complete && i.naturalWidth > 0)",
            arg=CAPTCHA_IMAGE, timeout=timeout_ms)
        return True
    except PlaywrightTimeoutError:
        return False


def _captcha_png(page: Page, previous_src: str | None) -> tuple[bytes, str]:
    """The current CAPTCHA image, waiting for a new one after a failed try
    (refreshing it if it doesn't change on its own). SBI sometimes shows a
    broken image (only the alt text "captcha"): it is refreshed, then the
    page reloaded, until a real image shows."""
    for attempt in range(5):
        if _captcha_ready(page, 12000):
            break
        config.status("logging-in", "The CAPTCHA image did not load; asking SBI for a new one…")
        if attempt < 3 and _visible(page, CAPTCHA_REFRESH):
            page.locator(CAPTCHA_REFRESH).first.click()
        else:
            page.reload()
            if not _visible(page, USERNAME_INPUT):
                page.locator(LOGIN_TAB).first.click()
        previous_src = None
    else:
        raise FetchError("SBI's CAPTCHA image did not load. Fetch again in a few minutes.")
    image = page.locator(CAPTCHA_IMAGE).first
    if previous_src is not None:
        for refresh in (False, True):
            if refresh and _visible(page, CAPTCHA_REFRESH):
                page.locator(CAPTCHA_REFRESH).first.click()
            try:
                page.wait_for_function("([el, before]) => el.getAttribute('src') !== before",
                                       arg=[image.element_handle(), previous_src], timeout=5000)
                break
            except PlaywrightTimeoutError:
                continue
        _captcha_ready(page, 12000)
    src = image.get_attribute("src") or ""
    return base64.b64decode(src.split(",", 1)[1].strip()), src


def _login_outcome(page: Page) -> tuple[str, str]:
    """After clicking Login: ("otp", ""), ("captcha", text) for a wrong
    CAPTCHA, or ("unknown", text). Raises for a rejected password, a locked
    user, a forced password change or maintenance."""
    deadline = time.monotonic() + 25
    while time.monotonic() < deadline:
        if _visible(page, OTP_INPUTS) or secq.asked(page):
            return "otp", ""
        text = popups.dialog_text(page)
        inline = page.locator(INLINE_ERRORS)
        if not text and inline.count():
            text = " ".join(" ".join(inline.nth(i).inner_text().split()) for i in range(inline.count()))
        if text:
            if re.search(popups.LOCKED, text, re.I):
                raise ActionNeeded(popups.STOP_RULES[0].message)
            if re.search(popups.BAD_CREDENTIALS, text, re.I):
                raise ActionNeeded(popups.STOP_RULES[1].message)
            kind = "captcha" if re.search(popups.CAPTCHA_WRONG, text, re.I) else "unknown"
            popups.dismiss(page)  # closes the message box (EXIT); raises for blocking ones
            return kind, text
        if page.locator(popups.DIALOGS).count():
            popups.dismiss(page)  # e.g. password-expiry reminder: "I'll do it later"
        page.wait_for_timeout(300)
    return "unknown", ""


_clip_before_otp = ""


def _picture_src(page: Page) -> str:
    image = page.locator(CAPTCHA_IMAGE)
    return (image.first.get_attribute("src") or "") if image.count() else ""


def _same(box, want: str) -> bool:
    return box.input_value().strip().casefold() == want.strip().casefold()


def _fill_login(page: Page, captcha: str) -> None:
    """Username, password and CAPTCHA, read back before anything is sent.

    After a refused CAPTCHA, SBI clears its form and moves the cursor to the
    username a moment later. Text typed at that moment lands in the wrong
    field, and a login sent that way counts as a wrong password."""
    user, pw, code = (page.locator(s) for s in (USERNAME_INPUT, PASSWORD_INPUT, CAPTCHA_INPUT))
    for _ in range(FILL_TRIES):
        for box in (user, pw, code):
            box.fill("")
        user.fill(config.SBI_USERNAME)
        pw.fill(config.SBI_PASSWORD)
        code.fill(captcha)
        page.wait_for_timeout(400)  # a late reset of the form shows now
        # SBI may keep the password in its own form, so only "filled" is checked.
        if _same(user, config.SBI_USERNAME) and _same(code, captcha) and pw.input_value():
            return
        page.wait_for_timeout(800)
    raise FetchError("SBI's login form did not keep what was typed, so nothing was sent. Fetch again.")


def _ask_captcha(png: bytes, message: str) -> str:
    """The owner reads the picture: in the web app, or in an image window."""
    image = config.OUTPUT_DIR / "captcha_raw.png"
    image.write_bytes(png)  # guard.ASK sends this file to the web app
    if guard.ASK is None:
        subprocess.Popen(["xdg-open", str(image)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        captcha = read_line(message, hidden=False, timeout=OTP_WAIT_S)
    finally:
        image.unlink(missing_ok=True)
    if not captcha:
        raise FetchError("No CAPTCHA was entered.")
    return re.sub(r"\s", "", captcha)


def _enter_password_and_captcha(page: Page) -> None:
    if not sys.stdin.isatty() and guard.ASK is None:
        raise FetchError("SBI shows a CAPTCHA that a person must type, and nobody is here to type it.")
    unknown = 0
    previous_src = None
    message = "Type the CAPTCHA from the picture."
    for _ in range(MAX_SUBMITS):
        _check_host(page)
        if not _visible(page, USERNAME_INPUT) and _visible(page, LOGIN_TAB):
            page.locator(LOGIN_TAB).first.click()
        png, previous_src = _captcha_png(page, previous_src)
        captcha = _ask_captcha(png, message)
        if captcha.lower() == NEW_PICTURE:
            if _visible(page, CAPTCHA_REFRESH):
                page.locator(CAPTCHA_REFRESH).first.click()
            message = "Type the CAPTCHA from the new picture."
            continue
        if _picture_src(page) != previous_src:  # SBI changed it while the owner typed
            previous_src = None
            message = "SBI changed the CAPTCHA. Type the new one."
            continue
        config.status("logging-in", "Checking the CAPTCHA…")
        _check_host(page)
        _fill_login(page, captcha)
        # What the clipboard holds before SBI sends the OTP: a code there
        # now is not this login's (see _enter_otp).
        global _clip_before_otp
        _clip_before_otp = re.sub(r"\s", "", read_clipboard())
        page.locator(LOGIN_BUTTON).click()

        kind, text = _login_outcome(page)
        if kind == "otp":
            return
        if kind == "captcha":
            message = "The CAPTCHA was wrong. Type the new one."
            continue
        unknown += 1
        print(f"Login not accepted: {text[:100] or 'no message'}", flush=True)
        if unknown >= 2:
            fail(page, config.OUTPUT_DIR, "login-result",
                 f"SBI didn't accept the login{': ' + text[:80] if text else ''}")
        message = "SBI did not accept the login. Type the new CAPTCHA to try once more."
    raise FetchError("Too many login attempts; stopped so the account doesn't lock.")


def _otp_digits(page: Page) -> int:
    count = page.locator(OTP_INPUTS).count()
    if not 4 <= count <= 8:
        fail(page, config.OUTPUT_DIR, "otp-boxes", "The OTP boxes look different than expected")
    return count


def _otp_result(page: Page) -> str:
    """"ok" once the dashboard shows; "wrong" / "expired" if refused;
    "kicked" if SBI closed the OTP dialog and showed the login form again."""
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if _visible(page, DASHBOARD_READY):
            return "ok"
        text = popups.dialog_text(page)
        inline = page.locator(f"dff-mpin-dialog .error:visible, dff-mpin-dialog mat-error:visible, dff-mpin-dialog [role=alert]:visible")
        if not text and inline.count():
            text = inline.first.inner_text()
        if text:
            if re.search(popups.LOCKED, text, re.I) or re.search(r"attempts|exceeded", text, re.I):
                raise ActionNeeded("Too many wrong OTPs; SBI ended the login. Wait a while, then fetch again.")
            kind = "expired" if re.search(popups.OTP_EXPIRED, text, re.I) else "wrong"
            popups.dismiss(page)
            return kind
        if not _visible(page, OTP_DIALOG) and _visible(page, USERNAME_INPUT):
            return "kicked"
        if page.locator(popups.DIALOGS).count():
            popups.dismiss(page)  # password-expiry reminder after the OTP
        page.wait_for_timeout(500)
    return "wrong" if _visible(page, OTP_DIALOG) else "kicked"


def _resend(page: Page) -> bool:
    if _visible(page, OTP_RESEND):
        page.locator(OTP_RESEND).first.click()
        return True
    return False


def _enter_otp(page: Page) -> None:
    digits = _otp_digits(page)
    header = page.locator(OTP_HEADER)
    sent_to = " ".join(header.first.inner_text().split()) if header.count() else ""
    message = sent_to or "Enter the OTP sent to your registered mobile number."
    # The web app never reads the clipboard, so nothing fills in by itself there.
    auto_note = "" if guard.ASK is not None else " It fills in by itself when the SMS arrives."
    baseline = _clip_before_otp
    wrong = resends = 0
    while True:
        config.status("otp-needed", message + auto_note, digits=digits, auto=True)
        print(message, flush=True)
        drain_stdin()
        otp, source = read_otp(message if guard.ASK is not None else "OTP (or 'resend'): ", digits, OTP_WAIT_S, baseline)
        if otp is None:
            raise FetchError(f"No OTP came within {OTP_WAIT_S // 60} minutes.")
        if source == "clipboard":
            print("OTP taken from the clipboard (sms-otp-clip).", flush=True)
            config.status("otp-filled", "OTP filled in from the SMS.")
        # A code that fails must not be picked up again from the clipboard.
        baseline = otp if source == "clipboard" else (re.sub(r"\s", "", read_clipboard()) or baseline)
        if otp.lower() in ("r", "resend"):
            if resends < MAX_RESENDS and _resend(page):
                resends += 1
                message = "A new OTP was requested. Enter it when it arrives."
            else:
                message = "A new OTP can't be requested yet (wait for the timer). Enter the current one."
            continue
        if not otp.isdigit() or len(otp) != digits:
            message = f"Enter the {digits}-digit OTP. The last entry was empty or not {digits} digits."
            continue
        boxes = page.locator(OTP_INPUTS)
        for i, digit in enumerate(otp):
            boxes.nth(i).fill(digit)
        del otp
        submit = page.locator(OTP_SUBMIT_BUTTON).first
        try:
            page.wait_for_function("el => !el.disabled && el.getAttribute('disabled') !== 'true'",
                                   arg=submit.element_handle(), timeout=5000)
        except PlaywrightTimeoutError:
            for i in range(digits):
                boxes.nth(i).fill("")
            message = "The OTP boxes didn't take the digits. Enter the OTP again."
            continue
        submit.click()
        config.status("otp-checking", "Checking the OTP…")
        result = _otp_result(page)
        if result == "ok":
            return
        if result == "kicked":
            fail(page, config.OUTPUT_DIR, "after-otp", "SBI closed the OTP step and returned to the login form. Fetch again")
        for i in range(page.locator(OTP_INPUTS).count()):
            page.locator(OTP_INPUTS).nth(i).fill("")
        if result == "expired":
            if resends < MAX_RESENDS and _resend(page):
                resends += 1
                message = "That OTP expired. A new one was sent; enter it."
                continue
            raise FetchError("The OTP expired. Fetch again.")
        wrong += 1
        if wrong >= MAX_WRONG_OTPS:
            raise ActionNeeded(f"{wrong} wrong OTPs; stopped so SBI doesn't lock the login. Fetch again later.")
        message = f"That OTP was wrong (try {wrong} of {MAX_WRONG_OTPS}). Enter it again."

