"""HDFC popups: which overlays count as popups and which must stop the run.
Markup confirmed from saved pages: ng-bootstrap modals are portalled into
<ngb-modal-window>; login-page blockers have fixed ids (maintenance,
anti-bot, wrong system clock, another session, extra verification). The
permanent "slow internet" bb-alert-ui banner is not a popup, and the
logout confirmation is handled by navigate.logout. Generic handling lives
in guard.handle_popups."""
import re
from contextlib import suppress

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Page

from ..guard import ActionNeeded, FetchError, StopRule, handle_popups

DIALOGS = "ngb-modal-window, .modal.show, [role=dialog][aria-modal=true]"
NOT_POPUPS = "bb-logout-confirm-modal, .logout-confirm"

STOP_RULES = [
    StopRule(r"(account|user|login|customer id)\b.{0,40}\b(locked|blocked|suspended|frozen)|temporarily restricted",
             "HDFC says the login is locked or restricted. Sort it out with HDFC, then fetch again."),
    StopRule(r"(must|need to|required to) change (your )?password|password (has )?expired",
             "HDFC requires a password change. Do it in the HDFC app or website, then fetch again.", soft=True),
    StopRule(r"another (active )?(login|session)|already logged in",
             "Another HDFC session is active. A run that was cancelled earlier can leave one open. Wait 10 to 15 minutes, or log out of HDFC NetBanking in a normal browser, then fetch again."),
    StopRule(r"temporarily unavailable|under maintenance|scheduled (maintenance|downtime)",
             "HDFC NetBanking is under maintenance. Try again later.", exc=FetchError),
    StopRule(r"too many requests|rate limit", "HDFC is limiting requests. Try again later.", exc=FetchError),
    StopRule(r"session (has )?(expired|timed out)|you (are|have been) logged out",
             "HDFC ended the session. Fetch again.", exc=FetchError),
]
KEEPALIVE = r"^(continue|stay logged in|extend( session)?|keep me logged in)$"

# Runs inside every HDFC page, so "Your session is expiring in … Stay Logged In"
# is answered while Python waits on a long step (a 60 s countdown). Clicks only
# a keep-alive button inside a visible dialog; never Logout.
KEEPALIVE_JS = """
(() => {
  const words = new RegExp(%s, 'i');
  const dialogs = 'ngb-modal-window, .modal.show, [role=dialog], [role=alertdialog]';
  const shown = (el) => { const r = el.getBoundingClientRect(); const s = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && s.display !== 'none'; };
  setInterval(() => {
    for (const d of document.querySelectorAll(dialogs)) {
      if (!shown(d)) continue;
      for (const b of d.querySelectorAll('button, [role=button], a')) {
        const label = (b.innerText || '').replace(/\\s+/g, ' ').trim();
        if (shown(b) && words.test(label)) { b.click(); return; }
      }
    }
  }, 1000);
})();
""" % __import__("json").dumps(KEEPALIVE)

# Login-page blockers: (selector, exception, message).
LOGIN_BLOCKERS = [
    ("#bb-blackout-modal-body:visible", FetchError, "HDFC NetBanking is under maintenance. Try again later."),
    ("#anti-bot-error-modal-body:visible", FetchError, "HDFC temporarily restricted login (unusual activity). Try again later."),
    ("#bb-sys-time-checker-modal-body:visible", ActionNeeded, "HDFC says this computer's clock is wrong. Fix the system time, then fetch again."),
    ("#otpBlocked:visible, #nonOtpBlocked:visible, #incorrectOtpBlocked:visible", ActionNeeded, "HDFC has blocked login for now. Sort it out with HDFC, then fetch again."),
    ("#mfa-choose-authenticator-modal-body:visible, #otp-verification-modal-body:visible, #mfa-debit-card-modal-body:visible",
     ActionNeeded, "HDFC asked for extra verification (OTP or debit card). Log in once in the HDFC app or website, then fetch again."),
]


ANOTHER_LOGIN = "#bb-multi-tab-error-modal-body:visible"
PROCEED_HERE = re.compile(r"^\s*proceed( here)?\s*$", re.I)


def proceed_other_login(page: Page) -> bool:
    """HDFC's "Another Login Detected!" popup (it can show right after the
    customer ID is typed): "Proceed Here" ends the other session and goes on.
    Cancel is never clicked. True when the button was pressed."""
    with suppress(PlaywrightError):
        dialog = page.locator(ANOTHER_LOGIN)
        if not dialog.count():
            dialog = page.locator(DIALOGS).filter(has_text=re.compile(r"another login detected", re.I))
        if dialog.count() and dialog.first.is_visible():
            button = dialog.first.get_by_role("button", name=PROCEED_HERE)
            if button.count():
                button.first.evaluate("el => el.click()")
                page.wait_for_timeout(1500)
                return True
    return False


def check_login_blockers(page: Page) -> None:
    proceed_other_login(page)
    for selector, exc, message in LOGIN_BLOCKERS:
        with suppress(PlaywrightError):
            if page.locator(selector).count():
                raise exc(message)


def close_cookie_banner(page: Page) -> None:
    with suppress(PlaywrightError):
        button = page.locator("#cookies-banner-close-btn:visible")
        if button.count():
            button.first.evaluate("el => el.click()")


def dismiss(page: Page) -> list[str]:
    """Close nags and stop for blocking popups (see STOP_RULES)."""
    return handle_popups(page, DIALOGS, STOP_RULES, keepalive_re=KEEPALIVE, ignore_selector=NOT_POPUPS)


def ensure_logged_in_still(page: Page, step: str) -> None:
    """Between steps: close popups and stop clearly if HDFC logged us out."""
    dismiss(page)
    url = page.url.lower()
    if re.search(r"/(login|logout|signin|auth/realms)\b", url) or (
            page.locator("text=/logged out because/i").count()):
        raise FetchError(f"HDFC ended the session during {step}. Fetch again.")
