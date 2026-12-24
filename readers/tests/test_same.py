"""Which lines of a second photo are on the bill already. Every text here is made up."""
from pwread import same


def test_only_whole_yes_answers_count(monkeypatch):
    said = {}
    reply = {"lines": [{"line": 1, "same": True}, {"line": 2, "same": "true"}, {"line": 9, "same": True}, {"line": 3, "same": False}, "x"]}
    monkeypatch.setattr(same.llm, "generate_json", lambda m, ask, **k: said.update(ask=ask, **k) or reply)
    bill = [{"name": "demo toned milk", "amount": 64.0}, {"name": "demo rice", "amount": 90.0}]
    photo = [{"name": "demo tnd milk", "amount": 64.0}, {"name": "demo milk 2", "amount": 64.0}, {"name": "x", "amount": 64.0}]
    assert same.ask(bill, photo, "m") == [0]
    assert "demo rice" not in said["ask"] and "demo tnd milk" in said["ask"] and said["kind"] == "same"
    monkeypatch.setattr(same.llm, "generate_json", lambda *a, **k: {})
    assert same.ask(bill, photo, "m") == []
