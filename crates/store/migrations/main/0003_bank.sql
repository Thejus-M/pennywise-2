-- Vault main.db, migration 3: banks fetched by the server (docs/PROTOCOL.md).
-- Credentials are not here: they live in blobs.db (bank_secret), which keeps
-- no history, so an old password is never kept in a history row.

CREATE TABLE connector (
    id          TEXT PRIMARY KEY,
    bank        TEXT NOT NULL CHECK (bank IN ('sbi')),
    label       TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 60),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT
) STRICT;

-- A bank account the fetcher reports (ext_ref, e.g. "sbi:savings:1234"),
-- tied to the user's account once.
CREATE TABLE connector_account (
    id           TEXT PRIMARY KEY,
    connector_id TEXT NOT NULL REFERENCES connector (id) ON DELETE RESTRICT,
    ext_ref      TEXT NOT NULL CHECK (length(ext_ref) BETWEEN 1 AND 80),
    account_id   TEXT NOT NULL REFERENCES account (id) ON DELETE RESTRICT,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    deleted_at   TEXT
) STRICT;
CREATE UNIQUE INDEX connector_account_by_ref ON connector_account (connector_id, ext_ref) WHERE deleted_at IS NULL;

-- One fetch that was committed.
CREATE TABLE import_run (
    id           TEXT PRIMARY KEY,
    connector_id TEXT NOT NULL REFERENCES connector (id) ON DELETE RESTRICT,
    started_at   TEXT NOT NULL,
    lines        INTEGER NOT NULL,
    added        INTEGER NOT NULL,
    matched      INTEGER NOT NULL,
    held         INTEGER NOT NULL,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    deleted_at   TEXT
) STRICT;
CREATE INDEX import_run_by_connector ON import_run (connector_id, started_at);

-- Every bank line of every read, exactly as shown. txn_id is the payment it
-- is (NULL while held for the user). A line read again in a later, overlapping
-- read is a new observation of the same payment.
CREATE TABLE observation (
    id            TEXT PRIMARY KEY,
    run_id        TEXT NOT NULL REFERENCES import_run (id) ON DELETE RESTRICT,
    account_id    TEXT NOT NULL REFERENCES account (id) ON DELETE RESTRICT,
    posted_on     TEXT NOT NULL CHECK (posted_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    amount_minor  INTEGER NOT NULL CHECK (amount_minor <> 0),
    text          TEXT NOT NULL CHECK (length(text) <= 500),
    balance_minor INTEGER,
    ordinal       INTEGER NOT NULL,
    txn_id        TEXT REFERENCES txn (id) ON DELETE RESTRICT,
    held_ids      TEXT,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    deleted_at    TEXT
) STRICT;
CREATE INDEX observation_by_txn ON observation (txn_id);
CREATE INDEX observation_held ON observation (account_id) WHERE txn_id IS NULL AND deleted_at IS NULL;
