"""Which way up a photo is: only a clear sign turns it."""
import json

import numpy as np

from pwread import home_llm, llm, normalize


def test_a_photo_with_few_words_stays_as_the_camera_says(monkeypatch):
    im = np.zeros((40, 30, 3), np.uint8)
    seen = iter([2, 0, 5, 2])
    monkeypatch.setattr(normalize, "detect_rotation", lambda i: (180, 0.28))
    monkeypatch.setattr(normalize, "_legibility", lambda i: next(seen))
    assert normalize.choose_rotation(im)[0] == 0          # 5 words upside down, 2 upright: no proof
    seen = iter([2, 40, 3, 1])
    assert normalize.choose_rotation(im)[0] == 90
    monkeypatch.setattr(normalize, "detect_rotation", lambda i: (270, 6.0))
    assert normalize.choose_rotation(im)[0] == 270
    monkeypatch.setattr(normalize, "FORCED", 180)
    assert normalize.choose_rotation(im)[0] == 180


def test_an_answer_is_told_with_its_words_and_the_reason_for_this_computer(monkeypatch):
    told = []
    monkeypatch.setattr(llm, "ON_TIMING", told.append)

    def away(*a, **k):
        home_llm.why = "busy"

    monkeypatch.setattr(home_llm, "answer", away)
    monkeypatch.setattr(llm, "_call", lambda *a, **k: llm._Reply(text='{"kind": "bill"}', stats={}))
    assert llm.generate_json("m", "q", kind="kind")["kind"] == "bill"
    assert told[0]["why"] == "busy" and json.loads(told[0]["said"]) == {"kind": "bill"}
