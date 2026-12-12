"""Login QR codes for the user's job sheet (docs/PROTOCOL.md, `qr`).

HDFC and ICICI log in only by a QR code scanned with the bank's app. The
fetcher reads the bank's own QR image off the login page and sends it as it
is, in a `qr` message, redrawn in the widget's look (qr_style.py) when it can
be read; the web app shows it on the same dark tile. A code is sent
again only when its bytes change. The banks do not say when a code expires,
so `expires_at` is an estimate from the bank's own refresh time.

The image is a login credential: it is never written to disk or the log.
"""
from __future__ import annotations

import base64
import hashlib
import time
from datetime import datetime, timezone
from typing import Callable

from . import qr_style

# A QR PNG is small; a bigger one is not a QR (the server caps it as well).
MAX_PNG_BYTES = 384 * 1024


def expires_at(ttl_s: float, now: float | None = None) -> str:
    """`now + ttl_s` as RFC 3339 UTC, to the second."""
    t = (time.time() if now is None else now) + max(0.0, ttl_s)
    return datetime.fromtimestamp(t, tz=timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def png_from_data_url(src: str | None) -> bytes:
    """The bytes of a `data:image/png;base64,...` image source, or b"" when
    the source is anything else (an http URL is never fetched)."""
    if not src or not src.startswith("data:image/png;base64,"):
        return b""
    try:
        return base64.b64decode(src.split(",", 1)[1], validate=False)
    except ValueError:
        return b""


def is_png(data: bytes) -> bool:
    return data.startswith(b"\x89PNG\r\n\x1a\n") and len(data) <= MAX_PNG_BYTES


class QrSender:
    """Sends each new code once. `send` is `Channel.send`; `ttl_s` is how long
    the bank shows one code."""

    def __init__(self, send: Callable[..., None], ttl_s: float, clock: Callable[[], float] = time.time,
                 bank: str = ""):
        self._send = send
        self.bank = bank
        self.ttl_s = ttl_s
        self._clock = clock
        self._last = ""
        self.sent = 0

    def show(self, png: bytes, ttl_s: float | None = None) -> bool:
        """Send `png` when it is a PNG and differs from the code on screen.
        True when it was sent."""
        if not is_png(png):
            return False
        # Redrawn in the widget's look when the code can be read; the same
        # code screenshotted again (ICICI's canvas) is then the same key.
        styled = qr_style.restyle(png, self.bank) if self.bank else None
        key = hashlib.sha256((styled[0].encode() if styled else png)).hexdigest()
        if styled:
            png = styled[1]
        if key == self._last:
            return False
        self._last = key
        self.sent += 1
        self._send("qr", png_b64=base64.b64encode(png).decode(),
                   expires_at=expires_at(self.ttl_s if ttl_s is None else ttl_s, self._clock()))
        return True

    def forget(self) -> None:
        """The code on screen is gone (scanned or expired)."""
        self._last = ""
