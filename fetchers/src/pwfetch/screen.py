"""Live pictures of the bank's page for the owner's fetch panel (`screen`
messages, docs/PROTOCOL.md).

Chromium's screencast (CDP `Page.startScreencast`) sends a JPEG whenever the
page changes; at most one a second goes on, small and at modest quality.
Frames arrive while Playwright is working (a click, a wait), which is when
the page changes. They are never written to disk or printed: the server keeps
only the latest one in memory, for the owner, until the fetch ends.

A few pictures are for the owner's fetch log too (`keep`, the last 10 fetches,
in the encrypted vault). They are never taken from the live stream: the bank
code asks for each one at a named place where only the account's own data is on
the page. Before `logged_in`, and after a question the owner has not passed yet,
none is taken. A bank can also end the session by itself and show its login or ask
for a code on any page, so each page is looked at first (`_asks_for_login`), before
and after the picture, and every field on it is covered.

A fetch that fails is the exception (`last`, `trouble`): the owner must see what the bank showed,
most of all when the login fails. That picture may show a login page, but never what was typed,
a CAPTCHA or a QR code: those are covered. A fetch that the owner stopped keeps none.
"""
from __future__ import annotations

import base64
import re
import sys
import time
from typing import Any, Callable

MIN_GAP_S = 0.9


# One live view for each browser context: the page it shows now and the way to send frames.
_VIEWS: dict[int, dict] = {}
# The bank asked for a code or an answer, and no data page was reached since.
_ASKED = False
SHOT_MS = 4000


def _view(page: Any) -> dict | None:
    return _VIEWS.get(id(getattr(page, "context", None)))


def _start(page: Any, send: Callable[..., None]) -> Any | None:
    try:
        cdp = page.context.new_cdp_session(page)
    except Exception:  # noqa: BLE001 - not Chromium, or the page is gone
        return None
    last = [0.0]

    def frame(ev: dict) -> None:
        try:
            cdp.send("Page.screencastFrameAck", {"sessionId": ev["sessionId"]})
        except Exception:  # noqa: BLE001
            return
        now = time.monotonic()
        if now - last[0] < MIN_GAP_S:
            return
        last[0] = now
        send("screen", jpeg_b64=ev["data"])

    try:
        cdp.on("Page.screencastFrame", frame)
        cdp.send("Page.startScreencast", {"format": "jpeg", "quality": 55, "maxWidth": 1000, "maxHeight": 1000})
    except Exception:  # noqa: BLE001
        return None
    return cdp


def attach(page: Any, send: Callable[..., None]) -> None:
    """Start streaming `page`. Never fails a fetch: without CDP it does nothing."""
    cdp = _start(page, send)
    if cdp is not None:
        _VIEWS[id(page.context)] = {"page": page, "cdp": cdp, "send": send}


def show(page: Any) -> None:
    """Move the live view to `page`: call it when the fetch opens another tab (the card page) or
    goes back to the first one, so the owner watches the tab that is being worked on."""
    view = _view(page)
    if view is None or view["page"] is page:
        return
    try:
        view["cdp"].send("Page.stopScreencast")
    except Exception:  # noqa: BLE001 - the old tab may be closed already
        pass
    cdp = _start(page, view["send"])
    if cdp is not None:
        view.update(page=page, cdp=cdp)


def asked() -> None:
    """The bank asks the owner something now: its page is not to be kept."""
    global _ASKED
    _ASKED = True


def logged_in(page: Any, bank: str) -> None:
    """The login is done. The server lets the next bank log in, and pictures may be kept."""
    global _ASKED
    _ASKED = False
    view = _view(page)
    if view is not None:
        view["in"] = True
        view["send"]("progress", stage="login", msg=f"Logged in to {bank}.", logged_in=True)


def keep(page: Any, step: str) -> None:
    """One picture for the fetch log: call it where the account's own data is on the page.
    Never fails a fetch, and never sends one from before the login."""
    global _ASKED
    view = _view(page)
    if view is None or not view.get("in"):
        return
    _ASKED = False
    _shot(view, page, step)


def last(page: Any, step: str = "The last page") -> None:
    """The page a fetch ended on, before the logout (`finally`). After a failure it is taken wherever the
    fetch stopped, the login too. Not when the owner stopped it (that ends at once)."""
    view = _view(page)
    why = sys.exc_info()[1]
    if view is None or type(why).__name__ in ("Cancelled", "KeyboardInterrupt", "SystemExit"):
        return
    if why is not None:
        _shot(view, view["page"], "Where it stopped", failed=True)
    elif view.get("in") and not _ASKED:
        _shot(view, view["page"], step)


def trouble(page: Any, step: str) -> None:
    """One part failed and the fetch goes on: what the page showed."""
    view = _view(page)
    if view is not None:
        _shot(view, page, step, failed=True)


_LOGIN_URL = re.compile(r"/(login|log-in|logon|logout|signin|sign-in|signout|otp|auth|authenticate)\b|auth/realms", re.I)
_LOGIN_FIELD = re.compile(
    r"otp|one.?time|passw|passcode|captcha|mpin|\bpin\b|cvv|user.?(id|name)|log.?in|sign.?in|cust(omer)?.?id|cif", re.I)
_LOGIN_TEXT = re.compile(
    r"(enter|type)\b.{0,30}\b(otp|one.time password|password|captcha|code)\b|scan\b.{0,30}\bqr|session (has )?(expired|timed out|ended)"
    r"|logged out|log ?in (again|to)", re.I | re.S)


def _asks_for_login(page: Any) -> bool:
    """The page, or a frame in it, looks like a login, a code, a CAPTCHA or a QR page. In doubt: yes."""
    for frame in page.frames:
        if _LOGIN_URL.search(re.sub(r"^\w+://[^/]*", "", frame.url)):
            return True
        fields = frame.locator("input:visible").evaluate_all(
            "els => els.map(e => e.type === 'password' ? 'password' : [e.name, e.id, e.autocomplete, e.placeholder,"
            " e.getAttribute('aria-label') || ''].join(' '))")
        if any(_LOGIN_FIELD.search(f) for f in fields) or _LOGIN_TEXT.search(frame.locator("body").inner_text(timeout=SHOT_MS)):
            return True
    return False


_TYPED = "input, textarea, select, [contenteditable]:not([contenteditable=false])"
# A code to scan or to read: a drawing, a picture made on the page, or one that says so.
_CODES = ("canvas, img[src^='data:'], img[src^='blob:'], "
          + ", ".join(f"{t}[{a}*='{w}' i]" for t in ("img", "svg") for a in ("src", "alt") for w in ("captcha", "qr"))
          # Also a box around the code, a code as a background and a code in letters.
          + ", " + ", ".join(f"body [{a}*='{w}' i]" for a in ("id", "class") for w in ("captcha", "qrcode", "qr-", "qr_", "-qr", "_qr"))
          + ", body [id^='qr' i], body [class^='qr' i]")


def _shot(view: dict, page: Any, step: str, failed: bool = False) -> None:
    try:
        if not failed and _asks_for_login(page):
            return
        cover = f"{_TYPED}, {_CODES}" if failed else _TYPED
        jpeg = page.screenshot(type="jpeg", quality=55, scale="css", timeout=SHOT_MS * (2 if failed else 1),
                               mask=[f.locator(cover) for f in page.frames])
        if not failed and _asks_for_login(page):  # it changed while the picture was taken
            return
        view["send"]("screen", jpeg_b64=base64.b64encode(jpeg).decode(), keep=step[:80],
                     **({"failed": True} if failed else {}))
    except Exception:  # noqa: BLE001 - a picture is never worth a fetch
        return
