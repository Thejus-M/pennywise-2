
def test_the_phone_items_go_to_the_model_with_their_names():
    from pwread.meta import prompt_context
    t = prompt_context({"seen": [{"d": "Paneer Tikka", "a": 240}, {"d": "", "a": 1}, {"d": "Bad", "a": "x"}]})
    assert "- Paneer Tikka: 240.00" in t and "Bad" not in t
    assert prompt_context({"seen": []}) == ""
