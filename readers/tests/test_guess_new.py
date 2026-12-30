from pwread.guess import build_prompt, parse_results

CATS = [{"name": "Investments", "type": "expense", "subcategories": ["Stocks"]}, {"name": "Salary", "type": "income", "subcategories": []}]


def test_a_new_subcategory_and_a_new_top_category_are_kept():
    rows = [{"id": "a", "amount_minor": -500000, "upi": "nippon@hdfc"}, {"id": "b", "amount_minor": -9000}, {"id": "c", "amount_minor": -100}]
    assert 'UPI ID: "nippon@hdfc"' in build_prompt(rows, CATS)
    text = '{"results":[{"i":1,"category":"Investments","why":"SIP","new":{"category":"Investments","subcategory":"Mutual funds","icon":"Piggy Bank"}},' \
           '{"i":2,"category":"","new":{"category":"Pets","subcategory":"Food","icon":"paw"}},' \
           '{"i":3,"category":"Investments","new":{"category":"Investments","subcategory":"stocks"}}]}'
    r = parse_results(text, rows, CATS)
    assert r[0]["category"] == "Investments" and r[0]["suggest"] == {"category": "Investments", "subcategory": "Mutual funds", "parent": True, "icon": "piggy-bank"}
    assert r[1]["suggest"] == {"category": "Pets", "subcategory": "", "parent": False, "icon": "paw"}
    assert "suggest" not in r[2]
