"""What a photo is, and what is kept of each kind. Every text here is made up."""
import json

import pytest
from pwread import kinds

SLIP = """DEMO WORKS PVT LTD
Payslip for March 2026
Basic Pay 30,000.00 Provident Fund 3,600.00
House Rent Allowance 12,000.00 Professional Tax 200.00
Gross Earnings 42,000.00 Total Deductions 3,800.00
Net Pay 38,200.00"""
UPI = "Paid Successfully\nTo DEMO NAME\ndemo.name@okaxis\nTransaction ID 000011112222\nRemarks 1kg chicken"
TRAIN = "INDIAN RAILWAYS\nUTS No. XDEMO12345\nJourney DEMO A TO DEMO B\nSecond Class Adult 1 Rs. 45"
MOVIE = "DEMO CINEMAS Screen 2\nSeats F7 F8  Show time 09:30 PM"
SHOP = "DEMO MART GSTIN 00AAAAA0000A0Z0\nQty Rate\nTotal 120.00\nPaid by UPI Transaction ID 000011112222 demo@okaxis"


@pytest.mark.parametrize("text,kind", [(SLIP, "salary"), (UPI, "upi"), (TRAIN, "train"), (MOVIE, "movie"), (SHOP, "bill")])
def test_sure_from_the_words(text, kind):
    assert kinds.detect(text) == (kind, True)


@pytest.mark.parametrize("text", ["", "82 km/h TRIP 157", "Total 45.00"])
def test_unsure(text):
    assert kinds.detect(text) == ("bill", False)


def test_the_model_is_asked_only_when_the_words_are_not_sure(monkeypatch):
    asked = []
    monkeypatch.setattr(kinds.llm, "generate_json", lambda *a, **k: asked.append(k["think"]) or {"kind": "petrol"})
    monkeypatch.setattr(kinds.llm, "_encode", lambda *a: (b"", (1, 1)))
    assert kinds.find(SHOP, object(), "m") == ("bill", True) and not asked
    assert kinds.find("", object(), "m") == ("petrol", True) and asked == [False]
    monkeypatch.setattr(kinds.llm, "generate_json", lambda *a, **k: {})
    assert kinds.find("", object(), "m") == ("bill", False)


def read(monkeypatch, kind, reply, text=""):
    monkeypatch.setattr(kinds.llm, "generate_json", lambda *a, **k: reply)
    monkeypatch.setattr(kinds.llm, "_encode", lambda *a: (b"", (1, 1)))
    return kinds.read(kind, object(), text, "m", "x")


def test_upi(monkeypatch):
    r = {"payee": "DEMO NAME", "upi_id": "demo.name@okaxis", "ref": "000011112223", "amount": 240, "date": "2026-04-02",
         "time": "7:05 PM", "remark": "1kg chicken", "remark_is": "item", "status": "success"}
    out = read(monkeypatch, "upi", r, UPI)
    # The only 12 digits in the text beat the model's.
    assert (out["upi"]["ref"], out["total"], out["time"]) == ("000011112222", 240, "19:05")
    assert out["items"] == [{"description": "1kg chicken", "amount": 240}]
    assert read(monkeypatch, "upi", {**r, "remark": "for lunch", "remark_is": "note"}, UPI)["items"] == []


def test_salary_keeps_no_private_number(monkeypatch):
    r = {"employer": "DEMO WORKS", "month": "2026-03", "net": 38200, "gross": 42000, "total_deductions": 3800,
         "earnings": [{"label": "Basic Pay", "amount": 30000}, {"label": "Gross Earnings", "amount": 42000}],
         "deductions": [{"label": "PF No", "amount": 123456}, {"label": "Provident Fund", "amount": 3600}],
         "pan": "AAAAA0000A", "account": "000111222333"}
    out = read(monkeypatch, "salary", r, SLIP)
    s = json.dumps(out)
    assert "AAAAA0000A" not in s and "000111222333" not in s and "123456" not in s
    assert out["salary"]["earnings"] == [{"label": "Basic Pay", "amount": 3000000}]
    assert (out["salary"]["net"], out["salary"]["month"], out.get("total")) == (3820000, "2026-03", None)


def test_train_date_paid(monkeypatch):
    r = {"from": "DEMO A", "to": "DEMO B", "journey_date": "2026-04-20", "fare": 45, "pnr": None, "uts_no": "XDEMO12345"}
    assert read(monkeypatch, "train", r)["date"] == "2026-04-20"
    # A reserved ticket is paid before the day of travel, and nobody knows when.
    assert read(monkeypatch, "train", {**r, "pnr": "0001112223"})["date"] is None


@pytest.mark.parametrize("trip,point,want", [("157.7", True, (1577, True)), ("1577", False, (1577, False)),
                                             ("157.7", False, (1577, False)), (None, False, (None, False))])
def test_the_trip_point(monkeypatch, trip, point, want):
    out = read(monkeypatch, "petrol", {"trip": trip, "trip_point": point, "fuel_bars": 7, "fuel_max": 6})
    assert (out["trip"]["trip_tenths"], out["trip"]["trip_sure"]) == want
    assert out["trip"]["fuel_bars"] is None and len(out["warnings"]) == (0 if want[1] else 1)


def test_a_wrong_total_of_the_deductions_follows_its_lines(monkeypatch):
    r = {"gross": 42000, "net": 38200, "total_deductions": 7600,
         "deductions": [{"label": "Provident Fund", "amount": 3600}, {"label": "Professional Tax", "amount": 200}]}
    assert read(monkeypatch, "salary", r)["salary"]["total_deductions"] == 380000
    # Lines that do not explain the net change nothing: the page shows "Check".
    assert read(monkeypatch, "salary", {**r, "net": 38000})["salary"]["total_deductions"] == 760000


@pytest.mark.parametrize("merchant,want", [("INDIAN RAILWAYS", True), ("Indian Railway", True), ("IRCTC eCatering", False),
                                           ("Demo Mart", False), (None, False)])
def test_a_faint_train_ticket_is_known_by_its_seller(merchant, want):
    assert kinds.is_train_bill(merchant) is want
