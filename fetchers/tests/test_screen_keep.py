"""Pictures for the fetch log: only named places after the login. Made-up pages."""
import base64

import pytest

from pwfetch import screen
from pwfetch.protocol import Cancelled


@pytest.fixture
def view(page):
    sent = []
    screen._VIEWS[id(page.context)] = {"page": page, "cdp": None, "send": lambda t, **f: sent.append({"t": t, **f})}
    page.set_content("<h1>Demo account</h1><input name=search value=tea>")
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


@pytest.mark.parametrize("html", [
    "<h1>Demo account</h1><input type=password>",
    "<label>Customer ID<input name=customerId value=12345></label>",
    "<input autocomplete=one-time-code>",
    "<p>Your session has expired.</p>",
    "<p>Please enter the OTP that we sent</p><input name=a>",
    "<p>Scan this QR with the app</p>",
    "<h1>Demo account</h1><iframe srcdoc='<input type=password>'></iframe>",
])
def test_a_login_or_code_page_after_the_login_is_never_kept(view, html):
    page, sent = view
    screen.logged_in(page, "Demo")
    sent.clear()
    page.set_content(html)
    page.wait_for_timeout(100)
    screen.keep(page, "Savings")
    screen.last(page)
    assert sent == []


def test_a_login_address_is_never_kept_and_a_field_is_covered(view):
    page, sent = view
    screen.logged_in(page, "Demo")
    sent.clear()
    page.route("**/*", lambda r: r.fulfill(body="<h1>Welcome</h1>", content_type="text/html"))
    page.goto("https://bank.example/app/login?x=1")
    screen.last(page)
    assert sent == []
    page.goto("https://login.bank.example/app/accounts")  # only the path counts, not the host
    screen.last(page)
    assert len(sent) == 1
