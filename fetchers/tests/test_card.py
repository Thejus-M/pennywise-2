"""What the SBI Card reader makes of the statement lines and bill wordings
the site prints. No browser and no network: every test is a string in and a
row or a figure out.

    .venv/bin/python -m unittest discover -s tests
"""
import unittest

from pwfetch.banks.sbi import card
from pwfetch.banks.sbi.card import CardTxn


class DatesAndAmounts(unittest.TestCase):
    def test_the_date_formats_the_card_prints(self):
        for text, expected in (("05 Nov 25", "2025-11-05"), ("05 Nov 2025", "2025-11-05"),
                               ("5 November 2025", "2025-11-05"), ("05/11/2025", "2025-11-05"),
                               ("05-11-2025", "2025-11-05"), ("05-Nov-2025", "2025-11-05"),
                               ("05 Nov, 2025", "2025-11-05"), ("2025-11-05", "2025-11-05")):
            self.assertEqual(card.parse_date(text), expected, text)

    def test_an_unreadable_date_is_none(self):
        self.assertIsNone(card.parse_date("Statement period"))

    def test_d_is_money_out_and_c_is_money_in(self):
        self.assertEqual(card.parse_amount("1,234.00", "D"), (-1234.0, "marker"))
        self.assertEqual(card.parse_amount("1,234.00", "C"), (1234.0, "marker"))
        self.assertEqual(card.parse_amount("1,234.00", "Dr"), (-1234.0, "marker"))
        self.assertEqual(card.parse_amount("₹1,234.00", "C.R."), (1234.0, "marker"))

    def test_a_printed_sign_wins_and_is_read_before_the_currency_mark(self):
        # YONO prints "- ₹ 104.19": the minus comes before the rupee sign.
        self.assertEqual(card.parse_amount("- ₹ 104.19"), (-104.19, "sign"))
        self.assertEqual(card.parse_amount("+ ₹ 500.00"), (500.0, "sign"))

    def test_an_unmarked_amount_is_a_spend(self):
        self.assertEqual(card.parse_amount("99.50", ""), (-99.5, "assumed"))

    def test_a_payment_received_is_money_in_without_a_marker(self):
        self.assertEqual(card.parse_amount("5,000.00", "", "PAYMENT RECEIVED - THANK YOU"), (5000.0, "text"))

    def test_a_date_is_not_money(self):
        self.assertIsNone(card._MONEY_RE.fullmatch("05 NOV 2026"))
        self.assertIsNone(card._MONEY_RE.fullmatch("2026"))
        self.assertTrue(card._MONEY_RE.fullmatch("₹ 1234.56"))
        self.assertTrue(card._MONEY_RE.fullmatch("- ₹ 104.19"))


class StatementLines(unittest.TestCase):
    def test_a_statement_line(self):
        row = card._parse_line("05 Nov 25   AMAZON PAY INDIA PVT LTD   1,234.00  D")
        self.assertEqual((row.iso, row.description, row.amount), ("2025-11-05", "AMAZON PAY INDIA PVT LTD", -1234.0))

    def test_a_credit_line(self):
        row = card._parse_line("02 Nov 25  PAYMENT RECEIVED - THANK YOU  5,000.00 C")
        self.assertEqual((row.iso, row.amount), ("2025-11-02", 5000.0))

    def test_a_rupee_sign_and_tab_separated_cells(self):
        row = card._parse_line("12/10/2025\tSWIGGY BANGALORE\t₹ 345.60\tD".replace("\t", "  "))
        self.assertEqual((row.iso, row.description, row.amount), ("2025-10-12", "SWIGGY BANGALORE", -345.6))

    def test_totals_and_headers_are_not_rows(self):
        for line in ("Total Amount Due 2,000.00", "Statement Date 02 Nov 2025", "Date Description Amount",
                     "", "   "):
            self.assertIsNone(card._parse_line(line), line)

    def test_rows_are_deduped_on_date_description_and_amount(self):
        rows = [card._parse_line("05 Nov 25  SWIGGY  100.00 D")] * 2
        self.assertEqual(len(card._dedupe(rows)), 1)


DASHBOARD = """
My SBI Card
SimplySAVE SBI Card
XXXX XXXX XXXX 7002
Total Outstanding
₹ 12,345.67
Total Amount Due
₹ 2,000.00
Minimum Amount Due
₹ 300.00
Payment Due Date
05 Nov 2025
Statement Date
14 Oct 2025
Unbilled Transactions
₹ 1,200.00
Available Credit Limit
₹ 90,000.00
Total Credit Limit
₹ 1,00,000.00
"""


class Summary(unittest.TestCase):
    def setUp(self):
        self.summary = card.summary_from_text(DASHBOARD)

    def test_the_card_is_identified(self):
        self.assertEqual(self.summary["last4"], "7002")
        self.assertIn("SimplySAVE", self.summary["name"])  # a named card keeps its name

    def test_the_figures_keep_the_wording_the_page_printed(self):
        self.assertEqual(self.summary["total_outstanding"], "₹ 12,345.67")
        self.assertEqual(self.summary["upcoming_payment_due"], "₹ 2,000.00")
        self.assertEqual(self.summary["unbilled_amount"], "₹ 1,200.00")
        self.assertEqual(self.summary["available_limit"], "₹ 90,000.00")
        self.assertEqual(self.summary["credit_limit_total"], "₹ 1,00,000.00")

    def test_the_available_limit_is_not_read_as_the_total(self):
        self.assertNotEqual(self.summary["credit_limit_total"], self.summary["available_limit"])

    def test_the_due_date_is_handed_over_in_the_wording_txdb_parses(self):
        self.assertEqual(self.summary["due_text"], "Due on 05 Nov 2025")
        self.assertEqual(self.summary["billing_cycle"], "14th of every month")
        self.assertEqual(self.summary["payment_status"], "AMOUNT DUE")

    def test_a_paid_card_says_no_dues(self):
        summary = card.summary_from_text("Total Amount Due\n₹ 0.00\nTotal Outstanding\n₹ 0.00")
        self.assertEqual(summary["payment_status"], "NO DUES")


YONO_CARD = """Credit Cards
My Credit Card
Linked Cards
RuPay
XXXX XXXX XXXX 7001
₹ 1234.56
Current Outstanding as on 05 NOV 2026
Statement Details - Generated on 03 NOV 2026
Account Overview
Due Date
21 NOV 2026
Minimum Amount Due
₹ 413.00
Total Amount Due
₹ 413.00
Pay Now
Schedule Payments
View Transactions
Looking for a higher credit limit?
Click here to check your eligibility
"""


class YonoCardPage(unittest.TestCase):
    def setUp(self):
        self.summary = card.summary_from_text(YONO_CARD)

    def test_the_card_is_identified(self):
        self.assertEqual(self.summary["last4"], "7001")
        self.assertEqual(self.summary["network"], "RUPAY")

    def test_a_card_the_bank_does_not_name_gets_no_name(self):
        # The widget draws the network as a mark and knows it is a card;
        # "Rupay Credit Card" only pushed the ••7001 out of sight.
        self.assertEqual(self.summary["name"], "")

    def test_the_outstanding_is_read_from_the_line_above_its_label(self):
        self.assertEqual(self.summary["total_outstanding"], "₹ 1234.56")

    def test_the_amounts_due_are_read_from_the_line_below_theirs(self):
        self.assertEqual(self.summary["upcoming_payment_due"], "₹ 413.00")
        self.assertEqual(self.summary["minimum_due"], "₹ 413.00")
        self.assertEqual(self.summary["last_statement_amount"], "₹ 413.00")

    def test_this_cycles_spend_is_worked_out_from_the_two_totals(self):
        # ₹1234.56 outstanding less the ₹413.00 already billed. SBI prints
        # both totals but never the difference, and the widget needs it to
        # land on "pay ₹589 now".
        self.assertEqual(self.summary["unbilled_amount"], "₹ 821.56")
        self.assertEqual(self.summary["unbilled_purchases"], "₹ 821.56")

    def test_the_dates_become_the_wordings_txdb_parses(self):
        self.assertEqual(self.summary["due_text"], "Due on 21 Nov 2026")
        self.assertEqual(self.summary["billing_cycle"], "3rd of every month")

    def test_an_advert_for_a_bigger_limit_is_not_a_credit_limit(self):
        self.assertEqual(self.summary["credit_limit_total"], "")
        self.assertEqual(self.summary["available_limit"], "")

    def test_a_date_on_the_page_is_never_read_as_an_amount(self):
        for key, value in self.summary.items():
            if key != "billed_on":          # a date by design: which statement the page shows
                self.assertNotIn("2026", str(value).replace("Due on 21 Nov 2026", ""))
        self.assertEqual(self.summary["billed_on"], "2026-11-03")


# SYNTHETIC: the YONO page with the paid wording the plan expects. No capture of a real paid
# page exists yet (the fetcher now saves one to output/debug/*-card-summary.txt on every run);
# replace these with the real text when it is on file.
PAID_CARD = YONO_CARD.replace("Pay Now\nSchedule Payments", "Payment Successful\nSchedule Payments") \
    .replace("₹ 1234.56\nCurrent Outstanding", "₹ 3493.00\nCurrent Outstanding")


class PaidBill(unittest.TestCase):
    def test_the_unpaid_page_stays_unpaid_whatever_its_buttons_say(self):
        summary = card.summary_from_text(YONO_CARD)
        self.assertEqual(summary["payment_status"], "AMOUNT DUE")
        self.assertEqual(card.paid_wording(card._lines(YONO_CARD)), "")      # "Pay Now", "Schedule Payments"

    def test_paid_wording_beside_the_due_lines_makes_the_bill_paid(self):
        summary = card.summary_from_text(PAID_CARD)
        self.assertEqual(summary["payment_status"], "PAID")
        self.assertEqual(summary["upcoming_payment_due"], "₹ 0.00")
        self.assertEqual(summary["minimum_due"], "₹ 0.00")

    def test_after_a_payment_everything_still_outstanding_is_the_next_bill(self):
        summary = card.summary_from_text(PAID_CARD)
        self.assertEqual(summary["total_outstanding"], "₹ 3493.00")
        self.assertEqual(summary["unbilled_purchases"], "₹ 3,493.00")       # not outstanding minus the 589 statement
        self.assertEqual(summary["last_statement_amount"], "₹ 413.00")      # the statement figure is kept

    def test_a_nil_or_zero_due_is_no_dues(self):
        for text in ("Total Amount Due\nNil\nTotal Outstanding\n₹ 0.00", "Total Amount Due\n₹ 0.00"):
            self.assertEqual(card.summary_from_text(text)["payment_status"], "NO DUES", text)

    def test_words_far_from_the_due_lines_do_not_count(self):
        far = YONO_CARD + "\n" * 5 + "\n".join(["x"] * 8) + "\nPaid your friends back with SBI Pay"
        self.assertEqual(card.summary_from_text(far)["payment_status"], "AMOUNT DUE")


class LastPayment(unittest.TestCase):
    def txn(self, iso, desc, amount):
        return CardTxn(date=iso, iso=iso, description=desc, amount=amount, raw_amount=str(abs(amount)))

    def test_it_is_the_newest_payment_received(self):
        rows = [self.txn("2026-11-02", "EXAMPLE STORE", -40.0),
                self.txn("2026-10-06", "PAYMENT RECEIVED 000AX1", 4000.0),
                self.txn("2026-11-06", "PAYMENT RECEIVED 000AX123456B12ab34cd5ef", 412.35)]
        self.assertEqual(card.last_payment(rows), ("₹ 412.35", "06 Nov 2026"))

    def test_spends_and_unrelated_credits_are_not_payments(self):
        rows = [self.txn("2026-11-02", "EXAMPLE STORE", -40.0), self.txn("2026-11-03", "FLIPKART REFUND", 10.0)]
        self.assertEqual(card.last_payment(rows), ("", ""))
        self.assertEqual(card.last_payment([]), ("", ""))


class YonoCardTable(unittest.TestCase):
    """The transactions table: <td>s, with the sign on the amount cell's
    class rather than in its text."""

    def _row(self, date, description, amount, css=""):
        return card._row_from_cells([[date, ""], [description, ""], [amount, css]])

    def test_a_charge_is_money_out_on_the_cells_own_class(self):
        row = self._row(" 01 Nov 2026 ", " IGST INCLUDING CESSES DR (KER) ", " - ₹ 104.19", "negative")
        self.assertEqual((row.iso, row.description, row.amount, row.sign_source),
                         ("2026-11-01", "IGST INCLUDING CESSES DR (KER)", -104.19, "class"))

    def test_a_positive_cell_is_money_in_even_against_its_text(self):
        row = self._row("01 Nov 2026", "PAYMENT RECEIVED", "₹ 5,000.00", "positive")
        self.assertEqual((row.amount, row.sign_source), (5000.0, "class"))

    def test_a_header_row_is_not_a_transaction(self):
        self.assertIsNone(card._row_from_cells([["Date", ""], ["Description", ""], ["Amount (Rs.)", ""]]))

    def test_an_unsigned_row_on_a_signed_page_is_money_in(self):
        rows = [self._row("01 Nov 2026", "ANNUAL FEE", "- ₹ 499.00", "negative"),
                self._row("02 Nov 2026", "SOMETHING", "₹ 1,000.00")]
        card._resolve_signs(rows)
        self.assertEqual(rows[1].amount, 1000.0)

    def test_an_unsigned_row_on_an_unsigned_page_stays_a_spend(self):
        rows = [self._row("01 Nov 2026", "SWIGGY", "₹ 100.00"),
                self._row("02 Nov 2026", "ZOMATO", "₹ 200.00")]
        card._resolve_signs(rows)
        self.assertEqual([r.amount for r in rows], [-100.0, -200.0])


class OverlapStop(unittest.TestCase):
    """Pennywise reads back to the last saved day and stops after the page that reaches an older day."""

    def _t(self, day):
        from pwfetch.banks.sbi.transactions import Txn
        return Txn(date=day, description="x", amount=-1.0, balance=0.0, raw_amount="1")

    def test_keeps_reading_while_on_or_after_the_last_saved_day(self):
        from pwfetch.banks.sbi.transactions import reached
        page = [self._t("12/12/2026"), self._t("10/12/2026"), self._t("10/12/2026")]
        self.assertFalse(reached(page, "2026-12-10"))

    def test_stops_once_an_older_day_shows(self):
        from pwfetch.banks.sbi.transactions import reached
        page = [self._t("10/12/2026"), self._t("09/12/2026")]
        self.assertTrue(reached(page, "2026-12-10"))

    def test_first_run_reads_everything(self):
        from pwfetch.banks.sbi.transactions import reached
        self.assertFalse(reached([self._t("01/01/2020")], None))

    def test_iso(self):
        from pwfetch.banks.sbi.transactions import iso
        self.assertEqual(iso("05/11/2025"), "2025-11-05")


def test_the_card_message_carries_the_bill_dates(monkeypatch):
    """The page's own bill dates reach the server (they were read and then dropped)."""
    from types import SimpleNamespace

    from pwfetch import run
    from pwfetch.banks.sbi import card_yono

    row = SimpleNamespace(iso="2026-11-20", description="TEST SHOP", amount=-10.0, raw_amount="10.00")
    overview = {"total_outstanding": "₹ 500.00", "last_statement_amount": "₹ 400.00", "minimum_due": "₹ 100.00",
                "due_text": "Due on 21 Nov 2026", "billed_on": "2026-11-03", "payment_status": "AMOUNT DUE"}
    monkeypatch.setattr(card_yono, "open_card", lambda _c, page, _s, _tile: page)
    monkeypatch.setattr(card_yono, "one_card", lambda _page: False)
    monkeypatch.setattr(card, "read_card", lambda *_a, **_k: SimpleNamespace(
        last4="1234", network="", billed=[row], unbilled=[], overview=overview))
    sent = []
    ch = SimpleNamespace(send=lambda t, **k: sent.append((t, k)))
    run._card(ch, None, object())
    assert dict(sent)["card_cycle"] == {
        "ext_ref": "sbi:card:1234", "period_from": None, "period_to": "2026-11-03", "due_on": "2026-11-21",
        "statement_minor": 40000, "min_due_minor": 10000}
