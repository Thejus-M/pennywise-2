"""HDFC's statement page with its text download (made-up page and payments)."""
from datetime import date

import pytest

from pwfetch.banks.guard import FetchError
from pwfetch.banks.hdfc import savings_history as h

TODAY = date(2026, 12, 18)
HEAD = "  Date     ,Narration      ,Value Dat,Debit Amount ,Credit Amount ,Chq/Ref Number ,Closing Balance"


def line(d, text, amount, balance):
    debit, credit = (-amount, 0) if amount < 0 else (0, amount)
    return f" {d:%d/%m/%y}  ,{text}  ,{d:%d/%m/%y} ,  {debit:.2f} ,  {credit:.2f} ,0001 ,  {balance:.2f}  "


def files():
    """Three years, 2024-25 starts with the account's first payment."""
    out, bal = {}, 0.0
    for y in (2024, 2025, 2026):
        rows = []
        for m in (5, 8, 11):
            amount = 100.0 if not bal else -5.0
            bal += amount
            rows.append(line(date(y, m, 2), f"UPI-SHOP {y}{m}, KOCHI", amount, bal))
        out[y] = "\r\n".join(["", HEAD, *rows])
    return out


PAGE = """<button onclick="f.hidden=false">Download statements</button><form id="f" hidden onsubmit="return false">
<select id="p" onchange="c.hidden=p.value!='Custom Date'"><option>Recent Transactions</option><option>Current Financial Year</option>
<option>Previous Financial Year</option><option>Custom Date</option></select>
<span id="c" hidden><input id="a" placeholder="From Date"><input id="b" placeholder="To Date"></span>
<select id="t"><option>PDF</option><option>Text</option><option>Delimited</option></select>
<button type="button" class="download-button" onclick="go()">Download</button><button type="button">Email (PDF)</button></form><p id="n"></p>
<script>const F = %s; window.asked = [];
function go() {
  const y = p.value.startsWith('Cur') ? 2026 : p.value.startsWith('Prev') ? 2025 : +a.value.slice(6);
  asked.push([p.value, t.value, a.value, b.value].join('|')); n.textContent = '';
  if (F[y] === undefined) { n.textContent = 'No transactions found for the selected period'; return; }
  if (F[y] === null) return;
  const l = document.createElement('a'); l.href = URL.createObjectURL(new Blob([F[y]])); l.download = 'x.txt'; l.click();
}</script>"""


@pytest.fixture
def hdfc(page, monkeypatch):
    import json
    monkeypatch.setattr(h, "DOWNLOAD_MS", 1500)

    def load(data):
        page.set_content(PAGE % json.dumps(data))
        said = []
        return h.read_years(page, said.append, lambda: None, TODAY), page.evaluate("asked")
    return load


def test_every_year_is_read_back_to_the_first_payment(hdfc):
    (rows, warnings), asked = hdfc(files())
    assert warnings == []; assert len(rows) == 9
    assert [rows[0]["date"], rows[-1]["date"]] == ["2024-05-02", "2026-11-02"]
    assert rows[0] == {"date": "2024-05-02", "merchant": "UPI-SHOP 20245, KOCHI", "amount": 100.0, "balance": 100.0, "raw": "100.00"}
    assert asked[2] == "Custom Date|Delimited|01-04-2024|31-03-2025" and len(asked) == 3  # 2023 is not asked for
    assert {a.split("|")[1] for a in asked} == {"Delimited"}


def test_a_year_with_nothing_ends_the_walk_without_a_warning(hdfc):
    f = files()
    del f[2024]
    (rows, warnings), _ = hdfc(f)
    assert len(rows) == 6 and warnings == []


@pytest.mark.parametrize("bad,why", [
    (None, "gave no statement file"),
    (files()[2024].replace("95.00", "94.00"), "do not add up"),
    (files()[2025], "other dates"),
    ("<html>error</html>", "another layout"),
])
def test_a_year_that_fails_is_named_and_the_newer_ones_count(hdfc, bad, why):
    (rows, warnings), asked = hdfc({**files(), 2024: bad})
    assert len(rows) == 6 and len(asked) == 4
    assert "before 01 Apr 2025" in warnings[0] and why in warnings[0]


def test_a_missing_year_between_two_is_not_hidden():
    f = files()
    with pytest.raises(FetchError, match="do not follow"):
        h.join_years(h.parse_text(f[2024]), h.parse_text(f[2026]))


def test_the_same_first_of_april_in_two_files_counts_once():
    a = h.parse_text(files()[2025])
    b = h.parse_text(files()[2026])
    assert h.join_years(a + b[:1], b) == a + b


def test_the_page_adds_only_what_the_file_does_not_have():
    f = h.parse_text(files()[2026])
    last = f[-1]
    twin = {**last, "merchant": "UPI-SHOP ****", "raw": "5"}
    unposted = {**twin, "balance": None}
    other = {**twin, "balance": last["balance"] - 5}
    new = {**twin, "date": "2026-12-18"}
    assert h.add_recent(f, [f[0], twin, other, new]) == f + [other, new]
    assert h.add_recent(f, [unposted, new]) == f + [new]
    assert h.add_recent([], [twin]) == [twin]


def test_five_years_at_most():
    r = h.fy_ranges(TODAY)
    assert r[0] == (date(2026, 4, 1), date(2026, 12, 17)) and r[1] == (date(2025, 4, 1), date(2026, 3, 31))
    assert r[-1] == (date(2021, 12, 19), date(2022, 3, 31))
    assert h.fy_ranges(date(2026, 4, 1))[0] == (date(2025, 4, 1), date(2026, 3, 31))


def test_hdfc_names_the_years_by_today():
    first_of_april = h.fy_ranges(date(2026, 4, 1))[0][0]
    assert h._named(first_of_april, 2026) == "Previous Financial Year"
    assert [h._named(s, 2026) for s, _ in h.fy_ranges(TODAY)][:3] == ["Current Financial Year", "Previous Financial Year", None]


# HDFC's page does not download on its own: Download shows "Statement already
# downloaded!" and the file comes from the Download button inside that dialog.
PAGE_DIALOG = PAGE.replace(
    "const l = document.createElement('a'); l.href = URL.createObjectURL(new Blob([F[y]])); l.download = 'x.txt'; l.click();",
    "const d = document.createElement('div'); d.setAttribute('role', 'dialog'); d.setAttribute('aria-modal', 'true');"
    "d.innerHTML = '<p>Statement already downloaded! Your statement is also available under Recently Downloaded Statements.</p>"
    "<button class=\"dl\">Download</button><button>Close</button>'; document.body.appendChild(d);"
    "d.querySelector('.dl').onclick = () => { const l = document.createElement('a'); l.href = URL.createObjectURL(new Blob([F[y]])); "
    "l.download = 'x.txt'; l.click(); d.remove(); };",
)


def test_the_file_comes_from_the_download_in_hdfcs_dialog(page, monkeypatch):
    import json
    monkeypatch.setattr(h, "DOWNLOAD_MS", 5000)
    assert PAGE_DIALOG != PAGE
    page.set_content(PAGE_DIALOG % json.dumps(files()))
    (rows, warnings), asked = h.read_years(page, lambda m: None, lambda: None, TODAY), page.evaluate("asked")
    assert rows and not warnings, warnings
    assert asked[0].startswith("Current Financial Year|Delimited")
