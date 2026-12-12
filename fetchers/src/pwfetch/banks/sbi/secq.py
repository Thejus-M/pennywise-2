"""SBI's security questions.

SBI may ask one or more of its ten security questions after the login (for
a browser it has not seen, or now and then). The owner can save answers with
the bank login (kept in the vault, sent in `hello.credentials.answers`, keyed
by the question's id below); a question with no saved answer is asked live
in the fetch sheet. Answers are never printed, logged or written to disk.
"""

from __future__ import annotations

import re

from playwright.sync_api import Error as PlaywrightError
from playwright.sync_api import Page

from . import config
from .. import guard
from ..guard import FetchError, fail

# id -> words that pick the question out of the page text (SBI's own wording
# may change a little, so each match is on a few key words, not the sentence).
QUESTIONS: dict[str, tuple[str, str]] = {
    "pet": ("What was the name of your first pet?", r"first\s+pet"),
    "car": ("What was the make and model of your first car?", r"first\s+car"),
    "teacher": ("What is the name of your favourite teacher?", r"favou?rite\s+teacher"),
    "friend": ("What is the name of your favourite childhood friend?", r"childhood\s+friend"),
    "hospital": ("What is the name of the hospital where you were born?", r"hospital\s+where"),
    "book": ("What is your favourite book or author?", r"favou?rite\s+book"),
    "school": ("What is the name of your first school?", r"first\s+school"),
    "vacation": ("What is the name of your favourite vacation destination?", r"vacation\s+destination"),
    "restaurant": ("What is the name of your favourite restaurant?", r"favou?rite\s+restaurant"),
    "maiden": ("What is your mothers maiden name?", r"maiden\s+name"),
}
INPUT = "xpath=following::input[not(@type='hidden') and not(@type='checkbox') and not(@type='radio')][1]"
SUBMIT = "button:visible:text-matches('^\\s*(submit|continue|confirm|proceed|verify)\\s*$', 'i')"
WAIT_S = 300

ANSWERS: dict[str, str] = {}


def _body(page: Page) -> str:
    try:
        return page.locator("body").inner_text(timeout=2000)
    except PlaywrightError:
        return ""


def asked(page: Page) -> list[str]:
    """The ids of the questions on the page now, in page order."""
    text = _body(page)
    found = [(m.start(), qid) for qid, (_, rx) in QUESTIONS.items() if (m := re.search(rx, text, re.I))]
    return [qid for _, qid in sorted(found)]


def _answer_for(qid: str) -> str:
    saved = (ANSWERS.get(qid) or "").strip()
    if saved:
        return saved
    if guard.ASK is None:
        raise FetchError("SBI asked a security question and no answer is saved. Add it under Banks → Change login.")
    value = guard.ASK("text", f"SBI asks: {QUESTIONS[qid][0]}", 0, WAIT_S)
    if not value or not value.strip():
        raise FetchError("No answer to the SBI security question came. Fetch again.")
    return value.strip()


def answer(page: Page) -> bool:
    """Answer the questions on the page. False when none is showing."""
    ids = asked(page)
    if not ids:
        return False
    config.status("logging-in", "Answering SBI's security question…")
    for qid in ids:
        label = page.get_by_text(re.compile(QUESTIONS[qid][1], re.I)).first
        box = label.locator(INPUT)
        if not box.count():
            fail(page, config.OUTPUT_DIR, "security-question", "SBI asked a security question I could not fill in")
        value = _answer_for(qid)
        box.fill(value)
        del value
    button = page.locator(SUBMIT).first
    if not button.count():
        fail(page, config.OUTPUT_DIR, "security-question", "SBI's security question page has no button I know")
    button.click()
    page.wait_for_timeout(2500)
    if asked(page):
        raise guard.ActionNeeded(
            "SBI did not accept the security answer. Check the saved answers under Banks → Change login."
        )
    return True
