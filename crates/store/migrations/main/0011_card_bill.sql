-- Vault main.db, migration 11: credit card bills. The user enters a bill
-- from the card statement (no card data source yet); payments to the card
-- are found in the bank lines, and the state is worked out from the numbers.

CREATE TABLE card_statement (
    id             TEXT PRIMARY KEY,
    account_id     TEXT NOT NULL REFERENCES account (id) ON DELETE RESTRICT,
    closes_on      TEXT NOT NULL CHECK (closes_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    due_on         TEXT NOT NULL CHECK (due_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    -- What the bill asks; 0 or less: nothing to pay (the card holds money).
    amount_minor   INTEGER NOT NULL,
    min_due_minor  INTEGER CHECK (min_due_minor IS NULL OR min_due_minor >= 0),
    -- The user said it is paid (paid outside the banks Pennywise sees).
    paid_marked_at TEXT,
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL,
    deleted_at     TEXT,
    CHECK (due_on >= closes_on)
) STRICT;
CREATE UNIQUE INDEX card_statement_cycle ON card_statement (account_id, closes_on) WHERE deleted_at IS NULL;
