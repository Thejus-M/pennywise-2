"""Axis: the statement reader and its checks on a synthetic table, the
Accounts page readers, the date windows, and the login (password, OTP and a
security question) against a fake Axis page. Nothing reaches the network."""
from __future__ import annotations

import os
from datetime import date

import pytest
from conftest import fixture_html

os.environ["AXIS_FAST"] = "1"  # no human-paced typing in tests

from pwfetch.banks import guard  # noqa: E402
from pwfetch.banks.axis import account, config, fetch, login, statements, transactions  # noqa: E402
from pwfetch.banks.guard import FetchError  # noqa: E402


def test_money_and_dates():
    assert transactions._money("- ₹ 1,000.00") == -1000.0
    assert transactions._money("₹ 10.50 Dr") == -10.5
    assert transactions._money("₹ 10.50 Cr") == 10.5
    assert transactions._iso("09 Sept 2026") == "2026-09-09"
    assert transactions._iso("no date") is None


def test_statement_rows_and_checks(page, tmp_path):
    config.configure("u", "p", tmp_path, lambda s, m: None)
    page.set_content(fixture_html("axis", "statement.html"))
    rows = transactions.collect_all(page)
    assert [(t.iso_date, t.description, t.amount, t.balance) for t in rows] == [
        ("2026-10-02", "UPI/TEST SHOP/1", -100.0, 900.0),
        ("2026-10-05", "TEST SALARY", 1000.0, 1900.0),
        ("2026-09-09", "TEST FEE", -10.5, 1889.5),
    ]
    assert transactions.expected_count(page) == 3
    transactions.check_complete(rows, 3)
    with pytest.raises(FetchError):
        transactions.check_complete(rows, 4)
    broken = [rows[0], rows[2]]
    with pytest.raises(FetchError):
        transactions.check_complete(broken, None)


def test_windows():
    today = date(2026, 11, 20)
    assert statements.plan_windows(today, date(2026, 11, 1), full=False) == [(date(2026, 10, 25), today)]
    full = statements.plan_windows(today, None, full=True)
    assert full[0] == (date(2025, 11, 21), today)
    assert all((e - s).days <= statements.MAX_RANGE_DAYS for s, e in full)
    assert full[-1][0] == statements.OLDEST


def test_windows_are_joined_oldest_first():
    def t(d):
        return transactions.Txn(d, d, "x", 1.0, "1", 1.0, "1")
    newest, older = [t("2026-10-01"), t("2026-10-02")], [t("2025-01-01")]
    assert [x.iso_date for x in fetch.statement_lines([newest, older])] == ["2025-01-01", "2026-10-01", "2026-10-02"]


def test_accounts_page_readers():
    assert account.last4_from_text("1234567890123 Savings Account") == "0123"
    with pytest.raises(FetchError):
        account.last4_from_text("no number")
    with pytest.raises(FetchError):
        account.last4_from_text("1111111111111 Savings Account 2222222222222 Current Account")
    assert account.balance_from("₹ 1,234.56", "") == 1234.56
    assert account.balance_from(None, "Current balance ₹ 99.00") == 99.0
    assert account.balance_from(None, "nothing") is None


def test_login_with_otp_and_security_question(page, tmp_path, monkeypatch):
    config.configure("test-user", "test-pass", tmp_path, lambda s, m: None)
    asked = []

    def ask(kind, prompt, digits, timeout):
        asked.append((kind, digits, prompt if kind == "text" else ""))
        return "123456" if kind == "otp" else "test school"

    monkeypatch.setattr(guard, "ASK", ask)
    page.set_content(fixture_html("axis", "login.html"))
    login.login(page)
    seen = page.evaluate("window.seen")
    assert seen == {"user": "test-user", "pass": "test-pass", "otp": "123456", "answer": "test school"}
    assert asked[0][:2] == ("otp", 6)
    assert asked[1][0] == "text" and "first school" in asked[1][2]


def test_no_otp_stops_the_login(page, tmp_path, monkeypatch):
    config.configure("test-user", "test-pass", tmp_path, lambda s, m: None)
    monkeypatch.setattr(guard, "ASK", lambda *a: None)
    page.set_content(fixture_html("axis", "login.html"))
    with pytest.raises(FetchError):
        login.login(page)
