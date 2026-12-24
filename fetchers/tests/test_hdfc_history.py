from datetime import date

from pwfetch.banks.hdfc import history


def test_month_plan_is_newest_first_and_skips_the_future():
    plan = history.month_plan(["2025", "2026", "Select"], date(2026, 3, 9))
    assert plan[0] == (2026, 3)
    assert plan[-1] == (2025, 1)
    assert len(plan) == 3 + 12


def test_parse_rows_keeps_only_dated_rows_with_an_amount():
    found = [
        {"date": "12/01/2026", "desc": "MADE UP SHOP\nextra", "amount": "₹ 1,200.00", "sign": ""},
        {"date": "Date", "desc": "Details", "amount": "Amount", "sign": ""},
        {"date": "13/01/2026", "desc": "REFUND", "amount": "50.00 Cr", "sign": ""},
    ]
    rows = history.parse_rows(found)
    assert [r["description_text"] for r in rows] == ["MADE UP SHOP", "REFUND"]
    assert rows[1]["dr_cr_text"] == "Cr"


def test_merge_drops_rows_already_read_counted_per_day():
    recent = [{"date": "2026-01-12", "amount": -100.0}]
    past = [{"date": "2026-01-12", "amount": -100.0}, {"date": "2026-01-12", "amount": -100.0},
            {"date": "2025-12-01", "amount": -5.0}]
    out = history.merge(recent, past)
    assert out == past[1:]


def test_sbi_calendar_day_labels_parse():
    from pwfetch.banks.sbi.card import _parse_cell
    assert _parse_cell("December 12, 2021") == date(2021, 12, 12)
    assert _parse_cell("12 December 2021") == date(2021, 12, 12)
    assert _parse_cell("12") is None


def test_sbi_calendar_oldest_bright_day(page):
    from pwfetch.banks.sbi import card
    cell = ('<td class="mat-calendar-body-cell" aria-label="September {d}, 2026">'
            '<span class="mat-calendar-body-cell-content" style="color:{c}">{d}</span></td>')
    dim, bright = "rgba(255,255,255,0.38)", "rgb(255,255,255)"
    page.set_content("<table>" + "".join(cell.format(d=d, c=dim if d < 12 else bright) for d in range(1, 31)) + "</table>")
    card._BRIGHT[0] = 0.0
    assert card._first_bright(page) == date(2026, 9, 12)
    # The month before: every day dim against the bright ones already seen.
    page.set_content("<table>" + "".join(cell.format(d=d, c=dim) for d in range(1, 31)) + "</table>")
    assert card._first_bright(page) is None


def test_last_bill_day():
    f = history.last_bill_day
    assert f("Billing cycle : 12th of every month", date(2026, 12, 17)) == date(2026, 12, 12)
    assert f("Billing cycle : 12th of every month", date(2026, 1, 5)) == date(2025, 12, 12)
    assert f("Billing cycle : 31st of every month", date(2026, 3, 1)) == date(2026, 2, 28)
    assert f("", date(2026, 3, 1)) is None


def test_month_plan_stops_at_the_last_saved_month():
    plan = history.month_plan(["2025", "2026"], date(2026, 2, 17), date(2025, 12, 30))
    assert plan == [(2026, 2), (2026, 1), (2025, 12)]


# ------------------------------------------------- one card on a normal fetch

class _Ch:
    def __init__(self):
        self.sent = []

    def send(self, t, **k):
        self.sent.append({"t": t, **k})

    def poll(self):
        pass

    def of(self, t):
        return [m for m in self.sent if m["t"] == t]


def _read_card(monkeypatch, settled, past, window, complete=True, day=None, overview=None):
    from pwfetch.banks.hdfc import fetch
    asked = []
    for n in ("open_creditcard_tile", "open_overview_tab", "open_unbilled_tab", "open_settled_tab"):
        monkeypatch.setattr(fetch.navigate, n, lambda *a: None)
    monkeypatch.setattr(fetch.popups, "ensure_logged_in_still", lambda *a: None)
    monkeypatch.setattr(fetch.probe, "snap", lambda *a: None)
    monkeypatch.setattr(fetch.fetch_creditcard, "fetch_creditcard_overview",
                        lambda *a, **k: {"billing_cycle": f"Billing cycle : {(day or date.today().day)}th of every month",
                                         **(overview or {})})

    def unbilled(*a, cutoff_date=None, **k):
        assert cutoff_date is None, "the whole unbilled list is read: a spend settles days late, under its old day"
        return settled
    monkeypatch.setattr(fetch.fetch_creditcard, "fetch_creditcard_rows", unbilled)

    def months(page, say, poll, since=None):
        asked.append(since)
        return past, complete
    monkeypatch.setattr(fetch.history, "card_months", months)
    ch = _Ch()
    n, warning = fetch._card(ch, None, {"last4": "9001", "name": "TEST"}, 0, 1, window)
    return ch, n, warning, asked


def _raw(d, text, amount):
    return {"date_text": d.strftime("%d/%m/%Y"), "description_text": text, "amount_text": amount, "dr_cr_text": "Dr"}


def test_after_the_bill_day_the_billed_payments_are_read_too(monkeypatch):
    from datetime import timedelta
    t = date.today()
    last = t - timedelta(days=8)
    past = [_raw(t - timedelta(days=3), "NEW SHOP", "20.00"), _raw(last, "SAVED SHOP", "10.00"),
            _raw(last - timedelta(days=4), "SETTLED LATE SHOP", "5.00"), _raw(last - timedelta(days=30), "OLD SHOP", "1.00")]
    ch, n, warning, asked = _read_card(monkeypatch, [], past, last.isoformat())
    assert asked == [last - timedelta(days=10)] and n == 3 and warning == ""
    assert [m["text"] for m in ch.of("line")] == ["SETTLED LATE SHOP", "SAVED SHOP", "NEW SHOP"]
    assert ch.of("account")[0]["quiet"] is False


def test_a_card_with_no_payments_says_so_and_a_failed_statement_does_not(monkeypatch):
    from datetime import timedelta
    old = (date.today() - timedelta(days=8)).isoformat()
    ch, n, warning, _ = _read_card(monkeypatch, [], [], old)
    assert n == 0 and warning == "" and ch.of("account")[0]["quiet"] is True
    ch, n, warning, _ = _read_card(monkeypatch, [], [], old, complete=False)
    assert "past statement could not be read" in warning and ch.of("account")[0]["quiet"] is False


def test_before_the_bill_day_no_statement_is_opened(monkeypatch):
    from datetime import timedelta
    t = date.today()
    since = t - timedelta(days=1)
    ch, n, _, asked = _read_card(monkeypatch, [], [], since.isoformat(), day=(t - timedelta(days=2)).day)
    assert asked == [] and n == 0 and ch.of("account")[0]["quiet"] is True


def test_the_page_figures_and_the_bill_are_sent(monkeypatch):
    from datetime import timedelta
    t = date.today()
    due = t + timedelta(days=18)
    ch, _, _, _ = _read_card(monkeypatch, [], [], (t - timedelta(days=1)).isoformat(), day=t.day, overview={
        "total_outstanding": "\u20b91,500.00", "last_statement_amount": "\u20b91,200.00", "unbilled_credits": "- \u20b9200.00",
        "unbilled_purchases": "\u20b9400.00", "unsettled_amount": "\u20b9100.00", "credit_limit_total": "\u20b910,000.00",
        "available_limit": "\u20b98,500.00", "payment_status": "Partially Paid", "last_payment_amount": "\u20b9200.00",
        "last_payment_date": "1st Sept 2026", "due_text": f"Due on {due.day}th {due:%b}"})
    state, cycle = ch.of("card_state")[0], ch.of("card_cycle")[0]
    assert (state["outstanding"], state["unsettled"], state["purchases"]) == (150000, 10000, 40000)
    assert (state["limit"], state["available"], state["statement_day"]) == (1000000, 850000, t.day)
    assert (state["last_payment"], state["last_payment_on"]) == (20000, "2026-09-01")
    assert (cycle["statement_minor"], cycle["period_to"], cycle["due_on"]) == (120000, t.isoformat(), due.isoformat())


def test_last_bill_dates():
    f = history.last_bill
    twelfth = "Billing cycle : 12th of every month"
    b = f(twelfth, "Due on 1st Jan", date(2026, 12, 23))
    assert (b["opens"], b["closes"], b["due"]) == (date(2026, 11, 13), date(2026, 12, 12), date(2027, 1, 1))
    # The bill day itself: the page still shows the bill before, due in the past.
    b = f(twelfth, "Due on 1st Dec", date(2026, 12, 12))
    assert (b["closes"], b["due"]) == (date(2026, 11, 12), date(2026, 12, 1))
    # Nothing to pay: the page prints no due day, and none is made up.
    b = f(twelfth, "", date(2026, 12, 23))
    assert (b["closes"], b["due"]) == (date(2026, 12, 12), None)
    assert f("", "Due on 1st Jan", date(2026, 12, 23)) == {"statement_day": None, "closes": None, "opens": None, "due": None}


# ------------------------------------------------------------- opening a page

def _spa(page, clicks_needed):
    page.route("https://now.hdfc.bank.in/**", lambda r: r.fulfill(status=200, content_type="text/html", body=f"""
      <a routerlink="/my-accounts" onclick="window.n=(window.n||0)+1;
        if(n>={clicks_needed}) history.pushState(0,'','/retail-app/my-accounts/transactions')">Accounts</a>
      <img src="https://now.hdfc.bank.in/never.png">""") if "never" not in r.request.url else None)
    page.goto("https://now.hdfc.bank.in/retail-app/dashboard", wait_until="commit")


def test_a_page_opens_while_a_picture_hangs(page):
    from pwfetch.banks.hdfc import navigate
    _spa(page, 1)
    navigate._go(page, "**/my-accounts**", "accounts", navigate.ACCOUNTS_NAV_LINK)
    assert "my-accounts" in page.url


def test_a_lost_click_is_tried_again_and_the_error_names_the_page(page, monkeypatch):
    import pytest
    from pwfetch.banks.hdfc import navigate
    real = page.wait_for_url
    monkeypatch.setattr(page, "wait_for_url", lambda u, timeout, wait_until: real(u, timeout=500, wait_until=wait_until))
    _spa(page, 2)
    navigate._go(page, "**/my-accounts**", "accounts", navigate.ACCOUNTS_NAV_LINK)
    _spa(page, 99)
    with pytest.raises(navigate.FetchError, match="accounts page did not open"):
        navigate._go(page, "**/my-accounts**", "accounts", navigate.ACCOUNTS_NAV_LINK)
