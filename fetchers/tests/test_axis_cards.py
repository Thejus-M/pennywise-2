"""The CARDS menu of a made-up Axis page: cards are listed, never opened."""
from pwfetch.banks.axis import cards


def test_credit_cards_are_listed_once_and_debit_cards_are_not():
    assert cards.parse([
        "4111-XXXX-XXXX-9001\nTest Credit Card\nPay bill", "5326-XXXX-XXXX-9002\nOther Credit Card",
        "4111-XXXX-XXXX-9001\nTest Credit Card", "6070-XXXX-XXXX-9003\nTest Debit Card",
        "You do not have a Debit Card with us yet. Apply",
    ]) == [{"last4": "9001", "network": "visa"}, {"last4": "9002", "network": "mastercard"}]


def test_the_menu_is_opened_and_no_card_is_clicked(page):
    page.set_content("""<a id="navList5" onclick="document.querySelector('app-cards-flyout').style.display='block'">CARDS</a>
      <app-cards-flyout style="display:none"><div class="dbcard-container" onclick="window.opened=true">
      4111-XXXX-XXXX-9001<br>Test Credit Card</div></app-cards-flyout>""")
    for _ in range(2):  # open already: not clicked again
        assert cards.list_cards(page) == [{"last4": "9001", "network": "visa"}]
    assert page.evaluate("() => window.opened") is None
