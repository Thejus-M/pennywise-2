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
