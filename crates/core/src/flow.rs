//! One classification per payment (`docs/DATA-MODEL.md` R2). What each flow does
//! to the totals is defined here, once; every report reads it.

str_enum! {
    pub enum Flow {
        Income = "income",
        Expense = "expense",
        Refund = "refund",
        Reimbursement = "reimbursement",
        Transfer = "transfer",
        Lent = "lent",
        Borrowed = "borrowed",
        Repaid = "repaid",
        LoanDisbursal = "loan_disbursal",
        Adjustment = "adjustment",
    }
}

/// What one txn line adds to the period totals, in minor units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Added to income.
    pub income: i64,
    /// Added to expense. A refund or reimbursement makes it negative.
    pub expense: i64,
    /// Money moved between the user's own accounts or people (no income, no expense).
    pub moved: i64,
}

impl Flow {
    /// The effect of a line of `amount` (signed from the account's view: money in is
    /// positive) with this flow.
    pub fn totals(self, amount: i64) -> Totals {
        match self {
            Flow::Income => Totals {
                income: amount,
                ..Totals::default()
            },
            // Money out is an expense; money back (refund, reimbursement, a
            // reversed charge) reduces it.
            Flow::Expense | Flow::Refund | Flow::Reimbursement => Totals {
                expense: -amount,
                ..Totals::default()
            },
            Flow::Transfer | Flow::Lent | Flow::Borrowed | Flow::Repaid | Flow::LoanDisbursal => {
                Totals {
                    moved: amount,
                    ..Totals::default()
                }
            }
            Flow::Adjustment => Totals::default(),
        }
    }

    /// The flow of a line: the user's override, else the category's default, else
    /// [`Flow::unclassified`].
    pub fn resolve(user: Option<Flow>, category: Option<Flow>, amount: i64) -> Option<Flow> {
        user.or(category).or_else(|| Flow::unclassified(amount))
    }

    /// The flow a line gets when nothing classified it: money out is an
    /// (uncategorised) expense. Money in gets no flow and is not counted until the
    /// user says what it is (`None`).
    pub fn unclassified(amount: i64) -> Option<Flow> {
        (amount < 0).then_some(Flow::Expense)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects() {
        assert_eq!(Flow::Income.totals(5_000).income, 5_000);
        assert_eq!(Flow::Expense.totals(-250).expense, 250);
        assert_eq!(Flow::Refund.totals(100).expense, -100);
        assert_eq!(
            Flow::Transfer.totals(-900),
            Totals {
                moved: -900,
                ..Totals::default()
            }
        );
        assert_eq!(Flow::Adjustment.totals(42), Totals::default());
        assert_eq!(Flow::unclassified(-1), Some(Flow::Expense));
        assert_eq!(Flow::unclassified(1), None);
    }

    #[test]
    fn names_round_trip() {
        for f in Flow::ALL {
            assert_eq!(f.as_str().parse::<Flow>(), Ok(*f));
        }
        assert!("spend".parse::<Flow>().is_err());
        assert_eq!(Flow::ALL.len(), 10);
    }
}
