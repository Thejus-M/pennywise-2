"""The way to the SBI credit card: home, the CREDIT CARDS tile, the card, View Transactions. Made-up pages
with the parts of SBI's own."""
import pytest

from pwfetch.banks.guard import FetchError
from pwfetch.banks.sbi import card, card_yono

HOME = """<app-relationship-cards><div class="card credit-card"><span class=title>MY INSURANCE</span></div></app-relationship-cards>
<div style="height:2500px"></div>
<app-relationship-cards><div class="card carousel-cards credit-card"><span class=title>CREDIT CARDS</span>
 <div class=card-content onclick="card()"><p>Total Available Limit</p><p>₹ 5,000.00</p></div>
 <a role=link onclick="card()">View Details</a></div></app-relationship-cards>"""
PAGE = """<div id=app>%s</div><script>
const app = document.getElementById('app'); let asked = 0; window.faces = 0;
const FACE = '<div class="cc-card active" style="width:200px;height:90px" onclick="face()">XXXX XXXX XXXX 4321<br>₹ 700.00<br>Current Outstanding as on 05 NOV 2026</div>';
function home() { app.innerHTML = window.HOME; }
function card() { app.innerHTML = '<app-credit-cards><h1>My Credit Card</h1>' + FACE +
  '<p>Total Amount Due<br>₹ 413.00</p><button onclick="list()">View Transactions</button></app-credit-cards>'; }
function face() { window.faces++; if (app.querySelector('app-cc-transaction-history')) load(); }
function list() { app.innerHTML = '<app-credit-cards><app-cc-transaction-history>' + FACE + '<div id=rows></div></app-cc-transaction-history></app-credit-cards>'; load(); }
function load() { asked++; const n = asked; setTimeout(() => { const r = document.getElementById('rows');
  if (n < window.GOOD) r.innerHTML = window.BOX ? '<app-error-pop-up style="display:block">Sorry! You cannot avail this service. Ref 998877<button onclick="this.parentNode.remove()">Okay</button></app-error-pop-up>' : '';
  else r.innerHTML = '<app-transaction-columns><table><tbody><tr><td>03 Nov 2026</td><td>DEMO SHOP</td><td class=negative>₹ 45.00</td></tr></tbody></table></app-transaction-columns>'; }, 300); }
</script>"""


def show(page, start, good=1, box=False):
    page.set_content(PAGE % "")
    page.evaluate("([h, g, b]) => { window.HOME = h; window.GOOD = g; window.BOX = b; }", [HOME, good, box])
    if start == "home":
        page.evaluate("home()")
    else:
        page.evaluate("""app.innerHTML = '<img class="overview_back_button overview_back_button_home" alt=home style="width:20px;height:20px" onclick="home()"><p>Savings</p>'""")


@pytest.mark.parametrize("start", ["home", "savings"])
def test_the_tile_the_card_and_its_list(page, start):
    show(page, start)
    said = []
    got = card_yono.open_card(page.context, page, lambda s, m: said.append(m))
    assert got is page and "My Credit Card" in page.locator("body").inner_text()
    read = card.read_card(page, lambda s, m: said.append(m))
    assert page.evaluate("window.faces") == 1, "the card itself is clicked"
    assert [(r.iso, r.amount) for r in read.billed] == [("2026-11-03", -45.0)] and read.last4 == "4321"
    assert "Going to the credit card on the SBI home page…" in said
    assert "Opening the transactions of the SBI card…" in said


@pytest.mark.parametrize("box", [True, False])
def test_a_list_that_does_not_come_is_asked_for_again(page, box, monkeypatch):
    monkeypatch.setattr(card, "LIST_WAIT_MS", 900)
    show(page, "home", good=2, box=box)
    card_yono.open_card(page.context, page)
    read = card.read_card(page)
    assert len(read.billed) == 1


def test_the_words_of_the_bank_are_in_the_error_without_numbers(page, monkeypatch):
    monkeypatch.setattr(card, "LIST_WAIT_MS", 900)
    monkeypatch.setattr(card, "LIST_TRIES", 2)
    show(page, "home", good=99, box=True)
    card_yono.open_card(page.context, page)
    with pytest.raises(FetchError) as e:
        card.read_card(page)
    assert "Sorry! You cannot avail this service. Ref ••••••" in e.value.message


def test_an_empty_list_without_a_word_from_sbi_ends_nothing(page, monkeypatch):
    """No payment in this period: what comes next looks at the other periods."""
    monkeypatch.setattr(card, "LIST_WAIT_MS", 400)
    monkeypatch.setattr(card, "LIST_TRIES", 2)
    show(page, "home", good=99, box=False)
    card_yono.open_card(page.context, page)
    said = []
    assert card.open_transactions(page, lambda s, m: said.append(m)) is True
    assert said[-1].startswith("The list of the SBI card stayed empty")


def test_the_tile_may_open_the_card_site_in_this_tab(page, monkeypatch):
    monkeypatch.setattr(card_yono, "OPEN_POLLS", 6)
    show(page, "home")
    monkeypatch.setattr(card_yono, "CARD_HOST", __import__("re").compile("card-site"))
    page.evaluate("window.card = () => { location.hash = 'card-site'; }")
    assert card_yono._from_home(page, lambda m: None) is True


EYE = """<img alt=Show tabindex=0 style="width:9px;height:9px" onclick="setTimeout(() => {
 document.querySelector('.now').textContent='₹ 9,300.00'; document.querySelector('.owed').textContent='₹ 700.00' }, 700)">"""


def test_the_limit_is_behind_the_eye_of_the_tile(page):
    show(page, "home")
    hidden = HOME.replace("CREDIT CARDS</span>", "CREDIT CARDS " + EYE + "</span>").replace(
        "<p>₹ 5,000.00</p>", "<p class=now>₹XXXX.xx</p><span>Total O/S:</span> <span class=owed>₹XXXX.xx</span>")
    page.evaluate("h => { window.HOME = h; home(); }", hidden)
    tile, said = {}, []
    card_yono.open_card(page.context, page, lambda s, m: said.append(m), tile)
    assert tile == {"available_limit": "₹ 9,300.00", "total_outstanding": "₹ 700.00"}
    assert "Showing the limit of the SBI card…" in said
    assert "My Credit Card" in page.locator("body").inner_text(), "and the card opens as before"


def test_the_tile_gives_no_limit_that_it_does_not_say():
    assert "credit_limit_total" not in card_yono.tile_figures("Total Available Limit ₹ 8,300.00 Total O/S: ₹ 700.00"), \
        "a waiting payment of ₹1,000 would make a wrong limit look exact"
    assert card_yono.tile_figures("Total Available Limit ₹XXXX.xx Total O/S: ₹XXXX.xx") == {}
    assert "total_outstanding" not in card_yono.tile_figures("Total Available Limit ₹ 9,300.00 Total O/S: ₹ 700.00 CR")


def test_two_cards_share_the_tile_so_it_gives_no_limit(page):
    face = "<div class=cc-card>XXXX XXXX XXXX %s<br>₹ 700.00<br>05 NOV 2026</div>"
    page.set_content(face % "4321" + face % "4321")
    assert card_yono.one_card(page), "a carousel can hold the same card twice"
    page.set_content(face % "4321" + face % "8765")
    assert not card_yono.one_card(page)
    page.set_content("<p>No card shows yet</p>")
    assert not card_yono.one_card(page)


@pytest.mark.parametrize("eye", [
    "tabindex=0 onkeydown=\"if (event.key === 'Enter') show()\"",          # the click does nothing
    "style='pointer-events:none' onclick='show()'",                       # something is over it
])
def test_an_eye_that_ignores_the_click_is_asked_in_another_way(page, eye):
    page.set_content(f"""<app-relationship-cards><div class="card credit-card"><span class=title>CREDIT CARDS <img alt=Show {eye}
      width=9 height=9></span><p>Total Available Limit</p><p id=now>₹XXXX.xx</p><span>Total O/S:</span> <span id=owed>₹XXXX.xx</span></div>
      </app-relationship-cards>""")
    page.evaluate("window.show = () => { now.textContent = '₹9,300'; owed.textContent = '₹ 700.5'; }")
    got = card_yono._read_tile(page, page.locator(card_yono.TILE).first, lambda m: None)
    assert got == {"available_limit": "₹ 9,300", "total_outstanding": "₹ 700.5"}


def test_a_tile_that_stays_closed_says_so_without_a_number(page):
    page.set_content("""<app-relationship-cards><div class="card credit-card"><span class=title>CREDIT CARDS <img alt=Show width=9
      height=9></span><p>Total Available Limit</p><p>₹XXXX.xx</p><p>Offer 1234</p></div></app-relationship-cards>""")
    said = []
    assert card_yono._read_tile(page, page.locator(card_yono.TILE).first, said.append) == {}
    assert "did not show the limit" in said[-1] and "1234" not in said[-1]


def test_the_limit_of_the_services_page(page):
    """The real parts: the services of the card, and "View All". Nothing on the page behind it is clicked."""
    show(page, "home")
    page.evaluate("""() => { window.blocked = 0;
      window.card = () => { app.innerHTML = '<app-credit-cards><cc-card-services><a class="cc-viewAllPara" onclick="viewAll()">View All</a><p>Block &amp; Reissue Card</p></cc-card-services></app-credit-cards>'; };
      window.viewAll = () => setTimeout(() => { app.innerHTML = '<p>Looking for a higher credit limit?</p><p>Cash Limit</p><p>₹ 5,000.00</p>'
        + '<p>Total Credit Limit</p><p>₹ 50,000.00</p><p>Available Credit Limit</p><p>₹ 43,000.00</p><button onclick="blocked++">Block Card</button>'; }, 800); }""")
    said = []
    got = card_yono.limit_of_services(page, said.append)
    assert got == {"credit_limit_total": "₹ 50,000.00", "available_limit": "₹ 43,000.00"}
    assert page.evaluate("window.blocked") == 0


def test_a_limit_that_is_not_sure_is_no_limit():
    f = card_yono.limits_in
    assert f("Credit Limit : ₹50,000") == {"credit_limit_total": "₹ 50,000"}
    assert f("Domestic transaction limit ₹ 20,000 Daily limit ₹ 9,000 Cash limit ₹ 5,000") == {}
    assert f("Credit limit ₹ 50,000 ... Credit limit ₹ 70,000") == {}
    assert f("Looking for a higher credit limit? Click here") == {}


@pytest.mark.parametrize("faces, all_owed, uses", [
    (1, "₹ 900", True), (2, "₹ 700.50", False),
    (0, "₹ 700.50", False),   # the tile owes what this card owes: the other card can owe nothing
    (0, "₹ 900", False), (0, "", False)])
def test_the_tile_is_this_cards_only_when_the_page_says_so(page, monkeypatch, faces, all_owed, uses):
    page.set_content("".join(f"<div class=cc-card>XXXX 900{i}</div>" for i in range(faces)) + "<p>Card</p>")
    monkeypatch.setattr(card_yono, "limit_of_services", lambda p, say: {})
    said = []
    tile = {"available_limit": "₹ 9,300", "total_outstanding": all_owed}
    got = card_yono.limits_of(page, tile, {"total_outstanding": "₹700.50"}, said.append)
    assert (got.get("available_limit") == "₹ 9,300") is uses
    assert bool(said) is not uses, "a limit that is left out is said"


def test_the_services_page_is_asked_also_when_no_face_is_drawn(page, monkeypatch):
    page.set_content("<p>Statement list</p>")
    monkeypatch.setattr(card_yono, "limit_of_services", lambda p, say: {"credit_limit_total": "₹ 50,000", "available_limit": "₹ 43,000"})
    assert card_yono.limits_of(page, {}, {}, print) == {"credit_limit_total": "₹ 50,000", "available_limit": "₹ 43,000"}
    # The card page printed it: nothing more is opened.
    monkeypatch.setattr(card_yono, "limit_of_services", lambda p, say: 1 / 0)
    assert card_yono.limits_of(page, {}, {"credit_limit_total": "₹ 50,000"}, print) == {}


@pytest.mark.parametrize("after", [
    "document.querySelector('.title').textContent = 'CREDIT CARDS (01)'",                     # the title counts the cards
    "document.querySelector('.title').className = 'heading'",                                 # the title is drawn anew
    "document.querySelector('.credit-card').className = 'card open'",                         # the tile is
])
def test_the_tile_is_read_also_when_the_open_eye_changes_it(page, monkeypatch, after):
    """26-Dec: the figures were on the screen, but the tile was looked for by its old title."""
    page.set_content("""<app-relationship-cards><div class="card credit-card"><span class=title>CREDIT CARDS <img alt=Show onclick="show()"
      width=9 height=9></span><p>Total Available Limit</p><p id=now>₹XXXX.xx</p><span>Total O/S:</span> <span id=owed>₹XXXX.xx</span>
      <a>View Details</a></div></app-relationship-cards>
      <app-relationship-cards><div class="card"><p>Savings limit ₹ 1.00</p></div></app-relationship-cards>""")
    page.evaluate("after => { window.show = () => { now.textContent = '₹ 9,300'; owed.textContent = '₹ 700.5'; eval(after); } }", after)
    said = []
    got = card_yono._read_tile(page, page.locator(card_yono.TILE).first, said.append)
    assert (got["available_limit"], got["total_outstanding"]) == ("₹ 9,300", "₹ 700.5")
    assert said[-1] == "The SBI card tile shows the limit."


@pytest.mark.parametrize("count, uses", [("01", True), ("02", False)])
def test_the_tile_counts_the_cards_when_the_card_page_draws_none(page, monkeypatch, count, uses):
    page.set_content("<p>Statement list</p>")
    monkeypatch.setattr(card_yono, "limit_of_services", lambda p, say: {})
    tile = card_yono.tile_figures(f"CREDIT CARDS ({count}) Total Available Limit ₹ 9,300 Total O/S: ₹ 900")
    got = card_yono.limits_of(page, tile, {"total_outstanding": "₹700.50"}, print)
    assert got == ({"available_limit": "₹ 9,300"} if uses else {})
