"""Bills whose prices already hold the discount, and totals far below the MRP. Made-up bills."""
from types import SimpleNamespace

from pwread import parse
from pwread.validate import NO_TOTAL

TEXT = """DEMO HYPERMARKET
Rice 5kg MRP 700.00 300.00
Soap MRP 100.00 50.00
Grand Total 350.00
You have saved 450.00
Cash Tendered 2000.00
Change 1650.00
"""


def build(text, **data):
    data = {"items": [{"description": "Rice 5kg", "amount": 300, "original": 700},
                      {"description": "Soap", "amount": 50, "original": 100}],
            "item_total": 350, "total": 350, "tax_mode": "inclusive", **data}
    page = SimpleNamespace(rotation=0)
    p = parse._build_llm_parse(page, "vision", "m", text, data, None)
    parse.check_parts(p)
    parse.add_warnings(p)
    return p


def test_a_total_far_below_the_mrp_is_the_total():
    p = build(TEXT, discount=450)
    assert (p.total, p.discount or 0, p.saved, p.parts_ok) == (350, 0, 450, True)
    assert not [w for w in p.warnings if "total" in w or "parts" in w]


def test_the_item_total_before_the_discount():
    p = build(TEXT, item_total=800, discount=450)
    assert (p.subtotal, p.discount or 0, p.saved, p.parts_ok) == (350, 0, 450, True)


def test_a_real_discount_still_counts():
    p = build("Item Total 350.00\nBill Discount 50.00\nGrand Total 300.00", discount=50, total=300)
    assert (p.total, p.discount, p.saved, p.parts_ok) == (300, 50, None, True)


def test_a_scale_error_still_fails():
    p = build("Rice 300.00\nSoap 50.00\nGrand Total 350.00", items=[{"description": "Rice", "amount": 3.5}],
              item_total=3.5, total=3.5)
    assert any("much larger amount (350.00)" in w for w in p.warnings) and NO_TOTAL not in p.warnings


def test_no_total_is_said_once():
    p = build("", total=None)
    assert p.warnings.count(NO_TOTAL) == 1


def test_lines_that_are_not_about_the_payment():
    assert parse._anchor_in_text(TEXT) == 350
    assert parse._anchor_in_text("Paid 80.00\nWallet balance 9000.00\nOrder no: 1234.56") == 80


def test_an_mrp_for_one_piece_counts_for_the_line():
    of = parse._original_of_line
    assert of({"original": 60, "amount": 150, "qty": 3, "rate": 50}, None) == 180
    assert of({"original": 180, "amount": 150, "qty": 3, "rate": None}, "Demo App") == 180
    assert of({"original": 60, "amount": 150, "qty": 3, "rate": None}, "Demo App") == 180
    assert of({"original": 99, "amount": 66, "qty": 0.66, "rate": 100}, None) == 99
