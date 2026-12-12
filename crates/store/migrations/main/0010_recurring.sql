-- Vault main.db, migration 10: recurring payments (rent, subscriptions, EMIs,
-- SIPs, salary). A series is matched to bank lines by payee and amount; its
-- state (paid, due, not seen in the bank) is worked out when it is shown.

CREATE TABLE recurring (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    kind          TEXT NOT NULL DEFAULT 'bill' CHECK (kind IN ('bill', 'subscription', 'rent', 'emi', 'sip', 'insurance', 'income', 'other')),
    payee_id      TEXT REFERENCES payee (id) ON DELETE RESTRICT,
    account_id    TEXT REFERENCES account (id) ON DELETE RESTRICT,
    category_id   TEXT REFERENCES category (id) ON DELETE RESTRICT,
    -- Signed like a payment: money out is negative.
    amount_minor  INTEGER NOT NULL CHECK (amount_minor <> 0),
    -- A bank line within this % of the amount counts.
    tolerance_pct INTEGER NOT NULL DEFAULT 15 CHECK (tolerance_pct BETWEEN 0 AND 100),
    cadence       TEXT NOT NULL CHECK (cadence IN ('weekly', 'monthly', 'quarterly', 'yearly')),
    -- The first due day; later ones follow the cadence.
    start_on      TEXT NOT NULL CHECK (start_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    ended_on      TEXT CHECK (ended_on IS NULL OR ended_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    note          TEXT CHECK (note IS NULL OR length(note) <= 500),
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    deleted_at    TEXT
) STRICT;

-- "Not a recurring payment": a suggestion the user dismissed.
CREATE TABLE recurring_dismissed (
    payee_id   TEXT PRIMARY KEY REFERENCES payee (id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;
