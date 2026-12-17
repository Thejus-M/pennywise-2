"""The card step of "Fetch Axis" on the made-up pages (no screen, no browser)."""
import shutil
import sys
from concurrent.futures import Future
from datetime import date
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "import"))

import card_job as cj  # noqa: E402
from pwread import axiscard as ac  # noqa: E402

PAGES = Path(__file__).parent / "fixtures" / "axiscard"
TODAY = date(2026, 12, 17)


class Ch:
    def __init__(self, skip_at=None):
        self.sent, self.polls, self.skip_at = [], 0, skip_at

    def send(self, t, **f):
        self.sent.append((t, f))

    def poll(self):
        self.polls += 1
        if self.polls == self.skip_at:
            raise cj.Cancelled("cancelled")

    def msgs(self):
        return [f["msg"] for t, f in self.sent if t == "progress"]


class Pool:
    def submit(self, fn, *a):
        f = Future()
        f.set_result(fn(*a))
        return f


class Capture:
    def __init__(self, files):
        self.todo, self.files = list(files), []

    def once(self):
        if not self.todo or self.todo[0] is None:
            self.todo[:1] = []
            return False
        self.files.append(self.todo.pop(0))
        return True


def go(files, ch=None, **kw):
    ch, clock = ch or Ch(), [0.0]
    reading = cj.Reading(ac.join, ac.most)
    cj.watch(ch, reading, Capture(files), ac.read_picture, pool=Pool(), tell=lambda m: None, now=lambda: clock[0],
             sleep=lambda s: clock.__setitem__(0, clock[0] + s * 10), **kw)
    return ch, reading


needs_ocr = pytest.mark.skipif(not shutil.which("tesseract"), reason="tesseract is not installed")


@needs_ocr
def test_the_count_goes_up_and_the_step_ends_by_itself():
    u = PAGES / "unbilled"
    ch, reading = go([None, u / "004.png", u / "001.png", u / "002.png", u / "003.png"])
    msgs = ch.msgs()
    assert msgs[0] == cj.START and "open Unbilled" in msgs[1] and " of 10 payments read" in msgs[2]
    out = cj.send(ch, reading, {"cards": {"1234": False}}, TODAY)
    lines = [f for t, f in ch.sent if t == "line"]
    assert len(lines) == 9 and lines[0]["posted_on"] == "2026-12-01" and lines[-1]["posted_on"] == "2026-12-13"
    assert not [1 for t, _ in ch.sent if t == "balance"] and "12.35K" in out["warnings"][0]


@needs_ocr
def test_a_past_statement_in_front_is_left_out():
    u, p = PAGES / "unbilled", PAGES / "past"
    _, reading = go([p / "001.png", u / "001.png", p / "001.png", p / "002.png", u / "001.png", u / "002.png", u / "003.png"])
    assert {r.ref[:4] for r in reading.rows()[0]} == {"", "1300", "1900"}


@needs_ocr
def test_too_few_payments_time_out_and_a_skip_ends_it():
    u = PAGES / "unbilled"
    ch = Ch()
    with pytest.raises(cj.Stop, match="not read in time"):
        go([u / "001.png"], ch)
    assert "Scroll the list again" in ch.msgs()[-1]
    assert all(t == "progress" for t, _ in ch.sent)
    with pytest.raises(cj.Cancelled):
        go([u / "001.png"], Ch(skip_at=4))


def test_what_is_owed_is_sent_once_and_only_when_it_agrees():
    def sent(shown, saved):
        r = cj.Reading(ac.join, ac.most)
        r.count, r.outstanding, r.last4 = 1, shown, ["1234"]
        r.pictures = [[ac.Row(5, 12, "SHOP", "123456", -531_240, False)]]
        ch = Ch()
        w = cj.send(ch, r, {"cards": {"1234": saved}}, TODAY)["warnings"]
        return [f["amount_minor"] for t, f in ch.sent if t == "balance"], len(w)
    assert sent("5.31K", False) == ([-531_240], 0)
    assert sent("9.31K", False) == ([], 1) and sent("", False) == ([], 1)
    assert sent("9.31K", True) == ([], 0)


def test_the_card_must_be_one_axis_lists():
    assert cj.pick(["1234", "1284"], ["1234"], ac.most) == "1234"
    assert cj.pick([], ["1234"], ac.most) == "1234"
    with pytest.raises(cj.Stop):
        cj.pick(["9999", "9999"], ["1234"], ac.most)
    with pytest.raises(cj.Stop):
        cj.pick([], ["1234", "5678"], ac.most)


def test_pictures_of_a_killed_step_are_removed(tmp_path, monkeypatch):
    monkeypatch.setenv("XDG_RUNTIME_DIR", str(tmp_path))
    first = cj.private_folder()
    (first / "a.png").write_bytes(b"x")
    second = cj.private_folder()
    assert [p.name for p in tmp_path.iterdir()] == [second.name] and second.stat().st_mode & 0o777 == 0o700


@pytest.mark.parametrize("end", [cj.Cancelled("x"), cj.Stop("x"), ValueError("x"), None])
def test_the_pictures_are_gone_before_the_last_message(end, tmp_path, monkeypatch):
    """The server kills the helper as soon as it has the last message."""
    seen = []

    class C(Ch):
        def read(self, t):
            return {}

        def send(self, t, **f):
            seen.append((t, [p.name for p in tmp_path.iterdir()]))

    def watch(ch, reading, capture, read):
        (capture.folder / "a.png").write_bytes(b"x")
        if end:
            raise end

    monkeypatch.setenv("XDG_RUNTIME_DIR", str(tmp_path))
    monkeypatch.setattr(cj.Channel, "open", staticmethod(C))
    monkeypatch.setattr(cj, "join_desktop", lambda: None)
    monkeypatch.setattr(cj, "card_is_open", lambda: True)
    monkeypatch.setattr(cj, "notify", lambda m: None)
    monkeypatch.setattr(cj.shutil, "which", lambda t: t)
    monkeypatch.setattr(cj, "watch", watch)
    monkeypatch.setattr(cj, "send", lambda *a: {"counts": {}, "warnings": []})
    before = cj.signal.getsignal(cj.signal.SIGTERM)
    cj.main()
    cj.signal.signal(cj.signal.SIGTERM, before)
    assert seen[-1] == ("error" if end else "end", [])
