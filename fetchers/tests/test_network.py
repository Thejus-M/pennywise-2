"""The card network, from made-up card names and numbers."""

import pytest
from pwfetch.network import card_network


@pytest.mark.parametrize(("name", "number", "want"), [
    ("RUPAY TEST UPI", "", "rupay"),
    ("MASTERCARD TEST", "", "mastercard"),
    ("Test Shop ICICI Bank VISA", "", "visa"),
    ("AMERICANEXPRESS", "", "amex"),
    ("Test Card", "4111 **** **** 1234", "visa"),
    ("Test Card", "5111 **** **** 1234", "mastercard"),
    ("Test Card", "6011 **** **** 1234", "rupay"),
    ("RuPay", "4111 **** **** 1234", "rupay"),  # the printed name wins
    ("Test Card", "1111 **** **** 1234", ""),
    ("Test Card", "XXXX XXXX XXXX 4123", ""),
    ("Visa or RuPay", "4111 **** **** 1234", ""),  # unclear: no mark
    ("Advisable", "", ""),
    (None, None, ""),
])
def test_network(name, number, want):
    assert card_network(name, number) == want


def _account(sent):
    return next(m for t, m in sent if t == "account")


class _Ch:
    def __init__(self):
        self.sent = []

    def send(self, t, **m):
        self.sent.append((t, m))

    def poll(self):
        pass


def test_icici_sends_the_network(monkeypatch):
    from pwfetch.banks.icici import fetch
    monkeypatch.setattr(fetch.reader, "_text", lambda page: "Test Card RuPay -1234 ₹ 0 Min amount due ₹0")
    monkeypatch.setattr(fetch.reader, "load_all_transactions", lambda page, **k: ([], True))
    monkeypatch.setattr(fetch.reader, "bill_breakdown", lambda page: {})
    ch = _Ch()
    fetch._read_one(ch, None, "2026-12-01", set())
    assert _account(ch.sent)["network"] == "rupay"


def test_hdfc_sends_the_network(monkeypatch):
    from pwfetch.banks.hdfc import fetch
    for mod, names in ((fetch.navigate, ("open_creditcard_tile", "open_overview_tab", "open_unbilled_tab",
                                         "open_settled_tab")),
                       (fetch.popups, ("ensure_logged_in_still",)), (fetch.probe, ("snap",))):
        for n in names:
            monkeypatch.setattr(mod, n, lambda *a, **k: None)
    monkeypatch.setattr(fetch.fetch_creditcard, "fetch_creditcard_overview", lambda *a, **k: {})
    monkeypatch.setattr(fetch.fetch_creditcard, "fetch_creditcard_rows", lambda *a, **k: [])
    monkeypatch.setattr(fetch.history, "card_months", lambda *a, **k: ([], True))
    ch = _Ch()
    fetch._card(ch, None, {"name": "MASTERCARD TEST", "last4": "1234"}, 0, 1, "2026-12-01")
    assert _account(ch.sent)["network"] == "mastercard"
