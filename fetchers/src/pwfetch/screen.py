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


def attach(page: Any, send: Callable[..., None]) -> None:
    """Start streaming `page`. Never fails a fetch: without CDP it does nothing."""
    try:
        cdp = page.context.new_cdp_session(page)
    except Exception:  # noqa: BLE001 - not Chromium, or the page is gone
        return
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
        return
