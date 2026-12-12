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


def test_financial_years_newest_first_current_one_ends_yesterday():
    from pwfetch.banks.hdfc.savings_history import fy_ranges
    r = fy_ranges(date(2026, 12, 11), years=3)
    assert r[0] == (date(2026, 4, 1), date(2026, 12, 10))
    assert r[1] == (date(2025, 4, 1), date(2026, 3, 31))
    assert r[2][0] == date(2024, 4, 1)


def test_savings_merge_keeps_each_row_once_newest_first():
    from pwfetch.banks.hdfc.fetch import _merge_savings
    a = {"date_text": "05 Dec 2026", "description_text": "A", "amount_text": "1.00", "dr_cr_text": "Dr", "closing_balance_text": "9.00"}
    a2 = {**a, "closing_balance_text": "8.00"}  # same day and amount, another payment
    old = {"date_text": "01 Jan 2025", "description_text": "B", "amount_text": "2.00", "dr_cr_text": "Cr", "closing_balance_text": "1.00"}
    out = _merge_savings([a, a2], [old, a])
    assert out == [a, a2, old]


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
