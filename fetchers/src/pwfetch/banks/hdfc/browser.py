"""A fresh headless Chromium for each HDFC fetch (no saved profile: HDFC
logs out at the end of every fetch, and each login is a new QR scan).

HDFC returns 403 to Playwright's default headless user-agent, but serves the
login page normally with a regular desktop Chrome user-agent.
HDFC_HEADED=1 shows the window, to watch a run or debug a page.
"""
from __future__ import annotations

import os

from playwright.sync_api import Browser, BrowserContext, Page, Playwright

from ..guard import install_page_guards, launch_with_install
from . import popups

_DESKTOP_USER_AGENT = (
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) "
    "Chrome/131.0.0.0 Safari/537.36"
)
HEADED = os.environ.get("HDFC_HEADED") == "1"


def open_context(playwright: Playwright, on_status=None) -> tuple[Browser, BrowserContext, Page]:
    """Returns (browser, context, page); the caller closes both."""
    browser = launch_with_install(lambda: playwright.chromium.launch(
        headless=not HEADED,
        channel="chromium",
        args=["--disable-blink-features=AutomationControlled"],
    ), on_status)
    context = browser.new_context(
        user_agent=_DESKTOP_USER_AGENT,
        viewport={"width": 1366, "height": 900},
        device_scale_factor=3,
    )
    context.add_init_script(popups.KEEPALIVE_JS)  # answers "Stay Logged In" during long steps
    page = context.new_page()
    install_page_guards(context, page)
    return browser, context, page


def click_via_js(page: Page, selector: str, *, timeout: int = 10_000) -> None:
    """Waits for `selector` to exist, then calls .click() on the element in
    the page. HDFC's sticky header has a search box that can overlap nav
    elements, so a real mouse click (even force=True) can land on it."""
    page.wait_for_selector(selector, state="attached", timeout=timeout)
    page.locator(selector).first.evaluate("el => el.click()")


def looks_logged_out(page: Page) -> bool:
    """Are we on (or bounced back to) a login or auth page? A substring
    match: HDFC redirects the bare login URL to deeper paths."""
    url = page.url.lower()
    return any(keyword in url for keyword in ("login", "signin", "sign-in", "auth", "logout"))
