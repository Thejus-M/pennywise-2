"""SBI security questions: found on a page by key words, answered from the
saved answers, asked live when none is saved."""

from pwfetch.banks import guard
from pwfetch.banks.sbi import secq

PAGE = """<h3>Security questions</h3>
<div><label>What is the name of your first school?</label><input id="a1"></div>
<div><label>What is your mother's maiden name?</label><input id="a2"></div>
<button onclick="document.body.innerHTML='<p id=out>'+a1.value+'|'+a2.value+'</p>'">Submit</button>"""


def test_questions_are_found_and_answered(page):
    asked = []
    guard.ASK = lambda kind, prompt, digits, timeout: asked.append(prompt) or "Sharma"
    secq.ANSWERS = {"school": "KV Pune"}
    if True:  # one block, so the page fixture reads like a with
        page.set_content(PAGE)
        assert secq.asked(page) == ["school", "maiden"]
        got = secq.answer(page)
        assert got is True
        assert page.inner_text("#out") == "KV Pune|Sharma"
        assert asked == ["SBI asks: What is your mothers maiden name?"]
        assert secq.answer(page) is False
    guard.ASK = None
