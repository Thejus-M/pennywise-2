"""ICICI: the card page readers on a synthetic page, the row rules, and the
QR login against a fake ICICI site whose canvas draws new codes (every
request is routed to a test page; nothing reaches the network)."""
from __future__ import annotations

import base64
from datetime import date

import pytest
from conftest import fixture_html

from pwfetch.banks.icici import config, fetch, login, reader
from pwfetch.qr import QrSender


def test_card_figures_from_the_page_text():
    text = " ".join(fixture_html("icici", "card.html").split())
    import re
    text = re.sub(r"<[^>]+>", " ", text)
    card = reader.card_details(" ".join(text.split()))
    assert card["last4"] == "1234"
    assert card["cardName"] == "Test Card RuPay"
    assert card["totalDue"] == "₹1,000"
    assert card["availableLimit"] == "₹48,749.50"
    assert card["totalLimit"] == "₹50,000"
    assert card["spentThisCycle"] == "+₹250.50"
    assert card["dueText"] == "Due on 30 Nov 2026"
    assert fetch.card_balance(card) == (125050, False)  # 50,000 less 48,749.50
    assert fetch.card_balance({"totalLimit": "₹50,000", "availableLimit": "₹50,040"}) == (-4000, False)
    assert fetch.card_balance({"totalDue": "₹1,000", "spentThisCycle": "+₹250.50"}) == (125050, True)
    assert fetch.card_balance({}) == (None, True)


def test_money():
    assert fetch.money("₹1,234.50") == 1234.5
    assert fetch.money("-₹40") == -40.0
    assert fetch.money("") is None


def test_years_for_dates_without_one():
    got = reader.assign_years(["7 Jan", "28 Dec", "3 Dec"], today=date(2027, 1, 10))
    assert got == [date(2027, 1, 7), date(2026, 12, 28), date(2026, 12, 3)]


def test_a_repeated_list_counts_once_and_true_twins_stay():
    a = {"date_text": "7 Nov", "amount": 10.0, "direction": "debit", "merchant": "A SHOP"}
    b = {"date_text": "5 Nov", "amount": 5.0, "direction": "debit", "merchant": "B"}
    assert len(reader.dedupe_passes([a, b, a, b])) == 2
    assert len(reader.dedupe_passes([a, dict(a), b])) == 3


def test_card_lines_drop_pending_and_old_rows_and_sign_by_direction():
    txns = [
        {"date": "2026-11-07", "merchant": "X", "amount": 2.0, "direction": "debit", "status": "Unbilled", "sign_certain": True},
        {"date": "2026-11-01", "merchant": "P", "amount": 1.0, "direction": "debit", "status": "Pending", "sign_certain": True},
        {"date": "2026-10-28", "merchant": "Pay", "amount": 5.0, "direction": "credit", "status": "Received", "sign_certain": False},
    ]
    lines, warnings = fetch.card_lines(txns, None)
    assert [(ln["date"], ln["amount"]) for ln in lines] == [("2026-10-28", 5.0), ("2026-11-07", -2.0)]
    assert warnings
    lines, _ = fetch.card_lines(txns, "2026-11-01")
    assert [ln["date"] for ln in lines] == ["2026-11-07"]


def test_rows_on_the_card_page(page, monkeypatch):
    monkeypatch.setattr(reader, "_today", lambda: date(2026, 11, 20))
    page.set_content(fixture_html("icici", "card.html"))
    rows = reader.read_transactions(page)
    got = [(r["date"], r["merchant"], r["amount"], r["direction"], r["status"]) for r in rows]
    assert got == [
        ("2026-11-07", "TEST GROCER", 200.0, "debit", "Unbilled"),
        ("2026-11-05", "TEST FUEL", 100.5, "debit", "Unbilled"),
        ("2026-11-03", "TEST REFUND", 50.0, "credit", "Unbilled"),
        ("2026-11-01", "TEST PENDING SHOP", 75.0, "debit", "Pending"),
        ("2026-10-28", "BBPS Payment received", 500.0, "credit", "Received"),
    ]


def _fake_icici(page, colours: list[str]) -> None:
    """A fake ICICI login: a QR tab whose canvas draws one code per colour,
    1.5 s apart, then a dashboard."""
    login_page = f"""<html><body>
      <button class="tab-btn" data-tts="User ID">User ID</button>
      <button class="tab-btn" data-tts="QR code" onclick="start()">QR code</button>
      <canvas id="c" width="64" height="64" style="display:none"></canvas>
      <script>
        const colours = {colours!r};
        function draw(c) {{ const x = document.getElementById('c').getContext('2d');
          x.fillStyle = '#fff'; x.fillRect(0, 0, 64, 64); x.fillStyle = c; x.fillRect(8, 8, 24, 24); }}
        function start() {{
          document.getElementById('c').style.display = 'block';
          colours.forEach((c, i) => setTimeout(() => draw(c), i * 2500));
          setTimeout(() => {{ location.href = '/dashboard'; }}, colours.length * 2500);
        }}
      </script></body></html>"""
    dashboard = "<html><body><a>Logout</a><p>Dashboard</p></body></html>"

    def handle(route):
        body = dashboard if route.request.url.endswith("/dashboard") else login_page
        route.fulfill(status=200, content_type="text/html", body=body)

    page.route("https://retailnetbanking.icici.bank.in/**", handle)


def test_qr_login_sends_each_canvas_code(page, tmp_path, monkeypatch):
    config.configure(tmp_path)
    monkeypatch.setattr(reader, "_QR_POLL_S", 0.5)
    _fake_icici(page, ["#000", "#333"])
    sent, ticks = [], []
    qr = QrSender(lambda t, **f: sent.append(f), ttl_s=config.QR_TTL_S)
    login.qr_login(page, qr, lambda: ticks.append(1), lambda s, m: None)
    pngs = [base64.b64decode(f["png_b64"]) for f in sent]
    assert len(pngs) == 2 and pngs[0] != pngs[1], "one message per code, none repeated"
    assert all(p.startswith(b"\x89PNG") for p in pngs)
    assert ticks, "stdin is read while the code is up"
    assert login.is_logged_in(page)


def test_cancel_during_the_wait(page, tmp_path):
    config.configure(tmp_path)
    _fake_icici(page, ["#000", "#000", "#000"])

    class Stop(Exception):
        pass

    def tick():
        raise Stop()

    with pytest.raises(Stop):
        login.qr_login(page, QrSender(lambda *a, **k: None, 30), tick, lambda s, m: None)


# ---------------------------------------------------------------- past statements
# Made-up statement: same layout as ICICI's CSV, no real data.

_STMT = """Customer Name,TEST USER
Card Number,XXXX XXXX XXXX 0000
,
Date,Sr.No.,Transaction Details,Reward Point Header,Intl.Amount,Amount(in Rs),BillingAmountSign
,0000XXXXXXXX0000,,,,,
05/01/2025,11111111,DEMO CAFE KOCHI IN,2,,"1,250.00",
07/01/2025,22222222,PAYMENT RECEIVED THANK YOU,0,,"3,000.00",CR
bad line
"""


def test_statement_csv_rows():
    from pwfetch.banks.icici import statements

    rows = statements.parse_csv(_STMT)
    assert [(r["date"], r["text"], r["amount"]) for r in rows] == [
        ("2025-01-05", "DEMO CAFE KOCHI IN", -1250.0),
        ("2025-01-07", "PAYMENT RECEIVED THANK YOU", 3000.0),
    ]


def test_overlapping_statements_keep_one_row_each():
    from pwfetch.banks.icici import statements

    a = statements.parse_csv(_STMT)
    rows = statements.merge([a, a[:1]])
    assert len(rows) == 2 and rows[0]["date"] <= rows[1]["date"]


def test_statements_only_on_a_full_read():
    from pwfetch.banks.icici.fetch import needs_statements

    assert needs_statements(None)
    assert not needs_statements("2026-12-10")


def test_only_days_before_the_saved_ones_are_sent():
    from pwfetch.banks.icici.fetch import before_saved

    rows = [{"date": "2025-01-05"}, {"date": "2025-03-01"}, {"date": "2025-06-01"}]
    assert [r["date"] for r in before_saved(rows, "2025-06-01", "2025-03-01")] == ["2025-01-05"]
    assert len(before_saved(rows, None, None)) == 3


def test_the_bill_the_page_asks_for():
    card = {"dueText": "Due on 30 Nov 2026", "totalDue": "₹1,000", "minimumDue": "₹100"}
    assert fetch.card_bill(card) == {"due_on": "2026-11-30", "statement_minor": 100000, "min_due_minor": 10000}
    # Nothing to pay: no bill is made up.
    assert fetch.card_bill({"totalDue": "₹0"}) == {"due_on": None, "statement_minor": None, "min_due_minor": None}


def test_the_newest_statement_tells_when_the_bill_closes():
    from pwfetch.banks.icici import statements
    today = date(2026, 12, 24)
    for periods in ([("3-9-2026-2-10-2026", "a"), ("3-10-2026-2-11-2026", "b")],
                    [("1", "03/09/2026 - 02/10/2026"), ("2", "03/10/2026 - 02/11/2026")],
                    [("1", "3 Oct 2026 to 2 Nov 2026")]):
        assert statements.last_bill_day(periods, today) == "2026-11-02", periods
    # One date alone can be the first day; a day to come is no past bill.
    assert statements.last_bill_day([("x", "02/11/2026")], today) is None
    assert statements.last_bill_day([("x", "Oct 2026"), ("y", "3-12-2026-2-1-2027")], today) is None
