"""The entry point's contract, without a model or a real bill."""

import io
import json
import sys

from pwread import run
from pwread.validate import Parse


def test_bill_json_keeps_only_the_listed_fields():
    p = Parse(merchant="Cafe", total=120.0, raw_text="secret text", llm_json="{}")
    d = run.bill_json(p)
    assert d["merchant"] == "Cafe" and d["total"] == 120.0
    assert "raw_text" not in d and "llm_json" not in d and "meta" not in d


def test_bad_request_is_an_error_line(monkeypatch, capsys):
    monkeypatch.setattr(sys, "stdin", io.StringIO('{"t": "read", "image_b64": "%%%"}\n'))
    assert run.main() == 2
    line = json.loads(capsys.readouterr().out.strip())
    assert line == {"t": "error", "msg": "the request could not be read"}


def test_categories_come_from_the_request():
    from pwread import llm

    run.set_categories([{"name": "Groceries", "type": "expense", "subcategories": ["Dairy"]}])
    assert llm.CATEGORIES == {"Groceries": ["Dairy"]}


def test_printed_date_when_the_photo_has_none():
    p = Parse(date=None, meta={"printed_date": "2026-12-10", "printed_time": "18:05"},
              warnings=["no date: the photo file carries no date or time"])
    run.use_printed(p)
    assert (p.date, p.time, p.warnings) == ("2026-12-10", "18:05", [])


CATS = [{"name": "Groceries", "type": "expense", "subcategories": ["Fruit"]},
        {"name": "Personal Care", "type": "expense", "subcategories": []}]


def test_classify_answers_from_the_names_alone(monkeypatch, capsys):
    from pwread import llm

    def reply(model, prompt, **k):
        assert "Banana" in prompt and "images" not in k
        if "EVERY item" in prompt:
            return {"items": [{"n": 1, "category": "Groceries", "subcategory": "Fruit"},
                              {"n": 2, "category": "Personal Care", "subcategory": ""}]}
        return {"category": "Groceries", "subcategory": "Fruit"}

    monkeypatch.setattr(llm, "generate_json", reply)
    req = {"t": "classify", "merchant": "Demo Mart", "items": ["Banana", "Soap"], "categories": CATS}
    monkeypatch.setattr(sys, "stdin", io.StringIO(json.dumps(req) + "\n"))
    assert run.main() == 0
    last = json.loads(capsys.readouterr().out.strip().splitlines()[-1])
    assert last["t"] == "categories" and last["category"]["category"] == "Groceries"
    assert [i["category"] for i in last["items"]] == ["Groceries", "Personal Care"]


def test_a_call_cut_off_by_a_restart_is_asked_again(monkeypatch):
    from pwread import llm

    replies = [llm._Reply(error="no reply (reset)"), llm._Reply(text='{"category": "Groceries"}')]
    up = iter([False, False, True])
    monkeypatch.setattr(llm, "_call", lambda *a: replies.pop(0))
    monkeypatch.setattr(llm, "available", lambda: next(up))
    monkeypatch.setattr(llm, "thinks", lambda m: False)
    monkeypatch.setattr(llm.time, "sleep", lambda s: None)
    assert llm.generate_json("m", "p", retries=0) == {"category": "Groceries"}
    assert not replies
