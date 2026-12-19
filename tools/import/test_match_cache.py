"""The saved matches: a second run does not ask the server again (made-up payments)."""
import common


class FakeApi:
    base = "http://127.0.0.1:1"

    def __init__(self):
        self.asked = 0

    def call(self, method, path, body=None, **kw):
        self.asked += 1
        if body["amount_minor"] == 999:
            return {"matches": []}  # a payment Pennywise does not have yet
        return {"matches": [{"id": "p" + str(body["amount_minor"]), "date": body["date"], "text": "X"}]}


ROWS = [
    {"id": "o1", "account_type": "checking", "last4": "1234", "date": "2026-12-01", "amount_paise": 100, "merchant": "A"},
    {"id": "o2", "account_type": "checking", "last4": "1234", "date": "2026-12-02", "amount_paise": 999, "merchant": "B"},
]


def test_second_run_uses_saved_matches_but_asks_again_for_missing(tmp_path, monkeypatch):
    monkeypatch.setenv("PW_IMPORT_STATE", str(tmp_path))
    monkeypatch.setattr(common, "sleep", lambda *_: None)
    api = FakeApi()
    found, missing, _ = common.match_all(api, "HDFC", ROWS)
    assert api.asked == 2 and list(found) == ["o1"] and missing == ["o2"]
    found, missing, _ = common.match_all(api, "HDFC", ROWS)
    assert api.asked == 3, "only the missing payment is asked again"
    assert list(found) == ["o1"]
    common.match_all(api, "HDFC", ROWS, fresh=True)
    assert api.asked == 5
