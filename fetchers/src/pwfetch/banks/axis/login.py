"""Axis NetBanking login: the customer ID and password saved in Pennywise,
then the login OTP, asked for as a `need_otp` message (guard.ASK). Ported
from the old axis-statement-fetcher. Selectors are confirmed from saved page
dumps.

Safety rules: a rejected password or a locked account stops at once (a
retry can lock the account); at most 3 wrong codes; a code nobody enters
within 5 minutes ends the run; the answer "resend" asks for a new code.
Login only counts as done once the dashboard's ACCOUNTS menu is visible."""
import re
import time

from playwright.sync_api import Page

from . import config, human, popups
from .. import guard
from ..guard import (ActionNeeded, FetchError, PlaywrightError, PlaywrightTimeoutError, dump, fail,
                     first_line, read_otp)

CUSTOMER_ID_INPUT = "#custid"
PASSWORD_INPUT = "#pass"
LOGIN_BUTTON = "#APLOGIN"
CAPTCHA_INPUT = ".captcha-input input, input.captcha-input"
# Two-factor screen ("Enter Mobile App Code for Login"): six single-digit boxes
# and a Confirm button that enables when they are full; RESEND OTP link.
OTP_INPUT = "input.designotp"
OTP_CONFIRM_BUTTON = "button:has-text('Confirm')"
# The SMS-OTP page (2026-12-06) calls it "Submit"; disabled until the six boxes are full.
OTP_SUBMIT_BUTTON = "button.submitbtn[id^='otp_CNFOTP']"
OTP_RESEND = "#resendOTP"
DASHBOARD_READY = "#navList1"
ERROR_TEXT = "mat-error:visible, .mat-snack-bar-container:visible, .error-msg:visible, .toast-message:visible"

MAX_WRONG_OTPS = 3
MAX_RESENDS = 2
OTP_WAIT_S = 300


def open_login_page(page: Page) -> None:
    """Opens the login page, retrying network failures and slow loads twice."""
    pauses = (5, 15)
    for attempt in range(len(pauses) + 1):
        last = attempt == len(pauses)
        try:
            response = page.goto(config.LOGIN_URL, wait_until="domcontentloaded", timeout=60000)
        except PlaywrightError as exc:
            if last:
                raise FetchError(f"Can't reach Axis NetBanking ({first_line(exc, 80)}).")
            time.sleep(pauses[attempt])
            continue
        if response is not None and response.status >= 500:
            raise FetchError(f"Axis NetBanking returned HTTP {response.status}. Try again later.")
        try:
            page.locator(CUSTOMER_ID_INPUT).wait_for(state="visible", timeout=30000)
            return
        except PlaywrightTimeoutError:
            if "access denied" in page.title().lower():
                raise FetchError("Axis blocked the request (Access Denied). Try again later.")
            popups.dismiss(page)
            if last:
                fail(page, config.OUTPUT_DIR, "login-page", "The Axis login page didn't load")
            time.sleep(pauses[attempt])


def _wait_any(page: Page, checks: dict, timeout_s: float) -> str | None:
    """Name of the first check whose locator is visible, polling every 250 ms."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        for name, locator in checks.items():
            if locator.count() and locator.first.is_visible():
                return name
        page.wait_for_timeout(250)
    return None


def _error_text(page: Page) -> str:
    errors = page.locator(ERROR_TEXT)
    return " ".join(" ".join(errors.nth(i).inner_text().split()) for i in range(errors.count()))


LOGIN_TO_SELECT = "mat-select[formcontrolname='menuKey']"


def choose_login_to(page: Page, option: str) -> None:
    """The login page's "Login directly to" box: pick an option (e.g. "Credit Cards")
    before Login, so the login goes straight to that part of the site."""
    select = page.locator(LOGIN_TO_SELECT).first
    if not select.count():
        raise FetchError("The login page has no 'Login directly to' box.")
    select.click(timeout=8000)
    page.locator("mat-option").filter(has_text=option).first.click(timeout=8000)


def _otp_dialog_open(page: Page) -> bool:
    """True while the Axis OTP dialog is on screen (its text or its boxes)."""
    dialog = page.locator("mat-dialog-container, .cdk-overlay-container [role=dialog]")
    try:
        if page.locator(OTP_INPUT).count() and page.locator(OTP_INPUT).first.is_visible():
            return True
        return dialog.count() > 0 and bool(re.search(r"Enter OTP|OTP Sent", dialog.first.inner_text(), re.I))
    except Exception:
        return False


def login(page: Page, login_to: str | None = None) -> None:
    popups.logging_in = True
    popups.dismiss(page)
    human.pause(1.5, 3.5, page)          # a person reads the page first
    human.type_text(page.locator(CUSTOMER_ID_INPUT), config.USERNAME)
    human.pause(0.5, 1.5, page)
    human.type_text(page.locator(PASSWORD_INPUT), config.PASSWORD)
    if page.locator(CAPTCHA_INPUT).count() and page.locator(CAPTCHA_INPUT).first.is_visible():
        raise ActionNeeded("Axis is asking for a CAPTCHA. Log in once on the Axis website, then fetch again.")
    human.pause(0.6, 1.6, page)
    if login_to:
        choose_login_to(page, login_to)
    guard.login_sent()
    human.click(page.locator(LOGIN_BUTTON))

    outcome = _wait_any(page, {
        "otp": page.locator(OTP_INPUT),
        "home": page.locator(DASHBOARD_READY),
        "error": page.locator(ERROR_TEXT),
        "popup": page.locator(popups.DIALOGS),
    }, timeout_s=30)
    if outcome in ("error", "popup"):
        if _otp_dialog_open(page):
            # The OTP dialog, not a popup: wait for its boxes instead of closing it.
            outcome = _wait_any(page, {"otp": page.locator(OTP_INPUT)}, 20)
        else:
            popups.dismiss(page)  # raises for locked / wrong password / maintenance
    if outcome in ("error", "popup"):
        text = _error_text(page)
        if re.search(r"invalid|incorrect|wrong", text, re.I):
            raise ActionNeeded("Axis rejected the customer ID or password. "
                               "Stopped after one try so the account doesn't lock.")
        outcome = _wait_any(page, {"otp": page.locator(OTP_INPUT), "home": page.locator(DASHBOARD_READY)}, 15)
    if outcome == "home":
        return _after_login(page)
    if outcome != "otp":
        if page.locator(CAPTCHA_INPUT).count() and page.locator(CAPTCHA_INPUT).first.is_visible():
            raise ActionNeeded("Axis is asking for a CAPTCHA. Log in once on the Axis website, then fetch again.")
        fail(page, config.OUTPUT_DIR, "after-login", "No OTP screen appeared after login")
    _enter_otp(page)
    _after_login(page)


SECURITY_TITLE = "Verification of Security Questions"
SECURITY_INPUT = "input:visible:not([type=hidden]):not([type=checkbox]):not([type=radio])"


def _on_security_page(page: Page) -> bool:
    try:
        return SECURITY_TITLE.lower() in page.locator("body").inner_text(timeout=2000).lower()
    except PlaywrightError:
        return False


def ask_answer(question: str) -> str | None:
    """The user's answer to one security question (guard.ASK, kind text)."""
    from .. import guard

    if guard.ASK is None:
        return None
    value = guard.ASK("text", f"Axis asks: {question}", 0, OTP_WAIT_S)
    return value.strip() if value else None


def answer_security_questions(page: Page) -> bool:
    """Axis shows "Verification of Security Questions" (a full page, not a
    popup) when it sees a new browser. Each question goes to the user as a
    `need_input` text prompt. Returns False when that page is not showing.
    The answers are never printed or stored."""
    try:
        body = page.locator("body").inner_text(timeout=2000)
    except PlaywrightError:
        return False
    if SECURITY_TITLE.lower() not in body.lower():
        return False
    questions = [" ".join(q.split()) for q in re.findall(r"Q\d+\s*\.\s*(.+?\?)", body)]
    inputs = page.locator(SECURITY_INPUT)
    if not questions or not inputs.count():
        fail(page, config.OUTPUT_DIR, "security-questions", "Axis asked security questions that I could not read")
    chosen = []
    for question in questions:
        # Asked each time Axis shows the page (it does so for a browser it
        # has not seen; the saved profile makes that rare). Never stored.
        answer = ask_answer(question)
        if not answer:
            raise FetchError("No answer to the Axis security question came. Fetch again.")
        chosen.append(answer)
    config.status("login", "Answering the Axis security question…")
    for i, answer in enumerate(chosen[:inputs.count()]):
        human.type_text(inputs.nth(i), answer)
    del chosen
    confirm = page.locator(OTP_CONFIRM_BUTTON).first
    human.pause(0.5, 1.2, page)
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        try:
            ready = confirm.is_visible() and confirm.is_enabled() \
                and "mat-button-disabled" not in (confirm.get_attribute("class") or "")
        except PlaywrightError:
            ready = False        # the page changed under us
        if ready:
            break
        if not _on_security_page(page):
            return True          # Axis already moved on
        page.wait_for_timeout(300)
    else:
        fail(page, config.OUTPUT_DIR, "security-confirm", "The Confirm button on the Axis security page never became active")
    human.click(confirm)
    page.wait_for_timeout(1500)
    if _on_security_page(page) and _error_text(page):
        raise ActionNeeded("Axis refused the security answer. Stopped so Axis doesn't lock the login. "
                           "Fetch again and check the answer.")
    return True


def _after_login(page: Page) -> None:
    popups.logging_in = False
    config.status("login", "Logged in. Opening your accounts…")
    popups.dismiss(page)  # offers, KYC/profile nags, password-expiry reminders
    for _ in range(3):    # a new-browser question page, then maybe a "What's New" popup after it
        if not answer_security_questions(page):
            break
        popups.dismiss(page)


def _shown(page: Page, selector: str) -> bool:
    loc = page.locator(selector)
    return loc.count() > 0 and loc.first.is_visible()


def _otp_result(page: Page) -> str:
    """"ok" once the dashboard shows; "wrong" if the code was refused;
    "expired"; "kicked" if Axis sent us back to the login form.
    The login form sits under the OTP dialog while Axis checks the code, so
    it counts as "kicked" only once the OTP boxes are gone for 3 s."""
    deadline = time.monotonic() + 45
    gone_since = None
    while time.monotonic() < deadline:
        if _shown(page, DASHBOARD_READY) or "Dashboard" in page.title():
            return "ok"
        if _shown(page, CUSTOMER_ID_INPUT) and not _shown(page, OTP_INPUT):
            gone_since = gone_since or time.monotonic()
            if time.monotonic() - gone_since >= 3:
                return "kicked"
        else:
            gone_since = None
        if answer_security_questions(page):
            continue
        text = _error_text(page)
        if re.search(r"expired|time ?out", text, re.I):
            return "expired"
        if re.search(r"attempts|exceeded|locked", text, re.I):
            raise ActionNeeded("Too many wrong codes; Axis ended the login. Wait a while, then fetch again.")
        if text:
            return "wrong"
        if page.locator(popups.DIALOGS).count():
            popups.dismiss(page)
        page.wait_for_timeout(500)
    return "wrong" if "Two-Factor" in page.title() else "kicked"


def _resend(page: Page) -> bool:
    link = page.locator(OTP_RESEND)
    if link.count() and link.first.is_visible():
        link.first.click()
        return True
    return False


def _enter_otp(page: Page) -> None:
    boxes = page.locator(OTP_INPUT)
    digits = boxes.count()
    wrong = resends = 0
    message = "Enter the Login OTP sent to your mobile."
    print("OTP page saved:", dump(page, config.OUTPUT_DIR, "otp-page"), flush=True)  # before any digit is typed
    while True:
        config.status("otp", message)
        otp, source = read_otp(message, digits, OTP_WAIT_S, "")
        if otp is None:
            raise FetchError(f"No OTP came within {OTP_WAIT_S // 60} minutes.")
        otp = otp.strip()
        if otp.lower() in ("r", "resend"):
            if resends < MAX_RESENDS and _resend(page):
                resends += 1
                message = "A new code was requested. Enter it when it arrives."
            else:
                message = "A new code can't be requested right now. Enter the current one."
            continue
        if not otp.isdigit() or len(otp) != digits:
            message = f"Enter the {digits}-digit OTP. The last entry was empty or not {digits} digits."
            continue
        for i, digit in enumerate(otp):
            human.type_text(boxes.nth(i), digit)
        del otp
        # Diagnostics: how many digits each box holds (never the digits themselves).
        print(f"Boxes hold {[len(boxes.nth(i).input_value()) for i in range(digits)]} characters.", flush=True)
        submit = page.locator(OTP_SUBMIT_BUTTON).first
        try:
            submit.wait_for(state="visible", timeout=10000)
            page.wait_for_function("el => !el.disabled && !el.classList.contains('mat-button-disabled')",
                                   arg=submit.element_handle(), timeout=10000)
        except PlaywrightTimeoutError:
            # Still disabled after 10 s: say why, keep a page dump, and try Enter once.
            print(f"Submit button not enabled (count: {submit.count()}, visible: {submit.is_visible() if submit.count() else False}); "
                  "pressed Enter in the last box.", flush=True)
            dump(page, config.OUTPUT_DIR, "otp-submit")
            boxes.nth(digits - 1).press("Enter")
        else:
            human.click(submit)
        config.status("otp", "Checking the OTP…")
        result = _otp_result(page)
        if result == "ok":
            return
        if result == "kicked":
            fail(page, config.OUTPUT_DIR, "after-otp", "Axis returned to the login page after the OTP. Fetch again")
        for i in range(digits):
            boxes.nth(i).fill("")
        if result == "expired":
            if resends < MAX_RESENDS and _resend(page):
                resends += 1
                message = "That code expired. A new one was sent; enter it."
                continue
            raise FetchError("The OTP expired. Fetch again.")
        wrong += 1
        if wrong >= MAX_WRONG_OTPS:
            raise ActionNeeded(f"{wrong} wrong OTPs; stopped so Axis doesn't lock the login. Fetch again later.")
        message = f"That OTP was wrong (try {wrong} of {MAX_WRONG_OTPS}). Enter it again."
