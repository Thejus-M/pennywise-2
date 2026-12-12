-- Vault main.db, migration 9: split a payment with people (the bill splitter).
-- A split turns the payment into lines (txn_alloc): my part keeps the
-- category; each person's part is money lent (flow 'lent'), so it is not my
-- spending. A share is settled when the person pays back; the payment they
-- sent (if picked) becomes 'repaid', not income.

CREATE TABLE person (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;
CREATE UNIQUE INDEX person_name ON person (lower(name)) WHERE deleted_at IS NULL;

CREATE TABLE split (
    id         TEXT PRIMARY KEY,
    txn_id     TEXT NOT NULL REFERENCES txn (id) ON DELETE RESTRICT,
    -- The splitter's own state (people, lines ticked, mode): JSON, for the screen only.
    detail     TEXT CHECK (detail IS NULL OR (json_valid(detail) AND length(detail) <= 20000)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;
CREATE UNIQUE INDEX split_txn ON split (txn_id) WHERE deleted_at IS NULL;

CREATE TABLE split_share (
    id             TEXT PRIMARY KEY,
    split_id       TEXT NOT NULL REFERENCES split (id) ON DELETE RESTRICT,
    person_id      TEXT NOT NULL REFERENCES person (id) ON DELETE RESTRICT,
    amount_minor   INTEGER NOT NULL CHECK (amount_minor > 0),
    settled_at     TEXT,
    settled_txn_id TEXT REFERENCES txn (id) ON DELETE RESTRICT,
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL,
    deleted_at     TEXT
) STRICT;
CREATE UNIQUE INDEX split_share_person ON split_share (split_id, person_id) WHERE deleted_at IS NULL;
CREATE INDEX split_share_open ON split_share (person_id) WHERE deleted_at IS NULL AND settled_at IS NULL;
