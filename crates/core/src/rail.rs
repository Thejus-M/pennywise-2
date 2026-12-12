//! How money moved (`docs/DATA-MODEL.md` R6). The funding account is separate.

str_enum! {
    pub enum Rail {
        Upi = "upi",
        UpiLite = "upi_lite",
        UpiCredit = "upi_credit",
        CardPos = "card_pos",
        CardOnline = "card_online",
        Netbanking = "netbanking",
        Imps = "imps",
        Neft = "neft",
        Rtgs = "rtgs",
        Nach = "nach",
        Atm = "atm",
        Cash = "cash",
        Cheque = "cheque",
        Wallet = "wallet",
        Internal = "internal",
        Unknown = "unknown",
    }
}

str_enum! {
    /// A payment's state. Only `settled` and `pending` count in totals.
    pub enum Status {
        Pending = "pending",
        Settled = "settled",
        Lapsed = "lapsed",
        Reversed = "reversed",
        Void = "void",
    }
}

impl Status {
    pub fn counts(self) -> bool {
        matches!(self, Status::Pending | Status::Settled)
    }
}
