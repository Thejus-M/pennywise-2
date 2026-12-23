"""Live pictures of the bank's page for the owner's fetch panel (`screen`
messages, docs/PROTOCOL.md).

Chromium's screencast (CDP `Page.startScreencast`) sends a JPEG whenever the
page changes; at most one a second goes on, small and at modest quality.
Frames arrive while Playwright is working (a click, a wait), which is when
the page changes. They are never written to disk or printed: the server keeps
only the latest one in memory, for the owner, until the fetch ends.
"""
from __future__ import annotations

import time
from typing import Any, Callable

MIN_GAP_S = 0.9


# One live view for each browser context: the page it shows now and the way to send frames.
_VIEWS: dict[int, dict] = {}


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
    view = _VIEWS.get(id(page.context))
    if view is None or view["page"] is page:
        return
    try:
        view["cdp"].send("Page.stopScreencast")
    except Exception:  # noqa: BLE001 - the old tab may be closed already
        pass
    cdp = _start(page, view["send"])
    if cdp is not None:
        view.update(page=page, cdp=cdp)
