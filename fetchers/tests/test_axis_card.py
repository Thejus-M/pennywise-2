"""Axis credit card and the Accounts page's latest changes, on synthetic pages.
Nothing reaches the network."""
from __future__ import annotations

import os
from datetime import date

from conftest import fixture_html

os.environ["AXIS_FAST"] = "1"

from pwfetch.banks.axis import card, recent, transactions  # noqa: E402

TODAY = date(2026, 12, 23)


def test_card_tiles_give_last4_and_network():
    tiles = ["IndianOil Easy Visa\n4111-XXXX-XXXX-1234", "Magnus Mastercard 5555-XXXX-XXXX-9876", "4111-XXXX-XXXX-1234", "no number"]
    assert card.card_last4s(tiles) == [{"last4": "1234", "network": "visa"}, {"last4": "9876", "network": "mastercard"}]


def test_overview_reads_exact_figures_not_the_rounded_headline(page):
    page.set_content(fixture_html("axis", "card_overview.html"))
    o = card.parse_overview(card.text_lines(page))
    assert (o["last4"], o["outstanding"], o["unbilled"], o["available"], o["limit"]) == ("1234", 123450, 123450, 876550, 1000000)
    assert o["bill_generated"] is False
    # no panel: nothing is guessed from "₹1.20K"
    no_panel = card.parse_overview(["••1234", "Total Outstanding", "₹1.20K"])
    assert no_panel["outstanding"] is None and no_panel["last4"] == "1234"


def test_transactions_rows_spends_negative_credits_positive(page):
    page.set_content(fixture_html("axis", "card_transactions.html"))
    rows = card.parse_rows(page.evaluate(card.ROWS_JS), TODAY)
    assert [(r["iso"], r["text"], r["amount_minor"], r["ref"]) for r in rows] == [
        ("2026-12-19", "TEST SHOP ONE", -123450, "1111"),
        ("2026-12-18", "Test Cashback", 905, "2222"),
        ("2026-12-17", "TEST SHOP TWO", -5000, "3333"),
    ]
    assert len(card.dedupe(rows + rows)) == 3  # the same reference twice counts once


def test_days_without_a_year_and_unreadable_rows():
    assert card._iso_day("30", "Dec", date(2026, 1, 5)) == "2025-12-30"
    assert card._iso_day("24", "Dec", TODAY) == "2026-12-24"  # the owner's day can be one ahead
    assert card.parse_rows([{"day": "x", "month": "Dec", "merchant": "A", "amount": "₹5"}], TODAY) == []
    assert card.parse_rows([{"day": "1", "month": "Dec", "merchant": "A", "amount": ""}], TODAY) == []


def test_recent_changes_and_what_the_statement_lacks(page):
    page.set_content(fixture_html("axis", "accounts_recent.html"))
    latest = recent.rows(page)
    assert latest == [{"iso_date": "2026-10-08", "description": "UPI/TEST SHOP/1", "amount": -100.0},
                      {"iso_date": "2026-10-09", "description": "TEST SALARY", "amount": 1000.0}]
    in_statement = [transactions.Txn("08 Oct 2026", "2026-10-08", "UPI/TEST SHOP/1", -100.0, "100", 900.0, "900")]
    assert recent.missing_from_statement(latest, in_statement) == [latest[1]]
    # a small text difference between the two pages is still the same payment
    reworded = [transactions.Txn("08 Oct 2026", "2026-10-08", "UPI/TEST SHOP/1 ", -100.0, "100", 900.0, "900")]
    assert recent.missing_from_statement(latest[:1], reworded) == []
    assert recent.parse([{"date": "bad", "description": "x", "amount": "₹1"}]) is None


class Ch:
    def __init__(self):
        self.sent = []

    def send(self, t, **f):
        self.sent.append((t, f))


def test_a_card_is_sent_as_protocol_lines():
    from pwfetch.banks.axis import fetch
    ch = Ch()
    rows = [{"iso": "2026-12-19", "text": "TEST SHOP", "amount_minor": -123450, "ref": "1", "raw": "₹1,234.50"},
            {"iso": "2026-12-18", "text": "Cashback", "amount_minor": 905, "ref": "2", "raw": "₹9.05"}]
    overview = {"outstanding": 123450, "unbilled": 123450, "available": 876550, "limit": 1000000, "bill_generated": False}
    warnings = fetch._send_card(ch, "1234", "visa", overview, rows, 2)
    assert warnings == []
    kinds = [t for t, _ in ch.sent]
    assert kinds == ["account", "card_state", "line", "line", "balance", "window"]
    by = {t: f for t, f in ch.sent if t != "line"}
    assert by["account"]["kind"] == "credit_card" and by["account"]["ext_ref"] == "axis:card:1234"
    assert by["balance"]["amount_minor"] == -123450  # what you owe is negative
    assert by["window"]["complete"] is True and by["window"]["from"] == "2026-12-18"
    # fewer rows than the page announces: sent, but not complete, with a warning
    ch2 = Ch()
    warnings = fetch._send_card(ch2, "1234", "", overview, rows[:1], 2)
    assert [f["complete"] for t, f in ch2.sent if t == "window"] == [False] and "some may be missing" in warnings[0]


def test_recent_payments_are_sent_only_when_the_statement_lacks_them():
    from pwfetch.banks.axis import fetch
    ch = Ch()
    latest = [{"iso_date": "2026-10-08", "description": "A", "amount": -100.0},
              {"iso_date": "2026-10-09", "description": "B", "amount": 1000.0}]
    stmt = [transactions.Txn("08 Oct 2026", "2026-10-08", "A", -100.0, "100", 900.0, "900")]
    assert fetch._send_recent(ch, "axis:savings:1234", latest, stmt) == 1
    (t, f), = ch.sent
    assert (t, f["text"], f["amount_minor"], f["status_hint"], f["ordinal"]) == ("line", "B", 100000, "pending", 100000)
    assert fetch._send_recent(Ch(), "axis:savings:1234", None, stmt) == 0


MENU = """<!doctype html><html><body>
<button id="navList5" onclick="document.getElementById('f').style.display='block'">Cards</button>
<app-cards-flyout id="f" style="display:none"><div class="dbcard-container">
  <div id="0CC_CCLANDP" onclick="window.open('about:blank#card')">Test Card 4111-XXXX-XXXX-1234</div>
</div></app-cards-flyout></body></html>"""


def test_the_card_click_opens_the_card_tab(page):
    """The real click, on a fake CARDS menu whose card opens a new tab (as Axis does)."""
    class Ch:
        def __init__(self):
            self.msgs = []

        def poll(self):
            pass

        def send(self, t, **f):
            self.msgs.append(t)

    page.set_content(MENU)
    tab = card.open_card_tab(Ch(), page.context, page, "1234")
    assert tab is not page and "card" in tab.url


def test_the_error_classes_of_both_libraries_are_caught(page):
    """Patchright raises its own Error and TimeoutError; guard.PlaywrightError must catch them too."""
    import pytest
    from patchright.sync_api import Error as PrError, TimeoutError as PrTimeout
    from playwright.sync_api import Error as PwError

    from pwfetch.banks import guard
    for exc in (PwError("x"), PrError("x"), PrTimeout("x")):
        try:
            raise exc
        except guard.PlaywrightError:
            pass
    with pytest.raises(PrTimeout):
        try:
            raise PrTimeout("x")
        except guard.PlaywrightTimeoutError:
            raise
    page.set_content("<div id=d role=dialog aria-modal=true style='display:none'>x</div>")
    assert guard.handle_popups(page, "[role=dialog]") == []  # a hidden dialog is no popup


def test_the_live_view_follows_the_tab(page):
    from pwfetch import screen
    sent = []
    screen.attach(page, lambda t, **f: sent.append(t))
    view = screen._VIEWS[id(page.context)]
    assert view["page"] is page
    other = page.context.new_page()
    screen.show(other)
    assert view["page"] is other
    screen.show(other)  # the same tab again changes nothing
    screen.show(page)
    assert view["page"] is page
    other.close()


def test_a_rounded_figure_is_not_money():
    assert card.to_minor("₹4.93K") is None and card.to_minor("₹1.2 L") is None
    assert card.to_minor("₹4,930.00") == 493000 and card.to_minor("-₹5") == -500
    assert card.parse_overview(["Total Outstanding", "₹4.93K"])["outstanding"] is None


DRAWER_PAGE = """<!doctype html><html><body>
<div id="credit-limit-details" onclick="
  if (!document.getElementById('credit-limit-info__container')) document.body.insertAdjacentHTML('beforeend',
  '<article id=credit-limit-info__container><div class=credit-limit-info__card>'
  + '<section><button class=credit-limit-info__table-label aria-label=\\'Unbilled Spends\\'>Unbilled Spends</button><div class=credit-limit-info__table-value>₹ 1,234.50</div></section>'
  + '<section><button class=credit-limit-info__table-label aria-label=\\'Total Outstanding\\'>Total Outstanding</button><div class=credit-limit-info__table-value>₹ 4,930.00</div></section>'
  + '<section><button class=credit-limit-info__table-label aria-label=\\'Available Credit Limit\\'>Available Credit Limit</button><div class=credit-limit-info__table-value>₹ 95,070.00</div></section>'
  + '<section><button class=credit-limit-info__table-label aria-label=\\'Credit Limit\\'>Credit Limit</button><div class=credit-limit-info__table-value>₹ 1,00,000.00</div></section>'
  + '</div></article>')">
  <div>Total Outstanding</div><div>₹4.93K</div><div>Available Limit</div><div>₹95K</div></div>
</body></html>"""


class QuietCh:
    def __init__(self):
        self.msgs = []

    def poll(self):
        pass

    def send(self, t, **f):
        self.msgs.append((t, f))


def test_the_exact_figures_come_from_the_drawer_behind_the_headline(page):
    page.set_content(DRAWER_PAGE)
    o = card.read_overview(QuietCh(), page)
    assert (o["outstanding"], o["unbilled"], o["available"], o["limit"]) == (493000, 123450, 9507000, 10000000)


def owed(head="₹1.28K", bill=False, announced=3, rows=(-123450, 905, -5000)):
    lines = ["••1234", "Total Outstanding", head] + ([] if bill else ["No Bill Generated"])
    return card.owed_from_rows(card.parse_overview(lines), [{"amount_minor": m} for m in rows], announced)


def test_the_owed_amount_from_the_payment_list_needs_every_check():
    assert card.rounded_figure("₹4.93K") == (493000, 1000)
    assert owed() == (127545, "")  # 1,234.50 + 50.00 - 9.05, and the headline says 1.28K
    assert owed(announced=4)[0] is None and "3 of 4" in owed(announced=4)[1]
    assert owed(announced=None)[0] is None
    assert owed(bill=True)[0] is None and "a bill exists" in owed(bill=True)[1]
    assert owed(head="₹1.35K")[0] is None and "disagree" in owed(head="₹1.35K")[1]
    assert owed(head="₹0.01L")[0] is None  # a lakh figure is too coarse to check with
    assert owed(head="--")[0] is None


def test_a_card_whose_drawer_never_opens_still_gets_its_owed_amount(page, monkeypatch):
    """The whole read: a tour that starts late, a dead headline, then the Transactions list."""
    monkeypatch.setattr(card, "DRAWER_WAIT_S", 1)
    rows = fixture_html("axis", "card_transactions.html").split("<body>")[1].split("</body>")[0]
    page.set_content("""<body><div>••1234</div><div id="credit-limit-details"><div>Total Outstanding</div><div>₹1.28K</div></div>
<div>No Bill Generated</div><div class="navbar__link--transactions"><button aria-label="Transactions" onclick="
this.setAttribute('aria-label','Transactions, current page');document.getElementById('list').style.display='block'">T</button></div>
<div id="list" style="display:none">""" + rows + """</div>
<script>setTimeout(() => document.body.insertAdjacentHTML('beforeend',
'<div id=tour style="position:fixed;inset:0"><button id=skipLimitInfo onclick="this.parentElement.remove()">Skip</button></div>'), 4500)</script></body>""")
    overview, got, count = card.read_card(QuietCh(), page, TODAY)
    assert (len(got), count, overview["outstanding"]) == (3, 3, 127545)
    assert page.locator("#tour").count() == 0


def test_the_drawer_that_opens_empty_is_waited_for(page):
    """Axis opens the drawer first and fills its figures when its answer arrives."""
    page.set_content(DRAWER_PAGE.replace("₹ 4,930.00", "").replace(
        "</body>", "<script>setInterval(() => { const v = document.querySelectorAll('.credit-limit-info__table-value');"
        " if (v[1] && !window.f) { window.f = 1; setTimeout(() => v[1].textContent = '₹ 4,930.00', 2500); } }, 100)</script></body>"))
    assert card.read_overview(QuietCh(), page)["outstanding"] == 493000


def test_the_whole_limit_stands_in_the_headline_when_the_drawer_stays_shut():
    said = ["••1234", "Total Outstanding", "₹1.28K", "Available Limit", "₹58.7K", "/₹60K", "Card details"]
    o = card.parse_overview(said)
    assert o["limit"] == 6_000_000 and o["available"] is None, "the rounded rest is not money to keep"
    assert card.headline_limit(["Available Limit", "₹1.1L", "/₹2L"]) == 20_000_000
    assert card.headline_limit(["Available Limit", "₹1.1L", "/₹1.5L"]) is None, "lakhs with decimals are rounded"
    assert card.headline_limit(["Available Limit", "₹1.1L", "/₹2 Lakh"]) is None
    assert card.headline_limit(["Available Limit", "₹1.1K", "/₹60,000", "Card details"]) == 6_000_000
    assert card.headline_limit(["Available Limit", "₹1.1K", "/₹60", "K", "Card details"]) == 6_000_000
    assert card.headline_limit(["Available Limit", "₹58.7K", "Card details"]) is None
    exact = said + ["Credit Limit Information", "Credit Limit", "₹ 61,000.00"]
    assert card.parse_overview(exact)["limit"] == 6_100_000, "the exact figure comes first"
