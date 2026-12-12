-- Vault main.db, migration 15: wealth (step 19). What the owner has or owes
-- outside the bank accounts Pennywise reads: an FD, EPF, PPF, gold, a loan.
-- The value is what the owner says it is on `as_of`; Pennywise never guesses it.

CREATE TABLE holding (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    kind          TEXT NOT NULL CHECK (kind IN ('fd', 'rd', 'epf', 'ppf', 'nps', 'mutual_fund', 'stocks', 'gold',
                    'property', 'vehicle', 'cash', 'other_asset',
                    'home_loan', 'car_loan', 'personal_loan', 'education_loan', 'other_loan')),
    value_minor   INTEGER NOT NULL CHECK (value_minor >= 0),
    as_of         TEXT NOT NULL CHECK (as_of GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    -- Interest a year, in basis points (7.1% = 710); for a loan, what it costs.
    rate_bps      INTEGER CHECK (rate_bps IS NULL OR rate_bps BETWEEN 0 AND 5000),
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    deleted_at    TEXT
) STRICT;
