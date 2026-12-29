import json

from pwread import guess

CATS = [
    {"name": "Food out", "type": "expense", "subcategories": ["Dinner", "Lunch"]},
    {"name": "Salary", "type": "income", "subcategories": []},
]
ROWS = [
    {"id": "a", "amount_minor": -45000, "text": "UPI/Toit Brewpub"},
    {"id": "b", "amount_minor": 5000000, "text": "NEFT ACME PAYROLL"},
    {"id": "c", "amount_minor": -1000, "text": "UPI/9876@ybl"},
]


def test_prompt_lists_both_sides_and_rows():
    p = guess.build_prompt(ROWS, CATS, [{"text": "SWIGGY", "category": "Food out", "subcategory": "Dinner"}])
    assert "Money out" in p and "Food out: Dinner, Lunch" in p and "Salary" in p
    assert '1. MONEY OUT Rs 450.00 | bank text: "UPI/Toit Brewpub"' in p
    assert '"SWIGGY" -> Food out / Dinner' in p


def test_bad_answers_are_dropped():
    reply = json.dumps({"results": [
        {"i": 1, "category": "food OUT", "subcategory": "dinner", "why": " Toit is a\n brewpub. "},
        {"i": 2, "category": "Food out"},  # wrong sign
        {"i": 3, "category": "Invented"},
    ]})
    r = guess.parse_results(reply, ROWS, CATS)
    assert r[0] == {"id": "a", "category": "Food out", "subcategory": "Dinner", "reason": "Toit is a brewpub."}
    assert r[1]["category"] == "" and r[2]["category"] == ""


def test_the_row_says_what_was_refused_but_not_what_it_is_filed_as():
    line = guess.row_line(1, {**ROWS[0], "now": "Transport / Cab", "not": ["Food out"], "over": "secret-id:rule"})
    assert "Transport" not in line and "not: Food out" in line
    assert "secret-id" not in line


def test_a_long_reason_is_cut_at_a_word():
    r = guess.reason("word " * 60)
    assert len(r) <= guess.REASON_MAX + 1 and r.endswith("word…")
    assert guess.reason(None) == "" and guess.reason(["x"]) == ""


def test_cut_off_reply_is_split_in_two(capsys):
    calls = []

    def gen(prompt, budget=guess.NUM_PREDICT):
        calls.append(budget)
        if budget == guess.NUM_PREDICT:
            raise guess.Capped("x")
        n = prompt.count(" | bank text")
        return json.dumps({"results": [{"i": i + 1, "category": ""} for i in range(n)]})

    assert guess.run({"t": "guess", "rows": ROWS, "categories": CATS}, gen=gen, check=lambda: True) == 0
    assert calls == [guess.NUM_PREDICT, guess.CAPPED_NUM_PREDICT, guess.CAPPED_NUM_PREDICT]
    lines = [json.loads(x) for x in capsys.readouterr().out.splitlines()]
    assert lines[0]["t"] == "guess" and len(lines[0]["results"]) == 3
    assert lines[-1]["t"] == "done"


def test_no_ollama_is_a_clear_error(capsys):
    assert guess.run({"rows": ROWS, "categories": CATS}, gen=None, check=lambda: False) == 1
    assert "No model is free" in capsys.readouterr().out


def test_a_person_with_no_remark_brings_history_amount_day_and_time():
    row = {"id": "p", "amount_minor": -25000, "text": "UPI-ASHA NAIR-asha@okaxis", "on": "2026-12-05", "time": "21:14",
           "rail": "unknown",
           "history": [{"on": "2026-11-28", "amount_minor": -24000, "category": "Food out / Dinner", "note": "thali"},
                       {"on": "2026-11-21", "amount_minor": -26000, "category": None, "note": None}]}
    line = guess.row_line(1, row)
    assert "on Saturday 2026-12-05, 21:14 (dinner time)" in line
    assert 'earlier: 2026-11-28 out Rs 240.00 = Food out / Dinner ("thali"); 2026-11-21 out Rs 260.00' in line
    assert "unknown" not in line
    # Without a photo there is no time, and with no other payment no history.
    line = guess.row_line(1, {**row, "time": None, "history": []})
    assert "2026-12-05 |" in line + " |" and "earlier" not in line and "time)" not in line


def test_rows_the_model_failed_on_are_not_answered(capsys):
    def gen(prompt, budget=guess.NUM_PREDICT):
        return "not json"

    assert guess.run({"t": "guess", "rows": ROWS, "categories": CATS}, gen=gen, check=lambda: True) == 0
    lines = [json.loads(x) for x in capsys.readouterr().out.splitlines()]
    assert lines[0]["results"] == [] and lines[-1]["failed"] == 3
    # "No clue" is an answer.
    assert guess.run({"t": "guess", "rows": ROWS[:1], "categories": CATS},
                     gen=lambda p, b=0: '{"results":[{"i":1,"category":""}]}', check=lambda: True) == 0
    lines = [json.loads(x) for x in capsys.readouterr().out.splitlines()]
    assert lines[0]["results"][0]["category"] == "" and lines[-1]["failed"] == 0
