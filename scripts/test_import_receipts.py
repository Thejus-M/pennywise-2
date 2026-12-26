"""The receipts import's split logic, with made-up people and amounts.

    uv run --no-project --with pytest pytest -q scripts/test_import_receipts.py
"""

import importlib.util
from pathlib import Path

spec = importlib.util.spec_from_file_location("imp", Path(__file__).with_name("import-receipts.py"))
imp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(imp)

DETAIL = {"people": ["Asha"], "items": [{"line": 1, "people": ["You", "Asha"]}]}
WANT = {"detail": DETAIL, "shares": [{"name": "Asha", "amount_minor": 5000}], "note": "",
        "picks": [{"line": 0, "me": True, "people": ["Asha"]}]}
LINKED = {"link_state": "linked", "txn": {"id": "t1"}, "details": {}}


class Api:
    def __init__(self, split=None):
        self.split, self.sent = split, []

    def call(self, method, path):
        return {"split": self.split}

    def cmd(self, name, args, path=""):
        self.sent.append((name, args))


def split(by="b1", settled=None, name="asha"):
    return {"detail": {"by_bill": by} if by else None, "shares": [{"name": name, "settled_at": settled}]}


def test_lines_count_from_zero_and_a_club_becomes_its_lines():
    detail = {"clubs": [{"id": "c1", "lines": [1, 2]}],
              "items": [{"line": 4, "people": ["You"]}, {"line": "c1", "people": ["Asha", "Ravi"]}]}
    assert imp.picks(detail, [1, 2, 4]) == [
        {"line": 0, "me": False, "people": ["Asha", "Ravi"]},
        {"line": 1, "me": False, "people": ["Asha", "Ravi"]},
        {"line": 2, "me": True, "people": []},
    ]


def test_a_waiting_bill_keeps_the_people():
    api = Api()
    assert imp.put_split(api, "b1", WANT, {"link_state": "none", "details": {}}) == "waiting"
    assert api.sent == [("bill.assign", {"id": "b1", "items": WANT["picks"]})]
    api = Api()
    assert imp.put_split(api, "b1", WANT, {"link_state": "none", "details": {"assign": [1]}}) == "waiting"
    assert api.sent == []


def test_a_linked_bill_gets_the_old_parts():
    for now in (None, split()):
        api = Api(now)
        assert imp.put_split(api, "b1", WANT, LINKED) == "exact"
        assert api.sent == [("split.set", {"txn_id": "t1", "shares": WANT["shares"], "detail": DETAIL})]


def test_a_split_the_user_made_or_settled_stays():
    for now in (split(by=None), split(by="b2"), split(settled="2026-01-01"), split(name="Ravi")):
        api = Api(now)
        assert imp.put_split(api, "b1", WANT, LINKED) == "kept"
        assert api.sent == []


def test_session_cookie_login_does_not_ask_for_a_password(monkeypatch):
    monkeypatch.setenv("PW_SESSION_COOKIE", "pw=abc")
    monkeypatch.setenv("PW_CSRF", "tok")
    monkeypatch.setattr("getpass.getpass", lambda *_: (_ for _ in ()).throw(AssertionError("asked")))
    api = imp.common.Api("http://127.0.0.1:1")
    api.login("admin")
    assert api.csrf == "tok" and api.cookie == "pw=abc"


def test_groups_come_once_and_never_over_a_group_made_here():
    import sqlite3

    c = sqlite3.connect(":memory:")
    c.row_factory = sqlite3.Row
    c.executescript("""CREATE TABLE people_groups (id INTEGER PRIMARY KEY, name TEXT);
        CREATE TABLE people_group_members (group_id INTEGER, person TEXT, position INTEGER);
        INSERT INTO people_groups VALUES (1, 'Flat'), (2, 'Office');
        INSERT INTO people_group_members VALUES (1, 'Ravi', 1), (1, 'Asha', 0), (1, 'You', 2), (2, 'Meera', 0);""")

    class A(Api):
        def call(self, method, path):
            return {"settings": {"split.groups": [{"name": "office", "members": ["Karan"]}]}}

    api, done = A(), {}
    assert imp.bring_groups(c, api, done, False) == 2 and not api.sent
    assert imp.bring_groups(c, api, done, True) == 1
    assert api.sent == [("setting.set", {"key": "split.groups", "value": [
        {"name": "office", "members": ["Karan"]}, {"name": "Flat", "members": ["Asha", "Ravi"]}]})]
    assert imp.bring_groups(c, api, done, True) == 0 and len(api.sent) == 1
    assert imp.bring_groups(sqlite3.connect(":memory:"), api, {}, True) == 0
