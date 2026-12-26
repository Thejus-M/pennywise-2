"""The fetcher side of docs/PROTOCOL.md: JSON lines in on stdin, out on stdout.

`Channel.open()` takes the real stdout for protocol lines only and points
`sys.stdout` at stderr, so a stray print from bank code can never corrupt the
protocol (stderr is the job log, which the server redacts).
"""
from __future__ import annotations

import contextlib
import json
import os
import queue
import signal
import sys
import threading
import time
from typing import Any, TextIO

PROTOCOL = 1


class Cancelled(BaseException):
    """The user pressed cancel, or the server closed stdin. It comes one time only, so no
    `except Exception` may take it."""


class Channel:
    """Protocol lines. A thread reads stdin, so a `cancel` (or the server
    closing stdin) is seen at once, even while the bank page is busy: it
    signals this process with SIGTERM, which raises Cancelled in the main
    thread, and the bank code's `finally` logs out of the bank."""

    def __init__(self, out: TextIO, inp: TextIO):
        self._out = out
        self._in = inp
        self._q: queue.Queue = queue.Queue()
        self._cancelled = False
        threading.Thread(target=self._pump, daemon=True).start()

    def _pump(self) -> None:
        while True:
            line = self._in.readline()
            if not line:
                self._q.put(None)
                self._stop()
                return
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            if isinstance(msg, dict) and msg.get("t") == "cancel":
                self._q.put(msg)
                self._stop()
                return
            self._q.put(msg)

    def _stop(self) -> None:
        if not self._cancelled:
            self._cancelled = True
            with contextlib.suppress(Exception):
                os.kill(os.getpid(), signal.SIGTERM)

    @classmethod
    def open(cls) -> "Channel":
        out = os.fdopen(os.dup(sys.stdout.fileno()), "w", encoding="utf-8", buffering=1)
        sys.stdout = sys.stderr
        return cls(out, sys.stdin)

    def send(self, t: str, **fields: Any) -> None:
        self._out.write(json.dumps({"t": t, **fields}, ensure_ascii=False, separators=(",", ":")) + "\n")
        self._out.flush()

    def read(self, timeout: float | None = None) -> dict | None:
        """The next message, or None after `timeout` seconds."""
        try:
            msg = self._q.get(timeout=max(0.0, timeout)) if timeout is not None else self._q.get()
        except queue.Empty:
            return None
        if msg is None:
            self._q.put(None)
            raise Cancelled("input closed")
        if not isinstance(msg, dict) or "t" not in msg:
            raise ValueError("bad message")
        if msg["t"] == "cancel":
            self._q.put(msg)
            raise Cancelled("cancelled")
        return msg

    def poll(self) -> None:
        """Read what is already waiting without blocking (a `cancel` raises)."""
        while self.read(timeout=0) is not None:
            pass

    def wait_for(self, kind: str, timeout: float) -> str | None:
        """The `value` of the next `kind` message (`otp` or `input`), or None on timeout."""
        deadline = time.monotonic() + timeout
        while (left := deadline - time.monotonic()) > 0:
            msg = self.read(left)
            if msg is None:
                return None
            if msg["t"] == kind and isinstance(msg.get("value"), str):
                return msg["value"].strip()
        return None


def minor(amount: float) -> int:
    """Rupees as shown (a float the page parsed) to paise."""
    return int(round(amount * 100))
