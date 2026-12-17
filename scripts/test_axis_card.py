"""The Axis card script with made-up reads: no picture, browser or server."""
import sys
from datetime import date
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools" / "import"))

import axis_card as ac  # noqa: E402


def row(day, month, ref, amount, text="SHOP", pending=False):
    return {"day": day, "month": month, "text": text, "ref": ref, "amount_minor": amount, "pending": pending}


def got(rows, count=-1, unbilled=True, dates=(), last4="1234", outstanding="", unsure=()):
    return {"rows": rows, "count": len(rows) if count == -1 else count, "counts": [], "unsure": list(unsure),
            "unbilled": unbilled, "dates": [list(d) for d in dates], "last4": last4, "outstanding": outstanding,
            "boxes": len(rows)}


class FakeApi:
    def __init__(self):
        self.sent = []

    def call(self, method, path, body=None):
        self.sent.append((path, body))
        return {"added": len(body["lines"])}


def sitting(tmp_path, reads, answers, today=date(2026, 1, 12)):
    reads, answers = list(reads), list(answers)
    run = ac.Run(tmp_path, ask=lambda q: answers.pop(0), today=today, scroll=lambda *a: None, read=lambda f: reads.pop(0))
    return run, answers


UNBILLED = got([row(11, 1, "5", -500), row(11, 1, "", -100), row(11, 1, "", -100)])
JAN = got([row(9, 1, "4", -400), row(28, 12, "3", -300)], unbilled=False, dates=[(2025, 12, 11), (2026, 1, 10)])
DEC = got([row(2, 12, "2", 900), row(12, 11, "1", -200)], unbilled=False)


def test_an_old_card_is_read_back_to_its_first_statement(tmp_path):
    run, left = sitting(tmp_path, [UNBILLED, JAN, DEC], ["", "", "Dec 2025", "done"])
    run.page("unbilled", past=False)
    run.past(None)
    rows = ac.unique(run.pages)
    assert [r["on"] for r in rows] == ["2025-11-12", "2025-12-02", "2025-12-28", "2026-01-09"] + ["2026-01-11"] * 3
    assert left == [] and ac.month_gaps(run.pages) == []


def test_an_update_stops_at_the_last_saved_payment(tmp_path):
    run, left = sitting(tmp_path, [UNBILLED, JAN], [""])
    run.page("unbilled", past=False)
    run.past("2026-01-05")
    assert len(run.pages) == 2 and left == []
    run, _ = sitting(tmp_path, [UNBILLED], [])
    run.page("unbilled", past=False)
    run.past("2026-01-11")  # reached already: no statement is asked for
    assert len(run.pages) == 1


def test_a_short_page_is_scrolled_again_and_never_taken(tmp_path, capsys):
    short = got(UNBILLED["rows"][:2], count=3)
    run, _ = sitting(tmp_path, [short, UNBILLED], [""])
    assert len(run.page("unbilled", past=False)) == 3
    assert "2 of 3" in capsys.readouterr().out
    run, _ = sitting(tmp_path, [short], ["skip"])
    assert run.page("unbilled", past=False) is None and run.pages == []


def test_the_unbilled_list_is_not_taken_for_a_statement():
    run = ac.Run(Path("x"), today=date(2026, 1, 12))
    with pytest.raises(ac.Unclear, match="unbilled"):
        run.finish(UNBILLED, past=True)
    with pytest.raises(ac.Unclear, match="two ways"):
        run.finish(got([row(1, 1, "5", -1)], unsure=["5"]), past=False)
    with pytest.raises(ac.Unclear, match="does not fit"):
        run.finish(got([row(1, 6, "5", -1)]), past=False)


def test_one_list_scrolled_twice_counts_once(tmp_path):
    run, _ = sitting(tmp_path, [UNBILLED, UNBILLED], [])
    run.page("a", past=False)
    run.page("b", past=False)
    assert len(ac.unique(run.pages)) == 3


def test_saving_asks_first_and_leaves_payments_in_process_out(tmp_path):
    read = got([row(11, 1, "5", -531_240), row(12, 1, "6", -45_00, pending=True)], outstanding="5.31K")
    bank = {"id": "b1", "accounts": [{"ext_ref": "axis:card:1234", "last_on": None}, {"ext_ref": "axis:savings:9"}]}
    for answer, saved in (("no", False), ("yes", True)):
        run, _ = sitting(tmp_path, [read], [])
        run.page("unbilled", past=False)
        api = FakeApi()
        assert ac.save(api, bank, run, ask=lambda q: answer) is saved
        assert len(api.sent) == saved
    path, body = api.sent[0]
    assert path == "/api/v1/banks/b1/card-lines" and body["last4"] == "1234"
    assert [x["amount_minor"] for x in body["lines"]] == [-531_240]
    assert body["owed"] == {"minor": 531_240, "on": "2026-01-12"}


def test_what_is_owed_comes_from_axis_when_older_payments_are_missing():
    rows = [{"amount_minor": -531_240}]
    assert ac.ask_owed(rows, "5.31K", ask=None) == 531_240
    answers = ["", "x", "9,312.40"]
    assert ac.ask_owed(rows, "9.31K", ask=lambda q: answers.pop(0)) == 931_240
    assert ac.ask_owed(rows, "", ask=lambda q: "") == 531_240


def test_small_readers():
    assert ac.rupees(-123_456_789) == "-₹12,34,567.89" and ac.rupees(5) == "₹0.05"
    assert ac.parse_month("feb 2028") == date(2028, 2, 29) and ac.parse_month("soon") is None
    assert ac.on_or_before(29, 2, date(2026, 3, 1)) == date(2024, 2, 29)
    assert ac.agrees("1.2L", 120_400_00) and not ac.agrees("1.2L", 150_000_00)
    with pytest.raises(SystemExit, match="more than one card"):
        ac.pick_card({"1234", "5678"}, [])


def test_only_a_run_folder_is_deleted(tmp_path):
    (tmp_path / "a.png").touch()
    ac.clean(tmp_path, keep=False)
    assert (tmp_path / "a.png").exists()
