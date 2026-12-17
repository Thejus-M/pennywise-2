"""A printed total is never an item."""
from pathlib import Path

import pytest
from pwread import fields, parse


@pytest.mark.parametrize("text", ["Item Total Amount", "SUB-TOTAL: Rs. 120.00", "Grand Total", "Net Amt", "Total Qty 4"])
def test_totals(text):
    assert fields.is_summary_line(text)


@pytest.mark.parametrize("text", ["Colgate Total 120g", "Net bag", "Total Energies oil", "", None, "Milk 500"])
def test_products(text):
    assert not fields.is_summary_line(text)


def test_the_total_goes_and_equal_items_stay():
    tea = {"description": "Tea", "amount": 10}
    total = {"description": "Item Total Amount", "amount": 20}
    assert parse._drop_totals({"items": [tea, tea, total]})["items"] == [tea, tea]
    assert parse._drop_totals({"items": [total]})["items"] == [total]


def test_the_server_knows_the_same_wordings():
    rust = (Path(__file__).parents[2] / "crates/core/src/bill.rs").read_text()
    block = rust.split("const SUMMARY_LINES: &[&str] = &[")[1].split("];")[0]
    assert {w.strip().strip('",') for w in block.strip().splitlines()} == set(fields.SUMMARY_LINES)
