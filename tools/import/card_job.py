"""The credit card step of "Fetch Axis": started by the server on the owner's
own PC (crates/server/src/jobs.rs, start_card), it speaks docs/PROTOCOL.md.

Axis's card site refuses automated browsers, so nothing here opens, clicks or
scrolls the card: the owner logs in and scrolls in their own browser. This only
takes pictures of that window while the card page is in front, reads them on
this PC, and ends when every payment the page counts was read. The pictures
are in a private folder in memory (XDG_RUNTIME_DIR) and always deleted. No
picture and no bank login passes through the server."""
from __future__ import annotations

import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import Future, ThreadPoolExecutor
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "tools" / "import"), str(ROOT / "fetchers" / "src")]

import axis_card  # noqa: E402
import card_capture  # noqa: E402
from pwfetch.protocol import Cancelled, Channel  # noqa: E402

WAIT_S = 600.0  # without a new picture of the card page
TOTAL_S = 25 * 60.0  # in all; before the server ends the step (CARD_LIMIT)
PICTURES = "pennywise-card-"
STUCK_S = 20.0
LOOK_S = 0.6
START = "Log in to Axis in the browser on the PC, open the card, then Unbilled Transactions, and scroll to the end."


class Stop(Exception):
    """The step ends without a save; the message is for the owner."""


def join_desktop() -> None:
    """The server can start before the desktop, so ask systemd for the
    session's variables (Wayland, Hyprland) as they are now."""
    try:
        out = subprocess.run(["systemctl", "--user", "show-environment"], capture_output=True, text=True, timeout=5).stdout
    except (OSError, subprocess.SubprocessError):
        return
    for line in out.splitlines():
        k, _, v = line.partition("=")
        if k and not k.startswith("PW_") and not v.startswith("$'"):
            os.environ[k] = v


def notify(text: str) -> None:
    """The owner looks at the bank's window, not at Pennywise."""
    try:
        subprocess.run(["notify-send", "-a", "Pennywise", "-t", "6000", "Pennywise", text],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5)
    except (OSError, subprocess.SubprocessError):
        pass


def open_axis() -> None:
    """Axis's login page in the owner's browser, in a scope of its own: a
    browser started here must not close when the Pennywise server restarts."""
    cmd = ["xdg-open", card_capture.LOGIN_URL]
    if shutil.which("systemd-run"):
        cmd = ["systemd-run", "--user", "--scope", "--quiet", "--collect", *cmd]
    subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                     stderr=subprocess.DEVNULL, start_new_session=True)


def private_folder() -> Path:
    """Where the pictures go. One step runs at a time, so a folder that is
    there already was left by a step that was killed."""
    base = os.environ.get("XDG_RUNTIME_DIR")
    for old in Path(base or tempfile.gettempdir()).glob(PICTURES + "*"):
        shutil.rmtree(old, ignore_errors=True)
    return Path(tempfile.mkdtemp(prefix=PICTURES, dir=base))


def card_is_open() -> bool:
    """A card page is open already, whoever opened it."""
    try:
        out = subprocess.run(["hyprctl", "clients", "-j"], capture_output=True, text=True, timeout=5).stdout
        return any(card_capture.is_card_page(w) for w in json.loads(out or "[]"))
    except (OSError, ValueError, subprocess.SubprocessError):
        return False


class Reading:
    """What the pictures showed so far, in the order they were taken."""

    def __init__(self, join, most):
        self.join, self.most = join, most
        self.pictures: list[list] = []
        self.count: int | None = None
        self.outstanding = ""
        self.last4: list[str] = []
        self.elsewhere = False  # another list than the unbilled one is shown

    def add(self, got: dict) -> None:
        head = got["head"]
        self.last4 += head["last4"]
        self.outstanding = got["outstanding"] or self.outstanding
        n = head["counts"][0] if head["counts"] else None
        if head["unbilled"]:
            self.elsewhere = False
            if n is not None and n != self.count:
                self.count, self.pictures = n, []
        elif n is not None and n != self.count:
            self.elsewhere = True
        if self.count is not None and not self.elsewhere and got["rows"]:
            self.pictures.append(got["rows"])

    def rows(self) -> tuple[list, list[str]]:
        return self.join(self.pictures)

    def whole(self) -> bool:
        rows, unsure = self.rows()
        return self.count is not None and len(rows) == self.count and not unsure


def pick(last4: list[str], cards: list[str], most) -> str:
    seen = most([x for x in last4 if x in cards] or last4)
    if seen in cards or (seen and not cards and last4.count(seen) > 1):
        return seen
    if seen is None and len(cards) == 1:
        return cards[0]
    raise Stop("The card's last 4 digits could not be read, or Axis did not list that card. Nothing was saved.")


def watch(ch, reading: Reading, capture, read, *, now=time.monotonic, sleep=time.sleep, tell=notify, pool=None) -> None:
    """Takes and reads pictures until the whole list was read."""
    said, last_new, told = "", now(), False
    began = last_new
    waiting: list[Future] = []
    own = pool or ThreadPoolExecutor(max_workers=4)
    try:
        while True:
            ch.poll()  # a skip raises Cancelled
            try:
                fresh = capture.once()
            except (OSError, subprocess.SubprocessError):
                fresh = False
            if fresh:
                last_new, told = now(), False
                waiting.append(own.submit(read, capture.files[-1]))
            while waiting and waiting[0].done():
                try:
                    reading.add(waiting.pop(0).result())
                except (OSError, ValueError, subprocess.SubprocessError):
                    continue
                if reading.whole():
                    return
            have = len(reading.rows()[0])
            still = now() - last_new
            if reading.count is None:
                msg = "The card is open. Now open Unbilled Transactions and scroll to the end." if capture.files else START
            elif still > STUCK_S and not waiting:
                msg = f"{have} of {reading.count} payments read. Scroll the list again slowly, or zoom the page one step."
                if not told:
                    told = True
                    tell(msg)
            else:
                msg = f"{have} of {reading.count} payments read. Keep scrolling slowly."
            if msg != said:
                said = msg
                ch.send("progress", stage="card", msg=msg)
            if still > WAIT_S or now() - began > TOTAL_S:
                raise Stop("The card page was not read in time, so the card was not updated. Press Fetch to try again.")
            sleep(LOOK_S)
    finally:
        if pool is None:
            own.shutdown(wait=False, cancel_futures=True)


def send(ch, reading: Reading, hello: dict, today: date) -> dict:
    """The finished payments as protocol lines."""
    cards: dict = hello.get("cards") or {}  # last4: has payments saved
    last4 = pick(reading.last4, list(cards), reading.most)
    found = [vars(r) for r in reading.rows()[0]]
    try:
        rows = axis_card.dated({"rows": found}, today)
    except axis_card.Unclear as e:
        raise Stop(f"{e} Nothing was saved.") from None
    done = [r for r in rows if not r["pending"]]
    ref, warnings = f"axis:card:{last4}", []
    ch.send("account", ext_ref=ref, kind="credit_card", last4=last4, name=f"Axis card ••{last4}",
            currency="INR", quiet=not done)
    for i, r in enumerate(done):
        ch.send("line", ext_ref=ref, posted_on=r["on"], text=r["text"], amount_minor=r["amount_minor"],
                status_hint="settled", ordinal=i, raw="")
    if done and not cards.get(last4):
        owed = -sum(r["amount_minor"] for r in done)
        if reading.outstanding and axis_card.agrees(reading.outstanding, owed):
            ch.send("balance", ext_ref=ref, as_of=today.isoformat(), amount_minor=-owed)
        elif reading.outstanding:
            warnings.append(f"Axis card ••{last4}: Axis shows about ₹{reading.outstanding} owed, and these payments add up to "
                            f"{axis_card.rupees(owed)}. Correct its opening balance in Accounts.")
        else:
            warnings.append(f"Axis card ••{last4}: Total Outstanding was not seen, so check what is owed in Accounts.")
    waiting = len(rows) - len(done)
    if waiting:
        ch.send("progress", stage="card", msg=f"{waiting} payment(s) still in process at Axis: the next fetch adds them.")
    return {"counts": {"card": len(done)}, "warnings": warnings}


def main() -> int:
    ch = Channel.open()

    def on_term(signum, frame):
        raise Cancelled("cancelled")

    signal.signal(signal.SIGTERM, on_term)
    folder = None

    def clean():
        if folder:
            shutil.rmtree(folder, ignore_errors=True)

    def last(t, **fields):
        # The server kills this process when it has the last message, so the
        # pictures go first.
        clean()
        ch.send(t, **fields)

    try:
        hello = ch.read(30) or {}
        join_desktop()
        for tool in ("grim", "hyprctl", "tesseract"):
            if not shutil.which(tool):
                raise Stop(f"{tool} is not installed on the Pennywise PC, so the card cannot be read.")
        from pwread import axiscard

        folder = private_folder()
        ch.send("progress", stage="card", msg=START)
        if not card_is_open():
            open_axis()
            notify(START)
        reading = Reading(axiscard.join, axiscard.most)
        watch(ch, reading, card_capture.Capture(folder), axiscard.read_picture)
        out = send(ch, reading, hello, date.today())
        notify(f"All {reading.count} card payments were read. You can log out of Axis.")
        last("end", ok=True, **out)
        return 0
    except Cancelled:
        last("error", code="cancelled", msg="The card was skipped.")
        return 130
    except Stop as e:
        notify(str(e))
        last("error", code="fetch", msg=str(e))
        return 1
    except Exception as e:  # noqa: BLE001 - never a trace with page text
        last("error", code="internal", msg=f"The card step stopped: {type(e).__name__}")
        return 1
    finally:
        clean()
        sys.stderr.flush()


if __name__ == "__main__":
    code = main()
    os._exit(code)
