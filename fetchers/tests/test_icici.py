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
    assert fetch.card_balance({"totalDue": "₹1,000", "spentThisCycle": "+₹1,250.50"}) == (125050, True)  # "spent" holds the bill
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


def test_a_page_that_overlaps_the_last_one_adds_nothing_twice():
    def r(name, day, amount=10.0):
        return {"date_text": day, "amount": amount, "direction": "debit", "merchant": name}

    def names(rows):
        return [x["merchant"] for x in reader.dedupe_passes(rows)]

    a, b, c, d, e = r("Aa", "2 Jan"), r("Bb", "28 Dec"), r("Cc", "15 Dec"), r("Dd", "14 Dec"), r("Ee", "30 Nov")
    # VIEW MORE appends a page that begins with the last rows of the one before.
    assert names([a, b, c, d, c, d, e]) == ["Aa", "Bb", "Cc", "Dd", "Ee"]
    # The longer page came second: the days stay in order, so the years do too.
    days = [x["date_text"] for x in reader.dedupe_passes([a, b, c, b, c, d, e])]
    assert days == ["2 Jan", "28 Dec", "15 Dec", "14 Dec", "30 Nov"]
    # Two real ones on one day stay two, also in a page that overlaps.
    assert names([a, c, dict(c), d, c, dict(c), d, e]) == ["Aa", "Cc", "Cc", "Dd", "Ee"]
    # The same payment a year before is another one.
    assert names([c, a, dict(c), e]) == ["Cc", "Aa", "Cc", "Ee"]


def test_the_numbers_of_the_bank_decide_what_is_one_payment():
    def r(ref, day="13 Dec", status=""):
        return {"date_text": day, "amount": 10.0, "direction": "debit", "merchant": "Corner Snacks", "status": status, "ref": ref}

    b = {"date_text": "5 Dec", "amount": 5.0, "direction": "debit", "merchant": "B"}
    refs = lambda rows: [x.get("ref", "") for x in reader.dedupe_passes(rows)]
    assert sorted(refs([r("71"), b, r("72"), b])) == ["", "71", "72"]
    assert sorted(refs([r("71"), b, r("71"), b])) == ["", "71"]
    assert sorted(refs([r(""), b, r("71"), b])) == ["", "71"]
    # One number in both places is one payment, also with two days.
    assert len(reader.one_of_each([r("71", "14 Dec", "Unbilled"), r("71", "13 Dec", "Billed")])) == 1
    assert len(reader.one_of_each([r("71", "14 Dec", "Unbilled"), r("72", "13 Dec", "Billed")])) == 2


def test_a_payment_in_the_billed_and_the_unbilled_list_is_one():
    def r(name, status, ref="", amount=10.0):
        return {"date_text": "13 Dec", "amount": amount, "direction": "debit", "merchant": name, "status": status, "ref": ref}

    def got(*rows):
        return [(x["merchant"], x["status"]) for x in reader.one_of_each(list(rows))]

    # The two places word the shop in two ways; the longer name stays.
    assert got(r("Corner Snacks", "Unbilled"), r("Corner Snacks -TOWN", "Billed")) == [("Corner Snacks -TOWN", "Billed")]
    assert got(r("Corner Snacks -TOWN", "Unbilled", "71"), r("Corner Snacks", "Billed", "71")) == [("Corner Snacks -TOWN", "Billed")]
    # Two payments: two numbers, or two rows in one place.
    assert len(got(r("Corner Snacks", "Unbilled", "71"), r("Corner Snacks", "Billed", "72"))) == 2
    assert len(got(r("Corner Snacks", "Unbilled"), r("Corner Snacks", "Unbilled"))) == 2
    # Two in the one list and one in the other: two.
    assert len(got(r("Corner Snacks", "Billed"), r("Corner Snacks", "Billed"), r("Corner Snacks", "Unbilled"))) == 2


def test_the_cycle_line_tells_when_the_last_bill_closed():
    day = date(2026, 12, 14)
    assert reader.last_close("STATEMENTS Billing cycle(15 Nov - 16 Dec) HAVE A DISPUTE?", day) == "2026-11-15"
    assert reader.last_close("Billing cycle (28 Dec - 5 Jan)", date(2027, 1, 5)) == "2026-12-28"
    assert reader.last_close("You have no transactions in this billing cycle.", day) is None


def test_the_breakdown_is_read_without_a_click(page):
    page.set_content("<div style='display:none'>Total statement amount <b>₹1,500.50</b> Amount paid <b>₹500</b></div><p>x</p>")
    assert reader.bill_breakdown(page) == {"statementAmount": "₹1,500.50", "amountPaid": "₹500"}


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
    # The page's own breakdown has the whole bill, also after a part payment.
    assert fetch.card_bill({**card, "statementAmount": "₹1,500"})["statement_minor"] == 150000
    # What is not billed yet is never the whole of "Total spent".
    assert fetch.not_billed({**card, "spentThisCycle": "₹1,000"}, 100000) == 0
    assert fetch.not_billed({"totalDue": "₹0"}, 40000) == 40000
    assert fetch.not_billed({}, 40000) is None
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


def test_an_unpaid_bill_goes_out_with_its_days_and_nothing_as_not_billed(monkeypatch):
    """The whole bill is in "Total spent". Sent as "not billed yet", it made the bill look paid."""
    text = ("Test Card RuPay -1234 ₹ 1,000 DUE IN 9 days Jan 3, 2027 Min amount due ₹100 1111 **** **** 1234 "
            "Billing cycle(15 Dec - 25 Dec) Total spent ₹1,000 Total amount due ₹1,000 "
            "Available credit limit ₹49,000 ₹50,000 TOTAL CARD LIMIT")
    monkeypatch.setattr(fetch.reader, "_text", lambda page: text)
    monkeypatch.setattr(fetch.reader, "_today", lambda: date(2026, 12, 25))
    monkeypatch.setattr(fetch.reader, "load_all_transactions", lambda page, **k: ([], True))
    monkeypatch.setattr(fetch.screen, "keep", lambda *a, **k: None)
    for breakdown, amount, closed in (({"statementAmount": "₹1,200", "amountPaid": "₹200"}, 120000, "2026-12-15"), ({}, 100000, None)):
        monkeypatch.setattr(fetch.reader, "bill_breakdown", lambda page, b=breakdown: b)
        sent = []

        class Ch:
            def send(self, t, **m):
                sent.append((t, m))

        fetch._read_one(Ch(), None, "2026-12-20", set())
        state = next(m for t, m in sent if t == "card_state")
        cycle = next(m for t, m in sent if t == "card_cycle")
        assert (state["outstanding"], state["unbilled"]) == (100000, 0)
        assert (cycle["due_on"], cycle["statement_minor"], cycle["period_to"]) == ("2027-01-03", amount, closed)


# Two cards in one row. The row names both, whichever one is open; only the face tells which one that is.
TWO_CARDS = """<html><body>
<div id="cardPillContainer">
  <div class="pill" onclick="show(0)"><p class="card-name" title="Test Shop ICICI Bank VISA-1234">Test Sh... -1234</p></div>
  <div class="pill" onclick="show(1)"><p class="card-name" title="Test Card RuPay-5678">Test Ca... -5678</p></div>
  <div class="eyeArea">eye</div>
</div><div id="card"></div>
<script>
const CARDS = [
  'Min amount due ₹100 1111 **** **** 1234 Total spent ₹1,000 Total amount due ₹1,000 Available credit limit ₹49,000 ₹50,000 TOTAL CARD LIMIT',
  'Min amount due ₹0 2222 **** **** 5678 Total spent + ₹40 C.R. Total amount due ₹0 Available credit limit ₹50,040 ₹50,000 TOTAL CARD LIMIT'];
window.WAIT = 0; window.STUCK = false;
function draw(i) { document.getElementById('card').innerHTML = '<p>' + CARDS[i] + '</p><p>No transactions in this billing cycle</p>'; }
function show(i) { if (!window.STUCK) setTimeout(() => draw(i), window.WAIT); }
draw(0);
</script></body></html>"""


def _read_both(page, monkeypatch, wait=0, stuck=False):
    from pwfetch.banks.guard import FetchError
    monkeypatch.setattr(fetch.reader, "load_all_transactions", lambda page, **k: ([], True))
    monkeypatch.setattr(fetch.screen, "keep", lambda *a, **k: None)
    page.set_content(TWO_CARDS)
    page.evaluate("([w, s]) => { window.WAIT = w; window.STUCK = s; }", [wait, stuck])
    sent, notes, seen = [], [], set()

    class Ch:
        def send(self, t, **m):
            sent.append((t, m))

    for i in range(fetch._pills(page)):
        try:
            fetch._show_card(page, i, wait_s=4)
            notes += fetch._read_one(Ch(), page, "2026-12-20", seen)[1]
        except FetchError as exc:
            notes.append(exc.message)
    return {m["ext_ref"]: m for t, m in sent if t == "card_state"}, {m["ext_ref"]: m for t, m in sent if t == "account"}, notes


@pytest.mark.parametrize("wait", [0, 4500])
def test_the_second_card_of_the_row_is_read_too(page, monkeypatch, wait):
    states, accounts, notes = _read_both(page, monkeypatch, wait)
    assert notes == []
    first, second = states["icici:card:1234"], states["icici:card:5678"]
    assert (first["limit"], first["available"], first["outstanding"]) == (5000000, 4900000, 100000)
    assert (second["limit"], second["available"], second["outstanding"], second["estimated"]) == (5000000, 5004000, -4000, False)
    assert (accounts["icici:card:1234"]["network"], accounts["icici:card:5678"]["network"]) == ("visa", "rupay")


def test_a_card_that_does_not_open_is_told(page, monkeypatch):
    states, _, notes = _read_both(page, monkeypatch, stuck=True)
    assert list(states) == ["icici:card:1234"]
    assert notes == ["the page stayed on card ••1234, so card ••5678 was not read."]


def test_a_card_seen_twice_is_told(monkeypatch):
    monkeypatch.setattr(fetch.reader, "_text", lambda page: "Test Card RuPay -1234 1111 **** **** 1234")
    monkeypatch.setattr(fetch.reader, "bill_breakdown", lambda page: {})
    monkeypatch.setattr(fetch.screen, "keep", lambda *a, **k: None)
    _, notes = fetch._read_one(None, None, "2026-12-20", {"1234"})
    assert len(notes) == 1 and "may not be read" in notes[0]


# The page draws the face, the figures and the rows of a card one by one: each wait is its own.
SLOW_CARDS = """<html><body><div id="cardPillContainer">
  <div class="pill" onclick="show(0)"><p title="Test Shop VISA-1234">Test -1234</p></div>
  <div class="pill" onclick="show(1)"><p title="Test Card RuPay-5678">Test -5678</p></div>
</div><div id="face"></div><div id="figures"></div><div id="rows"></div>
<script>
const row = (day, name) => `<div><span>${day}</span><p>${name}</p><b style="color:rgb(200,0,0)">₹11</b><i>Unbilled</i></div>`;
const CARDS = [['1111 **** **** 1234', '1,000', row('20 Dec', 'Alpha')], ['2222 **** **** 5678', '2,000', row('21 Dec', 'Beta')]];
window.WAIT = [0, 0, 0];
const put = (id, words) => { document.getElementById(id).innerHTML = words; };
function draw(i, w) {
  setTimeout(() => put('face', CARDS[i][0]), w[0]);
  setTimeout(() => put('figures', `Min amount due ₹100 Total amount due ₹${CARDS[i][1]} Available credit limit ₹40,000 ₹50,000 TOTAL CARD LIMIT`), w[1]);
  setTimeout(() => put('rows', CARDS[i][2]), w[2]);
}
function show(i) { draw(i, window.WAIT); }
draw(0, [0, 0, 0]);
</script></body></html>"""


@pytest.mark.parametrize("wait", [[0, 4000, 4000], [3500, 5500, 3500], [3500, 3500, 5500], [0, 0, 4000], [0, 60000, 0], [0, 0, 60000]])
def test_a_card_never_gets_the_figures_or_rows_of_the_card_before(page, monkeypatch, wait):
    from pwfetch.banks.guard import FetchError
    page.set_content(SLOW_CARDS)
    page.wait_for_timeout(200)
    page.evaluate("w => { window.WAIT = w; }", wait)
    fetch._show_card(page, 0, wait_s=4)
    if 60000 in wait:
        with pytest.raises(FetchError):  # a part never came: better no card than a wrong one
            fetch._show_card(page, 1, wait_s=8)
        return
    fetch._show_card(page, 1, wait_s=8)
    figures, rows = fetch._drawn(page)
    assert (reader.open_card(page), figures["totalDue"].endswith("2,000")) == ("5678", True)
    assert "Beta" in str(rows) and "Alpha" not in str(rows)


def test_a_known_card_that_was_not_read_is_named():
    known = ["1234", "5678", "9012"]
    assert fetch._not_read(known, {"1234", "5678", "9012"}, []) == []
    assert fetch._not_read([], {"1234"}, []) == []  # an older server sends no list
    [note] = fetch._not_read(known, {"1234", "9012"}, ["ICICI card 2: the card did not open"])
    assert "••5678" in note and "not read" in note
    # A warning that names the card already is enough; the digits inside an amount are no name.
    assert fetch._not_read(known, {"1234", "9012"}, ["ICICI card ••5678: no limit"]) == []
    assert len(fetch._not_read(known, {"1234", "9012"}, ["the bill of ₹5678 was not read"])) == 1


def test_the_fetch_checks_the_known_cards_after_the_row(page, monkeypatch, tmp_path):
    """The whole fetch on a made-up page: the row shows two cards, the vault knows a third."""
    from contextlib import nullcontext
    from types import SimpleNamespace as Fake
    # The test's own page takes the place of a new browser.
    context = Fake(new_page=lambda: page, close=lambda: None)
    browser = Fake(new_context=lambda **k: context, close=lambda: None)
    monkeypatch.setattr("playwright.sync_api.sync_playwright",
                        lambda: nullcontext(Fake(chromium=Fake(launch=lambda **k: browser))))
    for name in ("attach", "logged_in", "last", "keep", "trouble"):
        monkeypatch.setattr(fetch.screen, name, lambda *a, **k: None)
    monkeypatch.setattr(fetch, "install_page_guards", lambda *a: None)
    monkeypatch.setattr(fetch.reader, "load_all_transactions", lambda page, **k: ([], True))
    monkeypatch.setattr(fetch.login, "credentials_login", lambda *a, **k: True)
    monkeypatch.setattr(fetch, "_open_card_page", lambda ch, p: p.set_content(TWO_CARDS))
    monkeypatch.setattr(fetch, "_log_out", lambda p: None)
    monkeypatch.setattr(fetch, "needs_statements", lambda w: False)

    class Ch:
        def send(self, t, **m):
            pass

        def poll(self, *a, **k):
            return None

    hello = {"credentials": {"username": "demo", "password": "demo"}, "window": {"from": "2026-12-20"},
             "open_cards": ["1234", "5678", "9012"]}
    out = fetch.run(Ch(), hello, tmp_path)
    assert [w for w in out["warnings"] if "not read" in w] == ["ICICI card ••9012 was not read in this fetch. Does this login still show it?"]
