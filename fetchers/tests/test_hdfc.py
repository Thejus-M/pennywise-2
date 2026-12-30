"""HDFC: the row parsers, the page readers on synthetic pages, and the QR
login against a fake HDFC site (every request is routed to a test page;
nothing reaches the network)."""
from __future__ import annotations

import base64
import json

import pytest
from conftest import fixture_html, make_png

from pwfetch.banks.hdfc import fetch, fetch_creditcard, fetch_savings, login, navigate
from pwfetch.banks.hdfc.parse_rows import normalize_row, parse_amount, parse_balance, parse_date
from pwfetch.qr import QrSender


# ------------------------------------------------------------------ parsers

def test_dates_hdfc_prints():
    assert parse_date("05 Sept 2026") == "2026-09-05"
    assert parse_date("05 Sep 2026") == "2026-09-05"
    assert parse_date("05/09/2026") == "2026-09-05"
    with pytest.raises(ValueError):
        parse_date("yesterday")


def test_amount_signs():
    assert parse_amount("₹1,234.50", "Debit") == -1234.5
    assert parse_amount("₹1,234.50", "Credit") == 1234.5
    assert parse_amount("₹10.00", "", "NEFT CR-TEST-SALARY") == 10.0
    assert parse_amount("₹10.00", "", "IMPS DR-TEST") == -10.0
    assert parse_amount("₹10.00", "", "DR TEST CLINIC") == -10.0, "no channel prefix: a spend"
    assert parse_amount("+10.00") == 10.0


def test_balances():
    assert parse_balance("Closing balance ₹1,750.50") == 1750.5
    assert parse_balance("- ₹40.00") == -40.0
    assert parse_balance("") is None


def test_a_card_payment_is_money_in_whatever_the_icon():
    row = normalize_row(date_text="02 Oct 2026", description_text="CREDIT CARD PAYMENT", amount_text="₹500.00",
                        dr_cr_text="debit icon", account_type="credit", last4="9001")
    assert row["amount"] == 500.0


def test_balance_from_rows_works_back_from_an_older_row():
    rows = [{"amount_text": "₹100.00", "dr_cr_text": "Debit", "closing_balance_text": ""},
            {"amount_text": "₹50.00", "dr_cr_text": "Credit", "closing_balance_text": "₹1,000.00"}]
    assert fetch_savings.balance_from_rows(rows) == 900.0
    assert fetch_savings.balance_from_rows([{"amount_text": "₹1.00", "dr_cr_text": ""}]) is None


def test_rows_go_oldest_first_and_a_bad_row_stops_the_fetch():
    raws = [{"date_text": "05 Sept 2026", "description_text": "B", "amount_text": "₹2.00", "dr_cr_text": "Debit"},
            {"date_text": "01 Sept 2026", "description_text": "A", "amount_text": "₹1.00", "dr_cr_text": "Credit"}]
    rows = fetch._rows(raws, "checking", "1234")
    assert [(r["date"], r["amount"]) for r in rows] == [("2026-09-01", 1.0), ("2026-09-05", -2.0)]
    with pytest.raises(fetch.FetchError):
        fetch._rows([{"date_text": "soon", "description_text": "X", "amount_text": "₹1.00"}], "checking", "1234")


# ------------------------------------------------------------------ pages

def test_savings_page(page):
    page.set_content(fixture_html("hdfc", "savings.html"))
    assert fetch_savings.fetch_savings_last4(page) == "1234"
    assert fetch_savings.fetch_savings_balance(page) == 1750.5
    raws = fetch_savings.fetch_savings_rows(page, last4="1234")
    rows = fetch._rows(raws, "checking", "1234")
    assert [(r["date"], r["merchant"], r["amount"], r["balance"]) for r in rows] == [
        ("2026-09-01", "INTEREST PAID", 0.5, 1000.5),
        ("2026-09-03", "NEFT CR-TEST EMPLOYER-SALARY", 1000.0, 2000.5),
        ("2026-09-05", "UPI-TEST SHOP-ONE", -250.0, 1750.5),
    ]
    # The window: a page reaching a day before `from` stops the read.
    assert len(fetch_savings.fetch_savings_rows(page, last4="1234", cutoff_date="2026-09-03")) == 2


def test_card_list_and_settled_rows(page):
    page.set_content(fixture_html("hdfc", "card_list.html"))
    assert navigate.list_creditcard_tiles(page) == [
        {"name": "TEST CARD ONE", "last4": "9001"}, {"name": "TEST CARD TWO", "last4": "9002"}]
    page.set_content(fixture_html("hdfc", "card_settled.html"))
    rows = fetch._rows(fetch_creditcard.fetch_creditcard_rows(page, last4="9001"), "credit", "9001")
    assert [(r["date"], r["merchant"], r["amount"]) for r in rows] == [
        ("2026-10-02", "CREDIT CARD PAYMENT", 500.0),
        ("2026-10-05", "TEST REFUND", 40.0),
        ("2026-10-07", "Upi-Test Cafe", -120.0),
    ]


def test_card_overview(page, tmp_path):
    fetch.config.configure(tmp_path)
    page.set_content(fixture_html("hdfc", "card_overview.html"))
    o = fetch_creditcard.fetch_creditcard_overview(page)
    assert parse_balance(o["total_outstanding"]) == 580.0
    assert parse_balance(o["unbilled_amount"]) == 80.0
    assert parse_balance(o["available_limit"]) == 9420.0
    assert parse_balance(o["credit_limit_total"]) == 10000.0
    assert parse_balance(o["unbilled_credits"]) == -40.0
    assert o["payment_status"] == "Fully Paid"


# ------------------------------------------------------------------ QR login

def _fake_hdfc(page, codes: list[bytes]) -> None:
    """A fake HDFC login: a QR tile, then the codes one after another, then
    the dashboard. Served for now.hdfc.bank.in only."""
    urls = json.dumps(["data:image/png;base64," + base64.b64encode(c).decode() for c in codes])
    login_page = f"""<html><body>
      <div class="desktop-only"><div class="qr-container" role="button" onclick="start()">Login with QR</div></div>
      <img id="qrImage" style="display:none">
      <script>
        const codes = {urls};
        function start() {{
          const img = document.getElementById('qrImage');
          img.style.display = 'block';
          codes.forEach((c, i) => setTimeout(() => {{ img.src = c; }}, i * 1500));
          setTimeout(() => {{ location.href = '/retail-app/dashboard'; }}, codes.length * 1500);
        }}
      </script></body></html>"""
    dashboard = '<html><body><button id="bb-menu-header-cards-button">Cards</button></body></html>'

    def handle(route):
        body = dashboard if "/retail-app/" in route.request.url else login_page
        route.fulfill(status=200, content_type="text/html", body=body)

    page.route("https://now.hdfc.bank.in/**", handle)


def test_qr_login_sends_each_code_then_reaches_the_dashboard(page, tmp_path):
    fetch.config.configure(tmp_path)
    codes = [make_png(1), make_png(2)]
    _fake_hdfc(page, codes)
    sent, ticks, statuses = [], [], []
    qr = QrSender(lambda t, **f: sent.append((t, f)), ttl_s=login.FIRST_QR_TTL_S)
    login.qr_login(page, qr, lambda: ticks.append(1), lambda s, m: statuses.append(m))
    pngs = [base64.b64decode(f["png_b64"]) for t, f in sent if t == "qr"]
    assert pngs == codes, "each code once, in order, as the bank drew it"
    assert all(f["expires_at"].endswith("Z") for _, f in sent)
    assert len(ticks) >= 2, "stdin is read while the code is up (Cancel works)"
    assert "Scan the QR code with the HDFC app." in statuses
    assert page.locator(login.DASHBOARD_READY).count() == 1


def test_cancel_during_the_qr_wait_stops_at_once(page, tmp_path):
    fetch.config.configure(tmp_path)
    _fake_hdfc(page, [make_png(1)] * 1 + [make_png(1)])

    class Cancelled(Exception):
        pass

    def tick():
        raise Cancelled()

    with pytest.raises(Cancelled):
        login.qr_login(page, QrSender(lambda *a, **k: None, 60), tick, lambda s, m: None)


def test_another_login_popup_is_proceeded_not_cancelled():
    from pwfetch.banks.hdfc import popups

    clicked = []

    class Button:
        def count(self): return 1
        @property
        def first(self): return self
        def evaluate(self, js): clicked.append(js)

    class Dialog:
        def count(self): return 1
        @property
        def first(self): return self
        def is_visible(self): return True
        def get_by_role(self, role, name=None):
            assert role == "button" and name.search("Proceed Here") and not name.search("Cancel")
            return Button()

    class Page:
        def locator(self, sel): return Dialog()
        def wait_for_timeout(self, ms): pass

    assert popups.proceed_other_login(Page()) is True
    assert clicked


def test_session_expiry_popup_gets_stay_logged_in_not_logout():
    import threading

    import pytest

    from pwfetch.banks.hdfc import popups

    html = """<body><div role="dialog" aria-modal="true"><h2>Your session is expiring in ...</h2>
    <button onclick="window.hitLogout=1">Logout</button>
    <button onclick="window.hitStay=1">Stay Logged In</button></div></body>"""
    out: dict = {}

    def run():  # its own thread: another test may leave an asyncio loop running here
        from playwright.sync_api import sync_playwright

        try:
            with sync_playwright() as p:
                browser = p.chromium.launch(headless=True, channel="chromium")
                ctx = browser.new_context()
                ctx.add_init_script(popups.KEEPALIVE_JS)
                page = ctx.new_page()
                page.set_content(html)
                page.wait_for_timeout(2500)
                out["stay"] = page.evaluate("window.hitStay")
                out["logout"] = page.evaluate("window.hitLogout")
                browser.close()
        except Exception as exc:  # noqa: BLE001
            out["error"] = exc

    t = threading.Thread(target=run)
    t.start()
    t.join(60)
    if "error" in out:
        pytest.skip(f"chromium is not usable here: {str(out['error'])[:80]}")
    assert out["stay"] == 1
    assert out["logout"] is None


def test_two_cards_in_one_list_section_are_both_read(page):
    page.set_content(fixture_html("hdfc", "card_list_one_section.html"))
    assert navigate.list_creditcard_tiles(page) == [
        {"name": "TEST CARD ONE", "last4": "9001"}, {"name": "TEST CARD TWO", "last4": "9002"}]
    boxes = navigate._card_boxes(page)
    assert boxes[1].locator(navigate.VIEW_SUMMARY_LINK).inner_text() == "View Summary"
    assert "9002" in boxes[1].inner_text()
