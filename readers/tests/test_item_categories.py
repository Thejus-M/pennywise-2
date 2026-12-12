"""Items carry their own category, or the bill's."""
from types import SimpleNamespace
import dataclasses

from pwread import run


@dataclasses.dataclass
class P:
    merchant: str = "Shop"
    items: list = dataclasses.field(default_factory=list)
    category: dict | None = None
    item_categories: list = dataclasses.field(default_factory=list)


def test_items_take_their_pick_or_the_bills():
    p = P(items=[{"description": "Rice", "amount": 10}, {"description": "Soap", "amount": 5}],
          category={"category": "Groceries", "subcategory": "Staples"},
          item_categories=[{"line": 2, "category": "Personal Care", "subcategory": "Bath"}])
    out = run.bill_json(p)
    assert out["items"][0]["category"] == {"category": "Groceries", "subcategory": "Staples", "from": "bill"}
    assert out["items"][1]["category"]["category"] == "Personal Care"
    assert out["items"][1]["category"]["from"] == "item"
