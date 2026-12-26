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
  '<p>Total Amount Due<br>₹ 589.00</p><button onclick="list()">View Transactions</button></app-credit-cards>'; }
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
