"""Axis's statement page while it loads: a made-up page with the date header,
137 rows that arrive late, and the same controls. No real data."""
from datetime import date, timedelta

import pytest

from pwfetch.banks.axis import config, fetch, statements, transactions
from pwfetch.banks.guard import ActionNeeded, FetchError

START, END = date(2025, 12, 18), date(2026, 12, 17)

HTML = """<div id="h"></div><div id="t"></div>
<div class="mat-paginator-page-size-select"><span class="mat-select-value-text">10</span></div><div id="l"></div>
<button class="mat-paginator-navigation-previous" onclick="turn(-1)">p</button>
<button class="mat-paginator-navigation-next" onclick="turn(1)">n</button><a id="go" onclick="go()">GO</a>
<script>
const M = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split(" "), P = n => String(n).padStart(2, "0");
const day = d => `${P(d.getDate())} ${M[d.getMonth()]} ${d.getFullYear()}`, D0 = new Date(2025, 11, 18);
const all = [...Array(137).keys()].map(i => ({d: new Date(2025, 11, 18 + 2 * i), i}));
let from = D0, to = new Date(2026, 11, 17), hits = [], have = 0, at = 1, goes = 0, drawn = 0;
const PLAN = %(plan)s;   // per GO: how many rows are there after each 400 ms
function draw() {
  const rows = hits.slice(0, have), pages = Math.max(1, Math.ceil(rows.length / 10)); at = Math.min(at, pages);
  const id = ++drawn, html = rows.slice((at - 1) * 10, at * 10).map(r => `<mat-row><mat-cell>${day(r.d)}</mat-cell><mat-cell>SHOP ${r.i}</mat-cell>
    <mat-cell>- ₹ 1.00</mat-cell><mat-cell>₹ ${500 - r.i}.00</mat-cell><mat-cell></mat-cell></mat-row><mat-row><mat-cell class="mat-column-expandedDetail">Raise a Dispute</mat-cell></mat-row>`).join("");
  t.innerHTML = html; l.innerHTML = `<div class="mat-paginator-range-label"> ${at} / ${pages} </div>`;
}
function turn(n) { at += n; setTimeout(draw, 60); }
function pick(a, b) { from = new Date(a); to = new Date(b); }
function go() {
  goes++; const mine = goes, plan = PLAN(goes, (to - from) / 864e5);
  // The statement shown before stays for a moment.
  setTimeout(() => {
    hits = all.filter(r => r.d >= from && r.d <= to); at = 1; let k = 0;
    h.innerHTML = `<p><em>We have found  <b>${hits.length}</b> <span>records </span><b>from ${day(from)} to ${day(to)}</b></em></p>`;
    (function more() { if (mine !== goes) return; have = plan[k++]; draw(); if (k < plan.length) setTimeout(more, 400); })();
  }, 500);
}
</script>"""


class Ch:
    def __init__(self):
        self.msgs, self.sent = [], []

    def send(self, t, **f):
        (self.msgs.append(f["msg"]) if t == "progress" else self.sent.append((t, f)))

    def poll(self):
        pass


@pytest.fixture
def axis(page, tmp_path, monkeypatch):
    config.configure("u", "p", tmp_path, lambda s, m: None)
    monkeypatch.setattr(transactions, "STILL_S", 1.5)
    monkeypatch.setattr(transactions._wait_loaded, "__defaults__", (None, None, 20.0, 1.5))
    monkeypatch.setattr(fetch.popups, "dismiss", lambda p: [])
    monkeypatch.setattr(statements, "set_date_range", lambda p, a, b: p.evaluate(
        "([a, b]) => pick(a, b)", [f"{a:%Y-%m-%d}T00:00", f"{b:%Y-%m-%d}T00:00"]))

    def load(plan):
        page.set_content(HTML % {"plan": plan})
        return page
    return load


def read(page, ch=None, start=START, end=END):
    statements.set_date_range(page, start, end)
    return [t.description for t in fetch._read_window(ch or Ch(), page, start, end)]


EVERY = [f"SHOP {i}" for i in range(137)]


def test_a_statement_that_fills_slowly_is_read_whole(axis):
    ch = Ch()
    page = axis("() => [7, 20, 53, 53, 110, 137]")
    assert read(page, ch) == EVERY
    assert page.evaluate("goes") == 1 and any("of 137 rows" in m for m in ch.msgs)


def test_a_statement_that_stops_filling_is_asked_for_again(axis):
    page = axis("n => n === 1 ? [7, 53] : [7, 137]")
    assert read(page) == EVERY and page.evaluate("goes") == 2


def test_then_fewer_days_are_read_at_once(axis):
    page = axis("(n, days) => days > 200 ? [53] : [137]")
    ch = Ch()
    assert read(page, ch) == EVERY
    assert any("fewer Axis days" in m for m in ch.msgs)


def test_rows_that_never_come_stop_the_read_with_the_page_counts(axis):
    page = axis("() => [53]")
    with pytest.raises(FetchError, match=r"page 6 of 6; rows on each page: 10, 10, 10, 10, 10, 3"):
        transactions.collect_all(page if statements.submit(page, START, END) else page, expected=137)


def test_the_statement_before_is_not_taken_for_the_new_one(axis):
    page = axis("() => [137]")
    assert read(page) == EVERY
    mid = date(2026, 3, 1)
    assert read(page, start=START, end=mid) == EVERY[:37]
    assert read(page, start=mid + timedelta(days=1), end=END) == EVERY[37:]


def test_savings_failing_still_lists_the_card(axis, monkeypatch):
    # run() is driven by a browser; here only its two parts meet.
    def broken(*a):
        raise FetchError("Read 53 of 137 statement rows")

    def no_page(*a):
        raise FetchError("Axis did not open the card page for ••1234.")
    page = axis("() => [1]")
    ch = Ch()
    monkeypatch.setattr(fetch, "_savings", broken)
    monkeypatch.setattr(fetch.card, "list_cards", lambda p: [{"last4": "1234", "network": "visa"}])
    monkeypatch.setattr(fetch.card, "open_card_tab", no_page)
    counts, warnings = fetch._read_all(ch, None, page, None)
    assert counts == {"savings": 0, "cards": 0}
    assert "••1234 was not read" in warnings[0] and "53 of 137" in warnings[1]
    # the card still shows up, as an account with no payments, so the owner can map it
    accounts = [f for t, f in ch.sent if t == "account"]
    assert [(f["ext_ref"], f["quiet"]) for f in accounts] == [("axis:card:1234", True)]
    monkeypatch.setattr(fetch.card, "list_cards", lambda p: [])
    with pytest.raises(FetchError, match="53 of 137"):
        fetch._read_all(ch, None, page, None)

    def locked(*a):
        raise ActionNeeded("locked")
    monkeypatch.setattr(fetch, "_savings", locked)
    with pytest.raises(ActionNeeded):
        fetch._read_all(ch, None, page, None)
