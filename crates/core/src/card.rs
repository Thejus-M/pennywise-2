//! One rule for what a credit card owes, its bill, its cycle, and whether the
//! payments agree with the bank.
//!
//! The bank's own figure is what is shown. A card page's "total outstanding"
//! holds more than the payments Pennywise has: spends (and loans) the bank has
//! not settled yet are in it, but get a line only when they settle. So:
//! - shown: the bank's last figure, plus only the payments after that day;
//! - compared: the payments against the settled part (total less unsettled).
//!
//! Sign: `owed` is positive when the card owes money, negative when it holds
//! the user's money. An account balance is the other way round.

use crate::calendar::{Date, days_in_month};
use serde::{Deserialize, Serialize};

/// A difference under one rupee is rounding, not a missing payment.
pub const GAP_FROM_MINOR: i64 = 100;

/// The figures one read of the bank's card page gave. `None`: not on the page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BankFigures {
    /// All the card owes, unsettled spends included.
    pub outstanding: Option<i64>,
    /// The part of `outstanding` not settled yet. Negative: a payment in process.
    pub unsettled: Option<i64>,
    /// Settled spends of this cycle.
    pub purchases: Option<i64>,
    /// This cycle so far, on a page that shows no split of the total.
    pub unbilled: Option<i64>,
    /// Paid or refunded since the bill, positive.
    pub credits: Option<i64>,
    /// The amount of the last bill.
    pub statement: Option<i64>,
    pub limit: Option<i64>,
    pub available: Option<i64>,
}

impl BankFigures {
    /// What the settled payments must add up to.
    pub fn settled_owed(&self) -> Option<i64> {
        Some(self.outstanding? - self.unsettled.unwrap_or(0))
    }

    /// Money the card holds. Some pages show "₹0" for it, but then more is
    /// available than the limit.
    fn held(&self) -> Option<i64> {
        let (limit, available) = (self.limit?, self.available?);
        (self.outstanding? <= 0 && limit > 0 && available > limit).then_some(limit - available)
    }

    /// What is left of the last bill: all that is owed, less what belongs to
    /// the next bill. `None` when the page does not split the total.
    fn bill_left(&self) -> Option<i64> {
        self.statement?;
        Some(self.outstanding? - self.purchases? - self.not_billed_yet())
    }

    /// What was paid of the last bill by the page's own split.
    fn bill_paid(&self) -> Option<i64> {
        Some(self.statement? - self.bill_left()?)
    }

    /// The page once a payment in process is taken out of what is not settled yet: what stays
    /// there is spends of the next bill.
    pub fn without_process(mut self, in_process: i64) -> BankFigures {
        if in_process != 0 {
            self.unsettled = self.unsettled.map(|u| u + in_process);
        }
        self
    }

    /// The same from "unbilled amount" alone, for a card with no known bill.
    fn billed(&self) -> Option<i64> {
        Some(self.outstanding? - self.unbilled? - self.not_billed_yet())
    }

    /// Unsettled spends belong to the next bill. A payment in process (negative) is
    /// off the total already, so it is not added back; some paise are rounding.
    fn not_billed_yet(&self) -> i64 {
        match self.unsettled.unwrap_or(0) {
            u if u <= -GAP_FROM_MINOR => 0,
            u => u,
        }
    }
}

/// The card's balance to show. `ledger` is opening + payments; `gap` is the
/// ledger at the day of the bank's last figure minus that figure, so
/// `ledger - gap` is the bank's figure plus the payments after that day.
pub fn shown_balance(ledger: i64, gap: Option<i64>, bank: Option<&BankFigures>) -> i64 {
    let Some(gap) = gap else {
        return ledger; // the bank never gave a figure
    };
    let shown = ledger - gap;
    match bank.and_then(BankFigures::held) {
        Some(held) if shown == 0 => -held,
        _ => shown,
    }
}

/// How much more the bank says is owed than the settled payments add up to
/// (negative: less). `None` when they agree.
pub fn compare(ledger_balance: i64, bank: &BankFigures) -> Option<i64> {
    let more = bank.settled_owed()? + ledger_balance;
    // "₹0" on a page that holds the user's money: the payments may know that already.
    let held = bank
        .held()
        .map(|h| h - bank.unsettled.unwrap_or(0) + ledger_balance);
    let agree = |d: i64| d.abs() < GAP_FROM_MINOR;
    (!agree(more) && !held.is_some_and(agree)).then_some(more)
}

/// A payment to the card from another account that has no line on the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paid {
    pub amount: i64,
    /// Booked on the very day of the bank's total.
    pub same_day: bool,
}

/// Which payments the bank's total has already.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Taken {
    /// One for each payment, in the same order.
    pub has: Vec<bool>,
    /// The part of them the page calls "not settled yet".
    pub in_process: i64,
    /// False: nothing tells, so the bank's total stands as it is, and the user is told.
    pub sure: bool,
}

impl Taken {
    pub fn sum(&self, payments: &[Paid]) -> i64 {
        let of = self.has.iter().zip(payments).filter(|(has, _)| **has);
        of.map(|(_, p)| p.amount).sum()
    }
}

/// The most payments that are looked at in every combination.
pub const MOST_PAID: usize = 6;

/// Which of `payments` are off the bank's total? The payer's bank and the card's bank do not
/// book a payment on the same day, so the days do not tell. The figures do: `less` is how much
/// less the bank's settled figure is than the card's own list, which has none of these payments
/// (more than one way to compare: the first that fits counts). It must be some of the payments
/// to the rupee, or nothing. Never "less than": a refund or a new spend looks like that too.
/// `listed`: money into the card since the bill that its own list shows.
pub fn taken(
    less: &[i64],
    page: &BankFigures,
    listed: i64,
    says_paid: bool,
    payments: &[Paid],
) -> Taken {
    let n = payments.len().min(MOST_PAID);
    let sum = |pick: usize| -> i64 {
        let some = payments.iter().take(n).enumerate();
        some.filter(|(i, _)| pick >> i & 1 == 1)
            .map(|(_, p)| p.amount)
            .sum()
    };
    let fits = |by: i64, from: usize| {
        (from..1usize << n).find(|pick| (sum(*pick) - by).abs() < GAP_FROM_MINOR)
    };
    let answer = |pick: usize, in_process: i64, sure: bool| Taken {
        has: (0..payments.len())
            .map(|i| i < n && pick >> i & 1 == 1)
            .collect(),
        in_process,
        sure: sure || payments.is_empty(),
    };
    let all = (1usize << n) - 1;
    let unsettled = page.unsettled.unwrap_or(0);
    if let Some(settled) = less.iter().find_map(|l| fits(*l, 0)) {
        if unsettled <= -GAP_FROM_MINOR {
            // A payment in process. A spend that is not settled either makes the figure smaller.
            let rest = |pick: &usize| pick & settled == 0;
            if let Some(p) = (1..=all)
                .filter(rest)
                .find(|p| (sum(*p) + unsettled).abs() < GAP_FROM_MINOR)
            {
                return answer(settled | p, sum(p), true);
            }
            let could: Vec<usize> = (1..=all)
                .filter(rest)
                .filter(|p| sum(*p) >= -unsettled)
                .collect();
            return match could.as_slice() {
                [p] => answer(settled | p, sum(*p), says_paid),
                _ => answer(all, 0, says_paid && n == 1),
            };
        }
        let hidden = unsettled >= GAP_FROM_MINOR
            && (0..n).any(|i| settled >> i & 1 == 0 && payments[i].same_day);
        return if hidden {
            answer(all, 0, says_paid && n == 1)
        } else {
            answer(settled, 0, true)
        };
    }
    // The page's own split of its total: what is missing of the bill was paid.
    if let Some(pick) = page.bill_paid().and_then(|paid| fits(paid - listed, 0)) {
        return answer(pick, 0, true);
    }
    answer(all, 0, says_paid && n == 1)
}

/// The bill as the app knows it, when the bank's page does not split its total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bill {
    pub amount: i64,
    /// Payments to the card found after the bill day.
    pub paid: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Parts {
    /// Negative: the card holds the user's money.
    pub owed_minor: i64,
    /// What is still to pay of the last bill.
    pub left_minor: i64,
    /// This cycle so far: the next bill.
    pub cycle_minor: i64,
}

/// Split what the card owes now into the last bill and this cycle.
/// `bank` is given only when it is about the same bill; `credits_after` is
/// money that came into the card after the bank's figure.
/// "Marked as paid by hand" is no input: the money stays where it is.
pub fn parts(
    owed: i64,
    bill: Option<Bill>,
    bank: Option<&BankFigures>,
    says_paid: bool,
    credits_after: i64,
) -> Parts {
    let left = match (bank.and_then(BankFigures::bill_left), bill) {
        _ if says_paid => 0,
        (Some(left), _) => left - credits_after,
        (None, Some(b)) => b.amount - b.paid,
        // The page asks for this bill, and only the day it closed is not known.
        // Its "spent" figure is not "not billed yet": ICICI's holds the bill too.
        (None, None) if bank.is_some_and(|b| b.statement.is_some_and(|s| s > 0)) => {
            bank.and_then(|b| b.statement).unwrap_or(0) - credits_after
        }
        // No bill is known: all that is owed can be asked for, unless the page
        // says how much is not billed yet.
        (None, None) => bank
            .and_then(BankFigures::billed)
            .map_or(owed, |b| b - credits_after),
    };
    // The bank rounds a bill to the rupee, so it can ask for some paise more
    // than the total. The bill then keeps the bank's own figure.
    let most = match owed.max(0) {
        0 => 0,
        o if left - o < GAP_FROM_MINOR => left.max(o),
        o => o,
    };
    let left = left.clamp(0, most);
    Parts {
        owed_minor: owed,
        left_minor: left,
        cycle_minor: (owed - left).max(0),
    }
}

/// Does the page's own wording say the bill is paid? "PARTIALLY PAID", "NOT
/// PAID" and "UNPAID" do not.
pub fn says_paid(status: &str) -> bool {
    let s = status.to_uppercase();
    let words: Vec<&str> = s
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    words.contains(&"PAID")
        && !words
            .iter()
            .any(|w| *w == "NOT" || w.starts_with("UN") || w.starts_with("PART"))
}

/// The day `day` in the month of `d` (the last day of a short month), moved by `months`.
pub fn on_day(d: Date, day: i64, months: i64) -> Option<Date> {
    let total = d.year() as i64 * 12 + (d.month() as i64 - 1) + months;
    let y = total.div_euclid(12) as i32;
    let m = (total.rem_euclid(12) + 1) as u8;
    Date::new(y, m, (day.clamp(1, 31) as u8).min(days_in_month(y, m)))
}

/// The last bill day on or before `today`.
pub fn last_close(today: Date, statement_day: i64) -> Option<Date> {
    let c = on_day(today, statement_day, 0)?;
    if c <= today {
        Some(c)
    } else {
        on_day(today, statement_day, -1)
    }
}

/// The cycle that ends on the bill day `closes`: its first and last day.
pub fn cycle_of(closes: Date, statement_day: i64) -> Option<(Date, Date)> {
    Some((on_day(closes, statement_day, -1)?.add_days(1)?, closes))
}

/// The cycle that runs today: the day after the last bill day to the next one.
pub fn cycle_now(today: Date, statement_day: i64) -> Option<(Date, Date)> {
    let last = last_close(today, statement_day)?;
    Some((last.add_days(1)?, on_day(last, statement_day, 1)?))
}

/// The opening balance of a card whose first fetch took the unsettled spends
/// into it. An opening is what makes the payments up to the first bank figure
/// add up to that figure; spends that settled later and are dated before it
/// were counted twice. `gap_then` is the ledger minus the bank at that first
/// day, `new_that_day` the later-saved payments dated on that very day (they
/// can be from before or after the fetch), `more_now` today's difference.
/// The choice that agrees with the bank today wins; else the certain one.
pub fn repair_opening(opening: i64, gap_then: i64, new_that_day: i64, more_now: i64) -> i64 {
    let certain = gap_then - new_that_day;
    // Taking `gap_then` out of the opening takes it out of today's difference too.
    if (more_now - gap_then).abs() < GAP_FROM_MINOR {
        opening - gap_then
    } else {
        opening - certain
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::inconsistent_digit_grouping)] // amounts are written as rupees_paise
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn page(out: i64, unsettled: i64, purchases: i64, statement: i64) -> BankFigures {
        BankFigures {
            outstanding: Some(out),
            unsettled: Some(unsettled),
            purchases: Some(purchases),
            statement: Some(statement),
            ..Default::default()
        }
    }

    #[test]
    fn the_bank_figure_is_shown_and_later_payments_are_added() {
        // Payments say 900 is owed, the bank said 1,200 then; 50 was spent later.
        let ledger = -950_00;
        let gap = -900_00 - -1200_00;
        assert_eq!(shown_balance(ledger, Some(gap), None), -1250_00);
        assert_eq!(shown_balance(ledger, None, None), ledger);
    }

    #[test]
    fn unsettled_spends_are_no_difference() {
        // Total 1,200 with 300 not settled: the payments must say 900.
        let p = page(1200_00, 300_00, 0, 0);
        assert_eq!(compare(-900_00, &p), None);
        assert_eq!(compare(-900_50, &p), None, "paise are rounding");
        assert_eq!(compare(-850_00, &p), Some(50_00), "a payment is missing");
        assert_eq!(compare(-1000_00, &p), Some(-100_00), "one is counted twice");
        // A payment to the card still in process: already off the total.
        assert_eq!(compare(-900_00, &page(400_00, -500_00, 0, 0)), None);
        assert_eq!(compare(-1, &BankFigures::default()), None);
    }

    #[test]
    fn the_total_tells_which_payments_it_has() {
        let p = |amount| Paid {
            amount,
            same_day: false,
        };
        let has = |less: &[i64], unsettled: Option<i64>, payments: &[Paid]| {
            let f = BankFigures {
                unsettled,
                ..Default::default()
            };
            let t = taken(less, &f, 0, false, payments);
            (t.sum(payments), t.in_process, t.sure)
        };
        let bill = p(4_321_00);
        // The list and the total agree without it, or only with it (some paise are rounding).
        assert_eq!(has(&[0], None, &[bill]), (0, 0, true));
        assert_eq!(has(&[4_320_40], None, &[bill]), (4_321_00, 0, true));
        // Unequal parts, one of them in the total, in both orders.
        for parts in [[p(3_000_00), p(1_000_00)], [p(1_000_00), p(3_000_00)]] {
            assert_eq!(has(&[1_000_00], None, &parts), (1_000_00, 0, true));
            assert_eq!(has(&[3_000_00], None, &parts), (3_000_00, 0, true));
            assert_eq!(has(&[4_000_00], None, &parts), (4_000_00, 0, true));
        }
        // An unlisted refund explains nothing: the bank's total counts, and it is told.
        assert_eq!(has(&[1_000_00], None, &[p(5_000_00)]), (5_000_00, 0, false));
        // The second way to look tells what the first does not.
        assert_eq!(has(&[70_00, 4_321_00], None, &[bill]), (4_321_00, 0, true));
        // In process: exactly, or beside spends that are not settled either.
        assert_eq!(
            has(&[0], Some(-4_321_00), &[bill]),
            (4_321_00, 4_321_00, true)
        );
        assert_eq!(
            has(&[0], Some(-3_821_00), &[bill]),
            (4_321_00, 4_321_00, false)
        );
        assert_eq!(
            has(&[0], Some(-21_00), &[bill]),
            (4_321_00, 4_321_00, false)
        );
        // More in process than was paid: something else is in it.
        assert_eq!(has(&[0], Some(-9_000_00), &[bill]), (4_321_00, 0, false));
        // Spends that are not settled can hide a payment of the day itself, not a later one.
        assert_eq!(has(&[0], Some(500_00), &[bill]), (0, 0, true));
        let today = Paid {
            same_day: true,
            ..bill
        };
        assert_eq!(has(&[0], Some(500_00), &[today]), (4_321_00, 0, false));
        // Nothing but the split of the page, and nothing at all.
        let split = page(5_000_00, 0, 5_000_00, 4_320_40);
        assert!(taken(&[], &split, 0, false, &[bill]).sure);
        let full = page(4_320_40, 0, 0, 4_320_40);
        assert_eq!(taken(&[], &full, 0, false, &[bill]).sum(&[bill]), 0);
        assert_eq!(has(&[], None, &[bill]), (4_321_00, 0, false));
        // "FULLY PAID" says it too.
        assert!(taken(&[], &BankFigures::default(), 0, true, &[bill]).sure);
    }

    /// The same cases as the widget's `billParts` (home.transactions/Model.js):
    /// (total, unsettled, purchases, last bill, status) gives (owed, left, this cycle).
    #[test]
    fn the_bill_and_the_cycle_as_the_widget_works_them_out() {
        for (out, uns, buys, bill, status, want) in [
            // bill unpaid, some new spend, some of it unsettled
            (
                1500_00,
                100_00,
                400_00,
                1000_00,
                "UNPAID",
                (1500_00, 1000_00, 500_00),
            ),
            // part paid: 600 of 1,000 is in
            (
                900_00,
                0,
                500_00,
                1000_00,
                "PARTIALLY PAID",
                (900_00, 400_00, 500_00),
            ),
            // paid, new spend builds
            (
                500_00,
                0,
                500_00,
                1000_00,
                "FULLY PAID",
                (500_00, 0, 500_00),
            ),
            // a small credit inside the cycle is no credit balance
            (
                495_00,
                0,
                500_00,
                1000_00,
                "FULLY PAID",
                (495_00, 0, 495_00),
            ),
            // a payment in process: off the total, negative under unsettled
            (
                500_00,
                -1000_00,
                500_00,
                1000_00,
                "FULLY PAID",
                (500_00, 0, 500_00),
            ),
            // nothing owed
            (0, 0, 0, 1000_00, "NO DUES", (0, 0, 0)),
        ] {
            let p = page(out, uns, buys, bill);
            let got = parts(out, None, Some(&p), says_paid(status), 0);
            assert_eq!(
                (got.owed_minor, got.left_minor, got.cycle_minor),
                want,
                "{status}"
            );
        }
        // The card holds money.
        let p = page(-200_00, 0, 0, 100_00);
        assert_eq!(
            parts(-200_00, None, Some(&p), false, 0),
            Parts {
                owed_minor: -200_00,
                left_minor: 0,
                cycle_minor: 0
            }
        );
    }

    #[test]
    fn a_payment_after_the_bank_figure_comes_off_the_bill() {
        let p = page(1500_00, 0, 500_00, 1000_00);
        let got = parts(900_00, None, Some(&p), false, 600_00);
        assert_eq!((got.left_minor, got.cycle_minor), (400_00, 500_00));
    }

    #[test]
    fn a_page_without_the_split_uses_the_payments_found() {
        let bill = Some(Bill {
            amount: 1000_00,
            paid: 250_00,
        });
        let got = parts(
            1100_00,
            bill,
            Some(&BankFigures {
                outstanding: Some(1100_00),
                ..Default::default()
            }),
            false,
            0,
        );
        assert_eq!((got.left_minor, got.cycle_minor), (750_00, 350_00));
    }

    #[test]
    fn a_bill_rounded_up_keeps_the_banks_figure() {
        let p = BankFigures {
            outstanding: Some(589_00 - 18),
            unsettled: Some(-18),
            purchases: Some(0),
            statement: Some(589_00),
            ..Default::default()
        };
        let got = parts(589_00 - 18, None, Some(&p), false, 0);
        assert_eq!((got.left_minor, got.cycle_minor), (589_00, 0));
        // A payment in process is no rounding: no more is asked than is owed.
        let p = BankFigures {
            outstanding: Some(389_00),
            unsettled: Some(-200_00),
            purchases: Some(0),
            statement: Some(589_00),
            ..Default::default()
        };
        assert_eq!(parts(389_00, None, Some(&p), false, 0).left_minor, 389_00);
    }

    #[test]
    fn a_card_with_no_known_bill() {
        // A new card: all of it is unbilled, so nothing is due.
        let p = BankFigures {
            outstanding: Some(700_00),
            unbilled: Some(700_00),
            ..Default::default()
        };
        let got = parts(700_00, None, Some(&p), false, 0);
        assert_eq!((got.left_minor, got.cycle_minor), (0, 700_00));
        let got = parts(700_00, None, None, false, 0);
        assert_eq!((got.left_minor, got.cycle_minor), (700_00, 0));
    }

    #[test]
    fn a_page_that_shows_zero_for_money_it_holds() {
        let p = BankFigures {
            outstanding: Some(0),
            limit: Some(1000_00),
            available: Some(1040_00),
            ..Default::default()
        };
        assert_eq!(shown_balance(0, Some(0), Some(&p)), 40_00);
        let owes = BankFigures {
            available: Some(900_00),
            ..p
        };
        assert_eq!(shown_balance(0, Some(0), Some(&owes)), 0);
    }

    #[test]
    fn paid_wording() {
        for s in ["PAID", "Fully Paid"] {
            assert!(says_paid(s), "{s}");
        }
        for s in [
            "",
            "UNPAID",
            "Not paid",
            "PARTIALLY PAID",
            "No bill generated",
        ] {
            assert!(!says_paid(s), "{s}");
        }
    }

    #[test]
    fn cycles() {
        assert_eq!(
            cycle_now(d("2026-12-23"), 12),
            Some((d("2026-12-13"), d("2027-01-12")))
        );
        assert_eq!(
            cycle_now(d("2026-12-12"), 12),
            Some((d("2026-12-13"), d("2027-01-12"))),
            "the bill day itself"
        );
        assert_eq!(
            cycle_of(d("2026-12-12"), 12),
            Some((d("2026-11-13"), d("2026-12-12")))
        );
        assert_eq!(
            cycle_now(d("2026-02-10"), 31),
            Some((d("2026-02-01"), d("2026-02-28"))),
            "a short month"
        );
    }

    #[test]
    fn the_opening_loses_what_it_counted_twice() {
        // 300 of unsettled spends went into the opening, then settled: the ledger is 300 too low.
        assert_eq!(repair_opening(-1000_00, -300_00, 0, -300_00), -700_00);
        // 80 of them are dated on the day of the fetch, but were made after it.
        assert_eq!(repair_opening(-1000_00, -300_00, -80_00, -220_00), -780_00);
        // A payment is missing as well: only the certain part is repaired, the rest stays visible.
        assert_eq!(repair_opening(-1000_00, -300_00, 0, -250_00), -700_00);
    }
}
