"""Live pictures of the bank's page for the owner's fetch panel (`screen`
messages, docs/PROTOCOL.md).

Chromium's screencast (CDP `Page.startScreencast`) sends a JPEG whenever the
page changes; at most one a second goes on, small and at modest quality.
Frames arrive while Playwright is working (a click, a wait), which is when
the page changes. They are never written to disk or printed: the server keeps
only the latest one in memory, for the owner, until the fetch ends.

Pictures are for the owner's fetch log too (the last 10 fetches, in the encrypted
vault): one at each named place (`keep`), and one each time the page changed
(`changed`, the owner's order of 2026-12-26). They are never taken from the live
stream, which covers nothing: that only says that something changed, and the picture
is taken when the fetch waits. Before `logged_in`, and after a question the owner has not passed yet,
none is taken. A bank can also end the session by itself and show its login or ask
for a code on any page, so each page is looked at first (`_asks_for_login`), before
and after the picture, and every field on it is covered.

A fetch that fails is the exception (`last`, `trouble`): the owner must see what the bank showed,
most of all when the login fails. That picture may show a login page, but never what was typed,
a CAPTCHA or a QR code: those are covered. A fetch that the owner stopped keeps none.

The way to that failure counts too (the owner's order of 2026-12-26, "save every screenshot"): each change of
a login or code page is sent as `login`, covered the same way. The server holds those in memory and saves
them only when the fetch fails.
"""
from __future__ import annotations

import base64
import hashlib
import re
import sys
import time
from typing import Any, Callable

from .protocol import Cancelled

MIN_GAP_S = 0.9


# One live view for each browser context: the page it shows now and the way to send frames.
_VIEWS: dict[int, dict] = {}
# The bank asked for a code or an answer, and no data page was reached since.
_ASKED = False
SHOT_MS = 4000
# Pictures of a change: the shortest time between two, the most of them, and the most time they may take
# from one fetch. The named ones come on top (the server keeps 60 of a fetch).
CHANGE_GAP_S = 2.0
CHANGES = 44
CHANGE_TIME_S = 60.0
# The same for the pages of the login and the code.
LOGIN_CHANGES = 20
LOGIN_TIME_S = 30.0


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
        view = _view(page)
        if view is not None:
            view["new"] = True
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
        _watch_waits(type(page))


def _watch_waits(kind: type) -> None:
    """Every wait of a fetch is a moment to look at the page: the bank code need not say where."""
    wait = kind.wait_for_timeout
    if getattr(wait, "looks", False):
        return

    def wait_and_look(self: Any, timeout: float) -> None:
        wait(self, timeout)
        changed(self)

    wait_and_look.looks = True  # type: ignore[attr-defined]
    kind.wait_for_timeout = wait_and_look  # type: ignore[method-assign]


def changed(page: Any) -> None:
    """A picture for the fetch log when the page shows something new. Of the login and of a page that asks
    something it is covered, and kept only by a fetch that fails. Never worth a fetch: it ends itself when
    it takes too long."""
    view = _view(page)
    if view is None or view["page"] is not page or not view.get("new"):
        return
    login = not view.get("in") or _ASKED
    n, spent, most, longest = ("login_n", "login_spent", LOGIN_CHANGES, LOGIN_TIME_S) if login else ("n", "spent", CHANGES, CHANGE_TIME_S)
    now = time.monotonic()
    if now - view.get("at", 0.0) < CHANGE_GAP_S or view.get(n, 0) >= most or view.get(spent, 0.0) >= longest:
        return
    view["new"] = False
    try:
        # A spinner or a clock is no change: what it says is.
        text = "\n".join([page.url, *(f.locator("body").inner_text(timeout=SHOT_MS) for f in page.frames)])
        seen = hashlib.sha256(re.sub(r"\b\d{1,2}:\d\d(:\d\d)?\b", "", text).encode()).hexdigest() + n
        if seen != view.get("seen"):
            view["seen"] = seen
            title = _heading(page)
            if (not login and _shot(view, page, title, quality=40)) or _shot(view, page, title, quality=40, login=True):
                view[n] = view.get(n, 0) + 1
    except Cancelled:
        raise  # a Stop comes one time only, and it can come here
    except Exception:  # noqa: BLE001 - a picture is never worth a fetch
        pass
    view["at"] = time.monotonic()
    view[spent] = view.get(spent, 0.0) + view["at"] - now


def _heading(page: Any) -> str:
    return " ".join(page.title().split())[:80] or "The page changed"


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
        _shot(view, view["page"], "Where it stopped", failed=True, ending=True)
    elif view.get("in") and not _ASKED:
        _shot(view, view["page"], step, ending=True)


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


def _shot(view: dict, page: Any, step: str, failed: bool = False, quality: int = 55, ending: bool = False,
          login: bool = False) -> bool:
    covered = failed or login
    try:
        if not covered and _asks_for_login(page):
            return False
        cover = f"{_TYPED}, {_CODES}" if covered else _TYPED
        jpeg = page.screenshot(type="jpeg", quality=quality, scale="css", timeout=SHOT_MS * (2 if failed else 1),
                               mask=[f.locator(cover) for f in page.frames])
        if not covered and _asks_for_login(page):  # it changed while the picture was taken
            return False
        view["send"]("screen", jpeg_b64=base64.b64encode(jpeg).decode(), keep=step[:80],
                     **({"failed": True} if failed else {"login": True} if login else {}))
        return True
    except Cancelled:
        if ending:  # the log out still comes
            return False
        raise
    except Exception:  # noqa: BLE001 - a picture is never worth a fetch
        return False
