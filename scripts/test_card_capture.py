"""The card capture with made-up windows and pictures."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools" / "import"))

import card_capture as cc  # noqa: E402


def win(title, address="0x1"):
    return {"address": address, "title": title, "at": [0, 0], "size": [10, 10]}


CARD = win("Axis Bank | Credit Card - Browser")


def run(tmp_path, windows, pictures):
    """`windows`: what is in front at each look (two looks for one picture)."""
    c = cc.Capture(tmp_path, window=lambda: windows.pop(0), shoot=lambda w: pictures.pop(0))
    while windows:
        c.once()
    return c


def test_only_the_card_page_is_taken(tmp_path):
    login, other = win("Axis Bank Internet Banking - Browser"), win("Mail - Browser")
    c = run(tmp_path, [login, other, None, CARD, CARD], [b"a"])
    assert [f.read_bytes() for f in c.files] == [b"a"]
    assert c.titles == {login["title"]}
    assert c.files[0].stat().st_mode & 0o077 == 0


def test_a_picture_is_dropped_when_the_window_changed_meanwhile(tmp_path):
    assert run(tmp_path, [CARD, win("Mail")], [b"a"]).files == []


def test_the_same_picture_is_kept_once(tmp_path):
    c = run(tmp_path, [CARD] * 6, [b"a", b"a", b"b"])
    assert [f.read_bytes() for f in c.files] == [b"a", b"b"]
