//! Account kinds and their defaults (`docs/DATA-MODEL.md` R1).

str_enum! {
    pub enum Kind {
        Savings = "savings",
        Current = "current",
        CreditCard = "credit_card",
        Wallet = "wallet",
        UpiLite = "upi_lite",
        Cash = "cash",
        Fd = "fd",
        Rd = "rd",
        Ppf = "ppf",
        Epf = "epf",
        Vpf = "vpf",
        Nps = "nps",
        MutualFund = "mutual_fund",
        Broker = "broker",
        Bond = "bond",
        Gold = "gold",
        Property = "property",
        Vehicle = "vehicle",
        Insurance = "insurance",
        Loan = "loan",
        Lent = "lent",
        OtherAsset = "other_asset",
        OtherLiability = "other_liability",
    }
}

str_enum! {
    pub enum Class {
        Asset = "asset",
        Liability = "liability",
    }
}

str_enum! {
    pub enum Tracking {
        Ledger = "ledger",
        Valuation = "valuation",
        Both = "both",
    }
}

str_enum! {
    pub enum Liquidity {
        Instant = "instant",
        Days = "days",
        Locked = "locked",
        Illiquid = "illiquid",
    }
}

str_enum! {
    pub enum Purpose {
        Salary = "salary",
        Spending = "spending",
        Emergency = "emergency",
        Savings = "savings",
        Goal = "goal",
        Investment = "investment",
        Retirement = "retirement",
        Business = "business",
        Other = "other",
    }
}

impl Kind {
    pub fn class(self) -> Class {
        match self {
            Kind::CreditCard | Kind::Loan | Kind::OtherLiability => Class::Liability,
            _ => Class::Asset,
        }
    }

    pub fn default_tracking(self) -> Tracking {
        use Kind::*;
        match self {
            Savings | Current | CreditCard | Wallet | UpiLite | Cash | Loan | Lent => {
                Tracking::Ledger
            }
            Fd | Rd | Ppf | Epf | Vpf | Nps | MutualFund | Broker | Bond => Tracking::Both,
            Gold | Property | Vehicle | Insurance | OtherAsset | OtherLiability => {
                Tracking::Valuation
            }
        }
    }

    pub fn default_liquidity(self) -> Liquidity {
        use Kind::*;
        match self {
            Savings | Current | CreditCard | Wallet | UpiLite | Cash => Liquidity::Instant,
            MutualFund | Broker | Bond | Gold | Fd => Liquidity::Days,
            Rd | Ppf | Epf | Vpf | Nps => Liquidity::Locked,
            Property | Vehicle | Insurance | Loan | Lent | OtherAsset | OtherLiability => {
                Liquidity::Illiquid
            }
        }
    }

    pub fn default_purpose(self) -> Purpose {
        use Kind::*;
        match self {
            Savings | Current | CreditCard | Wallet | UpiLite | Cash => Purpose::Spending,
            Fd | Rd => Purpose::Savings,
            Ppf | Epf | Vpf | Nps => Purpose::Retirement,
            MutualFund | Broker | Bond | Gold => Purpose::Investment,
            _ => Purpose::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_defaults() {
        for k in Kind::ALL {
            let _ = (
                k.class(),
                k.default_tracking(),
                k.default_liquidity(),
                k.default_purpose(),
            );
            assert_eq!(k.as_str().parse::<Kind>(), Ok(*k));
        }
        assert_eq!(Kind::CreditCard.class(), Class::Liability);
        assert_eq!(Kind::Cash.default_tracking(), Tracking::Ledger);
    }
}
