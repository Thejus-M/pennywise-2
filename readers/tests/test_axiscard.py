"""The Axis card reader on made-up pages (make_card_pages.py draws them)."""
import shutil
from pathlib import Path

import pytest

from pwread import axiscard as ac

if not shutil.which("tesseract"):
    pytest.skip("tesseract is not installed", allow_module_level=True)

PAGES = Path(__file__).parent / "fixtures" / "axiscard"


def short(got):
    return sorted((r["day"], r["month"], r["ref"], r["amount_minor"], r["pending"]) for r in got["rows"])


def test_every_payment_once_over_pictures_that_overlap():
    got = ac.read_folder(PAGES / "unbilled")
    assert short(got) == sorted([
        (17, 12, "1900000001", -1_250_41, True), (13, 12, "13000000002", 14_41, False),
        (12, 12, "13000000003", -447_20, False), (12, 12, "13000000004", -447_20, False),
        (9, 12, "13000000005", -77_111_00, False), (8, 12, "", -500_00, False),
        (7, 12, "13000000006", -1_02_345_67, False), (6, 12, "13000000007", 9_000_00, False),
        (5, 12, "13000000008", -38_90, False), (1, 12, "13000000009", -200_00, False)])
    assert got["count"] == 10 and got["unbilled"] and got["last4"] == "1234" and got["unsure"] == []
    assert got["outstanding"] == "12.35K"
    names = {r["ref"]: r["text"] for r in got["rows"]}
    assert names["13000000003"] == "TEA HOUSE,CITY"
    assert names["13000000005"] == "A VERY LONG SHOP NAME THAT DOES NOT FIT ON ONE LINE"


def test_rows_not_scrolled_to_leave_the_count_short():
    got = ac.read_folder(PAGES / "missing")
    assert 0 < len(got["rows"]) < got["count"] == 10


def test_a_past_statement_gives_its_dates():
    got = ac.read_folder(PAGES / "past")
    assert len(got["rows"]) == got["count"] == 4 and not got["unbilled"]
    assert (2026, 1, 10) in got["dates"] and (2025, 12, 11) in got["dates"]


def test_equal_rows_in_one_picture_are_two_payments_and_a_changed_amount_is_unsure():
    fee = ac.Row(8, 12, "FEE", "", -100, False)
    rows, unsure = ac.join([[fee, fee], [fee]])
    assert rows == [fee, fee] and unsure == []
    a, b = (ac.Row(8, 12, "SHOP", "12345", n, False) for n in (-100, -700))
    assert ac.join([[a], [b]])[1] == ["12345"]
