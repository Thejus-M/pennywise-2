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
    assert fetch.card_balance(card) == 125050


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
