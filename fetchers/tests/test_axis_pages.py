"""Axis's statement pages, made up: 37 rows, 10 on a page, drawn late."""
import pytest

from pwfetch.banks.axis import config, transactions
from pwfetch.banks.guard import FetchError

HTML = """<p><em>We have found</em> <span>37</span> records from 01 Oct 2026 to 31 Oct 2026</p><div id="t"></div>
<div id="l"></div>
<button class="mat-paginator-navigation-previous" onclick="turn(-1)">p</button>
<button class="mat-paginator-navigation-next" onclick="turn(1)">n</button>
<script>
const all = [...Array(37).keys()].map(i => `<mat-row><mat-cell>0${1 + Math.floor(i / 8)} Oct 2026</mat-cell>
  <mat-cell>SHOP ${i}</mat-cell><mat-cell>- ₹ 1.00</mat-cell><mat-cell>₹ ${100 - i}.00</mat-cell></mat-row>`);
if (%(newest)s) all.reverse();
let at = %(start)d, busy = 0;
function draw() {
  const rows = all.slice((at - 1) * 10, at * 10), t = document.getElementById("t"), l = document.getElementById("l"), id = ++busy;
  t.innerHTML = rows.slice(0, 3).join(""); if (%(label)s) l.innerHTML = "";
  setTimeout(() => { if (id === busy) t.innerHTML = rows.join(""); }, 120);
  if (%(label)s) setTimeout(() => { if (id === busy) l.innerHTML = `<div class="mat-paginator-range-label"> ${at} / 4 </div>`; }, 900);
  document.querySelectorAll("button").forEach((b, i) => b.disabled = i ? at === 4 : at === 1);
}
function turn(n) { at += n; draw(); }
draw();
</script>"""


def _open(page, tmp_path, start=1, newest="false", label="true"):
    config.configure("u", "p", tmp_path, lambda s, m: None)
    page.set_content(HTML % {"start": start, "newest": newest, "label": label})


@pytest.mark.parametrize("start", [1, 3, 4])
@pytest.mark.parametrize("newest", ["false", "true"])
def test_every_row_is_read_from_any_page_and_order(page, tmp_path, start, newest):
    _open(page, tmp_path, start, newest)
    expected = transactions.expected_count(page)
    rows = transactions.collect_all(page, expected=expected)
    transactions.check_complete(rows, expected)
    assert [r.description for r in rows] == [f"SHOP {i}" for i in range(37)]


def test_a_second_read_starts_at_the_first_page_again(page, tmp_path):
    _open(page, tmp_path)
    assert transactions.collect_all(page, expected=37) == transactions.collect_all(page, expected=37)


def test_no_page_buttons_is_never_taken_for_the_whole_statement(page, tmp_path, monkeypatch):
    _open(page, tmp_path, start=4, label="false")
    settle = transactions._settle
    monkeypatch.setattr(transactions, "_settle", lambda p, e: settle(p, e, 1500))
    with pytest.raises(FetchError, match="7 of 37"):
        transactions.collect_all(page, expected=37)
