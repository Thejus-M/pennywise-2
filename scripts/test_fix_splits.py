"""The split check, with made-up people and amounts.

    uv run --no-project --with pytest pytest -q scripts/test_fix_splits.py
"""

import importlib.util
from pathlib import Path

spec = importlib.util.spec_from_file_location("fix", Path(__file__).with_name("fix-splits.py"))
fix = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fix)

DETAIL = {"people": ["Asha"], "items": [{"line": 1, "people": ["Asha"]}]}


def want(**k):
    return {"shares": {"Asha": 5000}, "paid_back": set(), "detail": DETAIL, **k}


def split(amount=5000, detail=None, settled=None):
    return {"shares": [{"name": "asha", "amount_minor": amount, "settled_at": settled}], "detail": detail}


def test_groups():
    bill = {"details": {"assign": [{"line": 0}]}}
    assert fix.judge(want(), None, {})[0] == "unsplit"
    assert fix.judge(want(), split(), {})[0] == "items"
    assert fix.judge(want(detail=None), split(), {})[0] == "ok"
    assert fix.judge(want(), split(detail=DETAIL), {})[0] == "ok"
    assert fix.judge(want(), split(detail={"by_bill": "b"}), bill)[0] == "ok"
    assert fix.judge(want(), split(detail={"by_bill": "b"}), {})[0] == "items"


def test_a_difference_is_told():
    group, why = fix.judge(want(), split(amount=4900), {})
    assert group == "differ" and "50.00" in why and "49.00" in why
    assert fix.judge(want(paid_back={"Asha"}), split(), {})[0] == "differ"
    assert fix.judge(want(paid_back={"Asha"}), split(settled="2026-01-01"), {})[0] == "items"


def test_lines_are_counted_again_from_one():
    text = '{"people": ["A"], "clubs": [{"id": "c1", "lines": [2, 5]}], "items": [{"line": "c1", "people": ["A"]}, {"line": 7, "people": ["You"]}]}'
    d = fix.common.split_detail(text, [2, 5, 7])
    assert d["clubs"][0]["lines"] == [1, 2]
    assert [i["line"] for i in d["items"]] == ["c1", 3]
    assert fix.common.split_detail("{}", [1]) is None
    assert fix.common.split_detail(None, []) is None
