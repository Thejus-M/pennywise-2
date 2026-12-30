from pwread.guess import build_prompt, parse_results

CATS = [{"name": "Investments", "type": "expense", "subcategories": ["Stocks"]}, {"name": "Salary", "type": "income", "subcategories": []}]


def test_a_new_subcategory_and_a_new_top_category_are_kept():
    rows = [{"id": "a", "amount_minor": -500000, "upi": "nippon@hdfc"}, {"id": "b", "amount_minor": -9000}, {"id": "c", "amount_minor": -100}]
    assert 'UPI ID: "nippon@hdfc"' in build_prompt(rows, CATS)
    text = '{"results":[{"i":1,"category":"Investments","why":"SIP","new":{"category":"Investments","subcategory":"Mutual funds","icon":"Piggy Bank"}},' \
           '{"i":2,"category":"","new":{"category":"Pets","subcategory":"Food","icon":"dog","category_icon":"cat"}},' \
           '{"i":3,"category":"Investments","new":{"category":"Investments","subcategory":"stocks"}}]}'
    r = parse_results(text, rows, CATS)
    assert r[0]["category"] == "Investments" and r[0]["suggest"] == {"category": "Investments", "subcategory": "Mutual funds", "parent": True, "icon": "piggy-bank"}
    assert r[1]["suggest"] == {"category": "Pets", "subcategory": "Food", "parent": False, "icon": "dog", "category_icon": "cat"}
    assert "suggest" not in r[2]


def test_a_category_name_not_in_the_list_becomes_a_new_one():
    from pwread import guess
    rows = [{"id": "t1", "amount_minor": -1100000, "text": "x"}]
    cats = [{"name": "Education", "type": "expense", "subcategories": ["Courses"]}]
    out = guess.parse_results('{"results":[{"i":1,"category":"Savings","subcategory":"","why":"money to my own new account"}]}', rows, cats)
    assert out[0]["category"] == ""
    assert out[0]["suggest"]["category"] == "Savings"
    assert out[0]["reason"] == "money to my own new account"


def test_a_new_top_category_keeps_its_subcategory_and_both_icons():
    from pwread.guess import suggestion

    cats = [{"name": "Investments", "type": "expense", "subcategories": ["Stocks"]}]
    s = suggestion({"new": {"category": "Savings", "subcategory": "Savings account", "icon": "piggy-bank", "category_icon": "vault"}}, cats, True)
    assert s == {"category": "Savings", "subcategory": "Savings account", "parent": False, "icon": "piggy-bank", "category_icon": "vault"}
    # An icon the app cannot draw is left out; the app finds one from the name.
    s = suggestion({"new": {"category": "Investments", "subcategory": "Gold", "icon": "book"}}, cats, True)
    assert s["icon"] == "" and s["parent"] is True


def test_the_icon_list_is_the_apps():
    import json
    import pathlib

    from pwread.guess import ICONS

    web = pathlib.Path(__file__).resolve().parents[2] / "web/src/lib/p2/catIconNodes.json"
    assert ICONS == frozenset(json.loads(web.read_text()))


def test_the_row_says_which_kind_of_account():
    from pwread.guess import row_line

    assert "into my savings account" in row_line(1, {"amount_minor": 500, "account": "savings"})
    assert "from my credit card account" in row_line(1, {"amount_minor": -500, "account": "credit_card"})
