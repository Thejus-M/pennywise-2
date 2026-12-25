"""Pictures for the fetch log: only named places after the login. Made-up pages."""
import base64

import pytest

from pwfetch import screen
from pwfetch.protocol import Cancelled


@pytest.fixture
def view(page):
    sent = []
    screen._VIEWS[id(page.context)] = {"page": page, "cdp": None, "send": lambda t, **f: sent.append({"t": t, **f})}
    page.set_content("<h1>Demo account</h1><input type=password value=secret>")
    yield page, sent
    screen._VIEWS.clear()


def test_nothing_is_kept_before_the_login(view):
    page, sent = view
    screen.keep(page, "Savings")
    screen.last(page)
    assert sent == []
    screen.logged_in(page, "Demo")
    assert sent == [{"t": "progress", "stage": "login", "msg": "Logged in to Demo.", "logged_in": True}]
    screen.keep(page, "Savings")
    assert sent[1]["keep"] == "Savings"
    assert base64.b64decode(sent[1]["jpeg_b64"]).startswith(b"\xff\xd8")


def test_a_failed_fetch_keeps_its_last_page_but_not_a_question_or_a_stop(view):
    page, sent = view
    screen.logged_in(page, "Demo")
    sent.clear()
    for exc, asked, kept in ((RuntimeError("x"), False, 1), (Cancelled("stop"), False, 0), (RuntimeError("x"), True, 0)):
        sent.clear()
        screen._ASKED = asked
        with pytest.raises(type(exc)):
            try:
                raise exc
            finally:
                screen.last(page)
        assert len(sent) == kept, (exc, asked)


def test_a_page_that_is_gone_never_stops_a_fetch(view):
    page, sent = view
    screen.logged_in(page, "Demo")
    page.close()
    screen.keep(page, "Savings")
    screen.last(page)
    assert [m["t"] for m in sent] == ["progress"]
