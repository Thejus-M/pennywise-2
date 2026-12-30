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

DARK_UPI = "Paid\nRs 240\nto DEMO NAME\ndemo.name@okaxis\nBank reference 000011112222\nNote: 1kg chicken"
PHONEPE = "Transaction Successful\nPaid to\nDEMO STORE Rs 85\ndemostore @ybl\nTransaction ID T2600\nUTR: 000011113333"


@pytest.mark.parametrize("text,kind", [(SLIP, "salary"), (UPI, "upi"), (TRAIN, "train"), (MOVIE, "movie"), (SHOP, "bill"),
                                       (DARK_UPI, "upi"), (PHONEPE, "upi"), ("82 km/h TRIP 157", "petrol")])
def test_sure_from_the_words(text, kind):
    assert kinds.detect(text) == (kind, True)


@pytest.mark.parametrize("text", ["", "TRIP 157", "Total 45.00", "demo@okaxis"])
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


def test_a_model_the_words_do_not_agree_with_is_not_sure(monkeypatch):
    said = {}
    monkeypatch.setattr(kinds.llm, "generate_json", lambda m, ask, **k: said.update(ask=ask) or {"kind": said["kind"]})
    monkeypatch.setattr(kinds.llm, "_encode", lambda *a: (b"", (1, 1)))
    for kind, text, sure in [("bill", "demo@okaxis", False), ("upi", "demo@okaxis", True), ("bill", "Tea 24", True),
                             ("movie", "GSTIN Qty HSN", False), ("upi", "", True)]:
        said["kind"] = kind
        assert kinds.ask_kind(object(), "m", None, text) == (kind, sure), (kind, text)
        assert text in said["ask"]


def test_each_model_call_is_timed(monkeypatch):
    got = []
    monkeypatch.setattr(kinds.llm, "ON_TIMING", got.append)
    replies = iter([kinds.llm._Reply(text="no json"), kinds.llm._Reply(text='{"kind": "upi"}', stats={"eval_count": 7, "eval_duration": 2e9})])
    monkeypatch.setattr(kinds.llm, "_call", lambda *a: next(replies))
    assert kinds.llm.generate_json("m", "what is it", kind="kind", think=False) == {"kind": "upi"}
    assert [(t["job"], t["ok"], t["answer_tokens"], t["answer_s"]) for t in got] == [("kind", False, None, None), ("retry", True, 7, 2.0)]
    # The record keeps the answer of the model, never the question.
    assert "upi" in got[1]["said"]
    assert all("what is it" not in str(t) for t in got)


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


PUMP = """IndianOil
DEMO HILL FUELS
Some Road Demo Town
Attendant Name: NA Mode: Online
DATE: 02-04-2026 TIME: 12:20:02
MID: Demo00000000000000 TID: 00000000
BATCH No: INVOICE No: 000123
Sale
CARD: ************0000 CHIP
Txn Type: CARD
Product: Petrol
Txn Id: 000001
Unit Price (Rs): 100.50 Quantity: 2.500 Ltr
Pump No: 6 Nozzle No: 11
Total Sale (Rs): 251.25
Net Amount (Rs): 251.25"""


def test_a_pump_slip_needs_no_model(monkeypatch):
    monkeypatch.setattr(kinds.llm, "CATEGORIES", {"Food": [], "Transport": ["Parking", "Petrol"]})
    assert kinds.detect(PUMP) == ("bill", True)
    s = kinds.pump_line(PUMP)
    assert (s["merchant"], s["date"], s["time"], s["invoice_no"]) == ("DEMO HILL FUELS", "2026-04-02", "12:20", "000123")
    assert (s["total"], s["payment_method"], s["fuel"]) == (251.25, "Card", {"pump": "6", "nozzle": "11", "card": "0000"})
    item = s["items"][0]
    assert (item["description"], item["qty"], item["unit"], item["rate"]) == ("Petrol", 2.5, "L", 100.5)
    assert s["category"] == {"category": "Transport", "subcategory": "Petrol"}
    assert "0000000000" not in json.dumps(s)


@pytest.mark.parametrize("old,new", [("251.25", "281.25"), ("2.500 Ltr", ""), ("100.50", "")])
def test_a_pump_slip_that_does_not_add_up_goes_to_the_model(old, new):
    assert kinds.pump_line(PUMP.replace(old, new)) is None


def test_a_shop_bill_is_no_pump_slip():
    assert kinds.pump_line(SHOP) is None and kinds.pump_line("") is None


def test_the_display_is_cut_out(monkeypatch):
    import numpy as np
    photo = np.zeros((1000, 1000, 3), np.uint8)
    for box, count in (((300, 400, 700, 600), 2), ((0, 0, 1000, 1000), 0), (("x",) * 4, 0), ((1, 2), 0)):
        monkeypatch.setattr(kinds.llm, "generate_json", lambda *a, b=box, **k: dict(zip(("left", "top", "right", "bottom"), b)))
        got = kinds.display(photo, "m")
        assert len(got) == count and all(x.shape[1] == 900 for x in got)
        # Wide, as the display is: a model that gives x before y cannot turn it on its side.
        assert all(x.shape[1] > x.shape[0] for x in got)


def test_only_what_two_looks_agree_on():
    a = {"time": "12:21", "trip": "1323", "trip_point": True, "fuel_bars": 1}
    assert kinds.agreed([a, dict(a)]) == a
    assert kinds.agreed([a, {**a, "time": "12:13", "fuel_bars": 3}]) == {**a, "time": None, "fuel_bars": None}
    assert kinds.agreed([a, {**a, "trip": "1321"}]) == {**a, "trip_point": False}


def test_a_ticket_has_a_short_question_and_needs_no_category_call(monkeypatch, tmp_path):
    from PIL import Image

    from pwread import llm, parse
    llm.CATEGORY_KINDS = {"Entertainment": ("expense", ["Movies"])}
    llm.CATEGORIES = {"Entertainment": ["Movies"]}
    asked = []

    def model(_m, prompt, **_kw):
        asked.append(prompt)
        return {"ticket": {"film": "The Paper Lighthouse", "date": "2026-12-04", "seats": "G7, G8", "tickets": 2},
                "merchant": "Galaxy Cinemas", "items": [{"description": "The Paper Lighthouse - 2 tickets", "qty": 2, "amount": 600}],
                "charges": [{"label": "Convenience fee", "amount": 48}], "total": 648}
    monkeypatch.setattr(llm, "generate_json", model)
    path = tmp_path / "t.png"
    Image.new("RGB", (300, 500), "white").save(path)
    got, _ = parse.read_photo(path, "H-vision-llm-gemma", kind="movie", meta={"taken": "2026-12-01 10:00:00"})
    assert len(asked) == 1 and "cinema ticket" in asked[0] and "GST" not in asked[0]
    assert got.total == 648 and got.date == "2026-12-01" and got.ticket["date"] == "2026-12-04"
    assert got.category["category"] == "Entertainment" and got.category["subcategory"] == "Movies"
    assert got.warnings == []


def test_the_card_of_a_slip_is_its_last_four_only():
    line = "CARD: ************0000 CHIP"
    for new, want in [("CARD; ******+#x++x0011 CHIP", "0011"), ("CARD NO: XXXXXXXXXXXX0012", "0012"), ("CARD: 0000000000000012", None),
                      ("CARD: 12", None), ("Paid by CARD", None)]:
        assert kinds.pump_line(PUMP.replace(line, new))["fuel"].get("card") == want, new


@pytest.mark.parametrize("text, kind", [("Nozzle No: 1\nQuantity 2.5 Ltr", "bill"), ("GSTIN", "bill"), ("TRIP 157", "petrol"), ("", "petrol")])
def test_a_printed_paper_is_never_a_dashboard(monkeypatch, text, kind):
    monkeypatch.setattr(kinds.llm, "generate_json", lambda *a, **k: {"kind": "petrol"})
    monkeypatch.setattr(kinds.llm, "_encode", lambda *a: (b"", (1, 1)))
    assert kinds.ask_kind(object(), "m", None, text)[0] == kind


def photo(monkeypatch, tmp_path, words, replies, kind=None, size=(1300, 1300)):
    """A photo through the whole reader: its words, and what the model says to each question."""
    from PIL import Image

    from pwread import llm, parse

    asked = []

    def model(_m, prompt, **_kw):
        what = next(k for k, sign in (("kind", "What is this photo"), ("display", "small LCD"), ("petrol", "instrument panel of a scooter"),
                                      ("bill", "")) if sign in prompt)
        asked.append(what)
        return dict(replies.get(what) or {})
    monkeypatch.setattr(llm, "generate_json", model)
    monkeypatch.setattr(parse, "classify", lambda *a, **k: None)
    monkeypatch.setattr(parse, "text_of", lambda *a, **k: words[0])
    monkeypatch.setattr(parse, "large_text", lambda *a: words[-1])
    path = tmp_path / "p.png"
    Image.new("RGB", size, "white").save(path)
    got, _ = parse.read_photo(path, "H-vision-llm-gemma", kind=kind, meta={"taken": "2026-04-03 10:00:00"})
    return got, asked


BILL = {"merchant": "DEMO HILL FUELS", "items": [{"description": "Petrol", "qty": 2.5, "rate": 100.5, "amount": 251.25}], "total": 251.25}
NOTHING = {"trip": None, "time": None}


def test_a_slip_the_model_takes_for_a_dashboard_is_read_as_a_bill(monkeypatch, tmp_path):
    got, asked = photo(monkeypatch, tmp_path, ["blurred words of some paper, amount 251.25 and more"], {"kind": {"kind": "petrol"}, "petrol": NOTHING, "bill": BILL})
    assert (got.kind, got.kind_sure, got.total) == ("bill", False, 251.25) and "petrol" in asked and "bill" in asked


def test_a_dashboard_that_is_not_clear_stays_one(monkeypatch, tmp_path):
    # A total that is nowhere in the words is made up.
    got, _ = photo(monkeypatch, tmp_path, ["ECO 12:21 some words that stand on the panel of it"], {"kind": {"kind": "petrol"}, "petrol": NOTHING, "bill": BILL})
    assert got["kind"] == "petrol" and got["trip"]["paper"] is False and kinds.NO_DASHBOARD in got["warnings"]
    got, asked = photo(monkeypatch, tmp_path, [""], {"kind": {"kind": "petrol"}, "petrol": {"trip": "157.7", "trip_point": True}, "bill": BILL})
    assert got["trip"]["trip_tenths"] == 1577 and "bill" not in asked


def test_a_kind_the_user_chose_is_kept_and_says_what_is_missing(monkeypatch, tmp_path):
    got, asked = photo(monkeypatch, tmp_path, [PUMP], {"petrol": NOTHING, "bill": BILL}, kind="petrol")
    assert got["kind"] == "petrol" and kinds.NO_DASHBOARD in got["warnings"] and "bill" not in asked


def test_small_print_is_read_again_larger(monkeypatch, tmp_path):
    got, asked = photo(monkeypatch, tmp_path, ["DEM", PUMP], {})
    assert got["method"] == "pump-slip" and asked == []


def test_a_slip_that_the_model_read_is_a_pump_slip_too(monkeypatch, tmp_path):
    from pwread.run import bill_json

    got, _ = photo(monkeypatch, tmp_path, [PUMP.replace("251.25", "281.25")], {"bill": BILL})
    assert got.kind == "bill" and bill_json(got)["fuel"] == {}


def test_an_amount_in_the_words():
    assert kinds.printed("Total 1,251.25", 1251.25) and kinds.printed("Rs 300", 300) and kinds.printed("300.00", 300)
    assert not kinds.printed("1300", 300) and not kinds.printed("251.20", 251.25) and not kinds.printed("", 1)


def test_the_name_stands_after_a_stray_mark_of_the_logo():
    assert kinds.pump_line(PUMP.replace("IndianOil", "In: O;l"))["merchant"] == "DEMO HILL FUELS"
