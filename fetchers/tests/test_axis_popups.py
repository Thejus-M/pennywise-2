"""Axis pop-ups: offers, news and terms over the page. Made-up pages."""
import pytest

from pwfetch.banks.guard import ActionNeeded
from pwfetch.banks.axis import popups

BASE = """<html><body style="margin:0"><app-root><nav id="navList1">Accounts</nav><main id="m" style="height:900px">
<p>Balance</p></main></app-root>{}</body></html>"""
COVER = '<div id="c" style="position:fixed;inset:0;z-index:999;background:#0008"><div style="margin:200px auto;width:500px;background:#fff">{}</div></div>'


def _open(page):
    return page.locator("#c").count() > 0 and page.locator("#c").is_visible()


def test_an_offer_with_a_cross_is_closed(page):
    page.set_content(BASE.format(COVER.format(
        "<p>A new card for you</p><span class='icon-close' onclick=\"document.getElementById('c').remove()\">+</span><button onclick=\"document.title='bad'\">Apply now</button>")))
    assert popups.dismiss(page)
    assert not _open(page) and page.title() != "bad"
    page.locator("#navList1").click(timeout=2000)


def test_an_offer_without_any_button_is_taken_away(page):
    page.set_content(BASE.format(COVER.format("<p>A new card for you</p>")))
    popups.dismiss(page)
    assert not _open(page)
    assert page.locator("#m").is_visible()


def test_two_offers_one_over_the_other(page):
    two = COVER.format("<p>One</p>") + COVER.format("<p>Two is here</p>").replace('id="c"', 'id="d"')
    page.set_content(BASE.format(two))
    popups.dismiss(page)
    assert not _open(page) and page.locator("#d").count() == 0


def test_what_is_no_offer_stays(page):
    for inside in ("<p>Enter the code</p><input type='tel'>", "", "Loading…"):
        page.set_content(BASE.format(COVER.format(inside)))
        assert popups.dismiss(page) == []
        assert _open(page), inside
    # The page itself can be fixed to the window.
    page.set_content("<html><body><div id='c' style='position:fixed;inset:0'><nav id='navList1'>Accounts</nav><main>Balance</main></div></body></html>")
    assert popups.dismiss(page) == [] and _open(page)


NEWS = """<div class="cdk-overlay-container" style="position:fixed;inset:0;z-index:1000"><div class="cdk-overlay-backdrop" style="position:absolute;inset:0"></div>
<div class="cdk-overlay-pane"><mat-dialog-container role="dialog" style="display:block;position:absolute;left:300px;top:100px;width:500px;height:500px;background:#fff">
<h2>What is new</h2><p>Your login can be blocked after too many attempts. Your account is locked by you at any time.</p>
<button onclick="document.title='no'">I Do Not agree</button><button onclick="document.title='yes'">I Agree &amp; Accept</button>
</mat-dialog-container></div></div>"""
SHADOW = """<offer-box></offer-box><div id="shade" style="position:fixed;inset:0;z-index:5000;background:#000a"></div><script>
const h = document.querySelector('offer-box'), r = h.attachShadow({mode: 'open'});
r.innerHTML = `<div style="position:fixed;left:250px;top:150px;width:700px;height:400px;z-index:6000;background:#fff">
<img alt="" style="width:600px;height:300px"><button onclick="document.title='booked'">Book FD</button><span style="position:absolute;right:-10px;top:-10px">x</span></div>`;</script>"""
CORNER = """<div id="corner" style="position:fixed;left:0;bottom:0;width:300px;height:250px;z-index:5001;background:#fdd"><iframe style="width:290px;height:200px"></iframe></div>"""


def test_all_three_go_and_nothing_is_pressed(page):
    """An offer over the news with terms, and a box in the corner, as Axis shows them on one day."""
    page.set_content(BASE.format(NEWS + SHADOW + CORNER))
    popups.dismiss(page)
    for gone in ("offer-box", "#shade", "#corner", "mat-dialog-container", ".cdk-overlay-backdrop"):
        assert page.locator(gone).count() == 0, gone
    assert page.title() == ""
    page.locator(".cdk-overlay-container").evaluate_all("els => els.forEach(e => { if (!e.children.length) e.style.pointerEvents = 'none'; })")
    page.locator("#navList1").click(timeout=2000)


def test_a_late_offer_does_not_stop_a_click(page):
    page.set_content(BASE.format("<script>setTimeout(() => document.body.insertAdjacentHTML('beforeend', "
                                 "`<div id='c' style='position:fixed;inset:0;z-index:99;background:#fff'>An offer</div>`), 0)</script>"))
    page.wait_for_timeout(100)
    popups.click(page, page.locator("#navList1"))
    assert page.locator("#c").count() == 0


def test_a_lock_counts_only_on_the_login_page(page):
    lock = '<div role="dialog" aria-modal="true" style="position:fixed;left:200px;top:200px;width:400px;height:200px"><p>Your account is locked.</p><button>OK</button></div>'
    page.set_content("<html><body><input id='custid'>" + lock + "</body></html>")
    with pytest.raises(ActionNeeded, match="on its login page"):
        popups.dismiss(page)
    page.set_content("<html><body><input id='custid'>" + COVER.format("<p>Your account is locked.</p>") + "</body></html>")
    with pytest.raises(ActionNeeded, match="on its login page"):
        popups.dismiss(page)
    page.set_content(BASE.format(lock))
    popups.dismiss(page)


GUIDE = """<h2>Discover What's New!</h2><p>THREAT KYC expired / account blocked / card freeze. Your session has expired is a trick.</p>
<{0} onclick="document.title='no'">I Do Not agree</{0}><{0} onclick="document.title='yes'">I Agree &amp; Accept</{0}>"""
BOX = "position:fixed;left:300px;top:100px;width:500px;height:500px;background:#fff"


@pytest.mark.parametrize("html", [
    # A Bootstrap box without its "show" class, with a header and a footer of its own.
    f'<div class="modal in" style="display:block;position:fixed;inset:0;background:#000a"><header>New</header>{GUIDE.format("button")}<footer>.</footer></div>',
    # Plain boxes: the answers are no real buttons, the parent is not fixed.
    f'<app-news><section style="{BOX}">{GUIDE.format("div")}</section></app-news>',
    # The bank's dialog.
    f'<div class="cdk-overlay-container"><div class="cdk-overlay-backdrop" style="position:fixed;inset:0"></div><div class="cdk-global-overlay-wrapper"><div class="cdk-overlay-pane" style="{BOX}"><mat-dialog-container role="dialog" style="display:block">{GUIDE.format("button")}</mat-dialog-container></div></div></div>',
    f'<news-box></news-box><script>document.querySelector("news-box").attachShadow({{mode:"open"}}).innerHTML = `<div style="{BOX}">{GUIDE.format("button")}</div>`</script>',
])
@pytest.mark.parametrize("code_box", ["", '<input class="designotp">'])
def test_the_terms_box_goes_however_it_is_built(page, html, code_box):
    """Also while the code box of the login is still closing: "account blocked" is advice there."""
    page.set_content(BASE.format(html + code_box))
    popups.dismiss(page)
    assert "What's New" not in page.locator("body").inner_text()
    assert page.locator("news-box").count() == 0
    assert page.title() == ""
    page.locator("#navList1").click(timeout=2000)


def test_a_box_that_comes_late_goes_while_waiting(page):
    page.set_content(BASE.format("<b id='sum' hidden>Balance</b><script>setTimeout(() => document.body.insertAdjacentHTML('beforeend', "
                                 f"`<div id='c' style='{BOX}'>{GUIDE.format('button')}</div>`), 300);"
                                 "setInterval(() => { if (!document.querySelector('#c')) document.querySelector('#sum').hidden = performance.now() < 1500; }, 100)</script>"))
    page.wait_for_timeout(500)
    popups.wait_for(page, page.locator("#sum"), 12000)
    assert page.locator("#c").count() == 0 and page.title() == ""


def test_a_terms_box_inside_the_routed_page_leaves_that_page(page):
    box = f'<div style="{BOX}">{GUIDE.format("button")}</div>'
    page.set_content(f"<html><body><app-root><main><div id='routed'><p>Balance and rows</p><app-x>{box}</app-x></div></main></app-root></body></html>")
    popups.dismiss(page)
    text = page.locator("body").inner_text()
    assert "Balance and rows" in text and "What's New" not in text
    assert page.title() == ""


@pytest.mark.parametrize("words", [
    "You have exceeded the maximum number of attempts.", "Your access has been blocked.", "Internet Banking is locked for 24 hours."])
def test_a_lock_is_seen_during_the_login_also_without_its_fields(page, words, monkeypatch):
    html = f"<html><body><div role='dialog' aria-modal='true' style='position:fixed;left:200px;top:200px;width:400px;height:200px'><p>{words}</p><button>OK</button></div></body></html>"
    monkeypatch.setattr(popups, "logging_in", True)
    page.set_content(html)
    with pytest.raises(ActionNeeded, match="on its login page"):
        popups.dismiss(page)
    monkeypatch.setattr(popups, "logging_in", False)
    page.set_content(html)
    popups.dismiss(page)


@pytest.mark.parametrize("html", [
    # Over the page, but not fixed to the window.
    '<div style="position:absolute;z-index:9;inset:40px;background:#fff">{}</div>',
    # A plain part of the page.
    '<section>{}</section>',
])
def test_a_terms_box_never_takes_the_page_beside_it(page, html):
    page.set_content(f"<html><body><app-root><main><div class='routed'><p>Balance and rows</p>{html.format(GUIDE.format('button'))}</div></main></app-root></body></html>")
    popups.dismiss(page)
    text = page.locator("body").inner_text()
    assert "Balance and rows" in text and "I Agree" not in text and page.title() == ""


def test_advice_on_the_login_page_is_no_lock_and_a_consent_is_never_answered(page, monkeypatch):
    monkeypatch.setattr(popups, "logging_in", True)
    advice = "Beware of calls that say your NetBanking access will be blocked. Never share the code."
    page.set_content(
        "<html><body><p>Welcome</p><div role='dialog' aria-modal='true' style='position:fixed;inset:60px;background:#fff'>"
        f"<p>{advice}</p><button onclick=\"document.title='pressed'\">Cancel</button>"
        "<button onclick=\"document.title='pressed'\">I Accept</button></div></body></html>")
    popups.dismiss(page)
    assert page.title() == "" and advice not in page.locator("body").inner_text()
