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


def test_a_failed_fetch_keeps_its_last_page_but_not_a_stop(view):
    page, sent = view
    screen.logged_in(page, "Demo")
    sent.clear()
    for exc, asked, kept in ((RuntimeError("x"), False, 1), (Cancelled("stop"), False, 0), (RuntimeError("x"), True, 1)):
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


def test_a_failed_login_shows_the_page_but_never_what_was_typed_or_a_code(view):
    page, sent = view
    red = "background:#f00;color:#f00;border:0;width:300px;height:60px;display:block"
    page.set_content(
        f"<body style='margin:0;background:#fff'><h1>Your login is locked</h1><input type=password value=secret style='{red}'>"
        f"<input name=otp value=123456 style='{red}'><canvas style='{red}'></canvas><img id=captchaImg alt=x style='{red}'>"
        f"<div contenteditable style='{red}'>typed</div>"
        # A code in a box, a code in letters, a code as a background, a picked value.
        f"<div class='captcha-box'><img alt=x style='{red}'></div><span id=txtCaptcha style='{red}'>K7P2</span>"
        f"<div class='qr-container' style='{red}'></div><select style='{red}'><option>me</option></select>")
    with pytest.raises(RuntimeError):
        try:
            raise RuntimeError("locked")
        finally:
            screen.last(page)
    assert [(m["t"], m["keep"], m["failed"]) for m in sent] == [("screen", "Where it stopped", True)]
    reds = page.evaluate("""async (b64) => {
        const im = new Image(); im.src = 'data:image/jpeg;base64,' + b64; await im.decode();
        const c = document.createElement('canvas'); c.width = im.width; c.height = im.height;
        const x = c.getContext('2d'); x.drawImage(im, 0, 0);
        const d = x.getImageData(0, 0, c.width, c.height).data; let n = 0;
        for (let i = 0; i < d.length; i += 4) if (d[i] > 200 && d[i + 1] < 60 && d[i + 2] < 60) n++;
        return n; }""", sent[0]["jpeg_b64"])
    assert reds == 0


def test_every_change_of_the_page_is_kept_and_the_way_in_only_as_login(view, monkeypatch):
    page, sent = view
    monkeypatch.setattr(screen, "CHANGE_GAP_S", 0.0)
    v = screen._view(page)
    seen = []

    def turn(html, new=True):
        page.set_content(html)
        v["new"] = new
        sent.clear()
        screen.changed(page)
        seen.append([('login' if m.get('login') else 'open') for m in sent])

    turn("<title>Log in</title><h1>One</h1>")  # before the login
    screen.logged_in(page, "Demo")
    turn("<title>Accounts</title><h1>One</h1> 10:20:31")
    assert sent[0]["keep"] == "Accounts"
    turn("<title>Accounts</title><h1>One</h1> 10:20:59")  # only the clock
    turn("<h1>Two</h1>", new=False)  # the browser saw no change
    turn("<h1>Two</h1>")
    turn("<p>Please enter the OTP that we sent</p><input name=a>")
    screen.asked()
    turn("<h1>Three</h1>")  # the bank asks something
    assert screen._ASKED, "a picture must not say that the question is over"
    screen.logged_in(page, "Demo")
    turn("<h1>Three</h1>")
    v["n"] = screen.CHANGES
    turn("<h1>Four</h1>")
    way, own = ['login'], ['open']
    assert seen == [way, own, [], [], own, way, way, own, []]
    screen.asked()
    v["login_n"] = screen.LOGIN_CHANGES
    turn("<h1>Five</h1>")
    assert seen[-1] == []


def test_a_wait_of_the_fetch_looks_at_the_page_and_its_live_view_says_it_is_new(page, monkeypatch):
    monkeypatch.setattr(screen, "CHANGE_GAP_S", 0.0)
    monkeypatch.setattr(type(page), "wait_for_timeout", type(page).wait_for_timeout)
    sent = []
    page.set_content("<title>Demo bank</title><h1>Start</h1>")
    screen.attach(page, lambda t, **f: sent.append({"t": t, **f}))
    try:
        screen.logged_in(page, "Demo")
        page.evaluate("document.querySelector('h1').textContent = 'Savings'")
        for _ in range(20):
            page.wait_for_timeout(100)
        kept = [m for m in sent if m.get("keep")]
        assert len(kept) == 1 and kept[0]["keep"] == "Demo bank"
    finally:
        screen._VIEWS.clear()


def test_a_stop_while_a_picture_is_taken_ends_the_fetch():
    """The stop is an exception that a signal raises at any line, one time only."""
    from pwfetch.protocol import Cancelled

    class Page:
        url = "https://bank.example"
        context = object()
        frames = []

        def screenshot(self, **kw):
            raise Cancelled("cancelled")

    page = Page()
    view = {"page": page, "in": True, "new": True, "send": lambda *a, **kw: None}
    screen._ASKED = False
    with pytest.raises(Cancelled):
        screen._shot(view, page, "Savings")
    assert screen._shot(view, page, "Where it stopped", failed=True, ending=True) is False, "the log out still comes"


def test_no_broad_except_can_take_a_stop():
    assert not issubclass(Cancelled, Exception), "a Stop comes one time only"
