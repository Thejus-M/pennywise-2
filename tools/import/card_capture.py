"""Pictures of the Axis card page while YOU scroll it in your own browser.

Axis refuses automated browsers on that page, so nothing here opens, clicks or
scrolls it. This only takes pictures of your screen, and only while the window
in front is the card page: not the login page, not another window or tab.
The pictures stay on this PC, readable by you only."""
from __future__ import annotations

import hashlib
import json
import re
import subprocess
import threading
import time
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SAMPLES = ROOT / "data" / "axis-samples"
LOGIN_URL = "https://omni.axis.bank.in/axisretailbanking/"
# The card site's own title ("Axis Bank | Credit Card"); the login page has no "credit card".
TITLE = r"axis.*credit\s*card"
EVERY_S = 0.7


def front_window() -> dict | None:
    """The window in front: {address, title, class, at, size}."""
    try:
        out = subprocess.run(["hyprctl", "activewindow", "-j"], capture_output=True, text=True, timeout=5).stdout
        w = json.loads(out or "{}")
    except (OSError, ValueError, subprocess.SubprocessError):
        return None
    return w if isinstance(w, dict) and w.get("address") and w.get("size") else None


def is_card_page(window: dict | None, title: str = TITLE) -> bool:
    return bool(window and re.search(title, window.get("title") or "", re.I))


def shoot(window: dict) -> bytes:
    (x, y), (w, h) = window["at"], window["size"]
    return subprocess.run(["grim", "-g", f"{x},{y} {w}x{h}", "-"], capture_output=True, check=True, timeout=15).stdout


def same_place(a: dict, b: dict | None) -> bool:
    return bool(b) and all(a.get(k) == b.get(k) for k in ("address", "title", "at", "size"))


class Capture:
    """Takes pictures until `stop` is set. `titles`: other Axis windows seen."""

    def __init__(self, folder: Path, title: str = TITLE, window=front_window, shoot=shoot):
        self.folder, self.title, self.window, self.shoot = folder, title, window, shoot
        self.files: list[Path] = []
        self.titles: set[str] = set()
        self.stop = threading.Event()
        self._last = ""

    def once(self) -> bool:
        """One picture, when the card page is in front and looks new."""
        w = self.window()
        if not is_card_page(w, self.title):
            if w and "axis" in (w.get("title") or "").lower():
                self.titles.add(w["title"])
            return False
        png = self.shoot(w)
        # The window changed while the picture was taken: it can show something else.
        if not same_place(w, self.window()):
            return False
        digest = hashlib.sha256(png).hexdigest()
        if digest == self._last:
            return False
        self._last = digest
        path = self.folder / f"{len(self.files) + 1:03d}.png"
        path.touch(mode=0o600)
        path.write_bytes(png)
        self.files.append(path)
        return True

    def run(self) -> None:
        while not self.stop.is_set():
            try:
                if self.once():
                    print(f"\r  {len(self.files)} pictures", end="", flush=True)
            except (OSError, subprocess.SubprocessError) as exc:
                print(f"\nNo picture: {type(exc).__name__}", flush=True)
            self.stop.wait(EVERY_S)


def new_folder() -> Path:
    SAMPLES.mkdir(parents=True, exist_ok=True, mode=0o700)
    SAMPLES.chmod(0o700)
    folder = SAMPLES / datetime.now().strftime("%Y%m%d-%H%M%S")
    folder.mkdir(mode=0o700)
    return folder


def capture(title: str = TITLE, open_login: bool = True) -> Capture:
    if open_login:
        subprocess.Popen(["xdg-open", LOGIN_URL], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         start_new_session=True)
    print("1. Log in to Axis in your browser and open the credit card's payments.")
    input("2. Press Enter here when the payments are on the screen. ")
    c = Capture(new_folder(), title)
    worker = threading.Thread(target=c.run, daemon=True)
    worker.start()
    print("3. Go to the browser. Scroll slowly from top to bottom, about half a screen at a time.\n"
          "   Then open one past month and scroll it too.")
    try:
        input("4. Come back here and press Enter to stop.\n")
    finally:
        c.stop.set()
        worker.join(timeout=20)
    if not c.files:
        c.folder.rmdir()
    return c
