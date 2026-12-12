-- Vault main.db, migration 7: bills (build step 15). The photo is in blobs.db
-- (blob, by its SHA-256); this row is what the reader found and which
-- payment the bill belongs to.
--
-- state: reading (the reader works on it), read, failed.
-- link_state: none, suggested (waits for the user), linked, rejected (the
-- suggested payment is not it; rejected_txn_id keeps it from coming back).

CREATE TABLE bill (
    id              TEXT PRIMARY KEY,
    blob_id         TEXT NOT NULL CHECK (length(blob_id) = 64),
    mime            TEXT NOT NULL CHECK (mime IN ('image/jpeg', 'image/png', 'image/webp')),
    state           TEXT NOT NULL CHECK (state IN ('reading', 'read', 'failed')),
    error           TEXT CHECK (error IS NULL OR length(error) <= 200),
    merchant        TEXT CHECK (merchant IS NULL OR length(merchant) <= 120),
    bill_on         TEXT CHECK (bill_on IS NULL OR bill_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    total_minor     INTEGER CHECK (total_minor IS NULL OR total_minor >= 0),
    tax_minor       INTEGER,
    details         TEXT CHECK (details IS NULL OR json_valid(details)),
    txn_id          TEXT REFERENCES txn (id) ON DELETE RESTRICT,
    link_state      TEXT NOT NULL CHECK (link_state IN ('none', 'suggested', 'linked', 'rejected')),
    certainty       INTEGER CHECK (certainty IS NULL OR certainty BETWEEN 1 AND 3),
    source          TEXT CHECK (source IS NULL OR source IN ('auto', 'user')),
    rejected_txn_id TEXT REFERENCES txn (id) ON DELETE RESTRICT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    deleted_at      TEXT,
    CHECK ((link_state IN ('suggested', 'linked')) = (txn_id IS NOT NULL))
) STRICT;
CREATE INDEX bill_by_txn ON bill (txn_id) WHERE deleted_at IS NULL AND txn_id IS NOT NULL;
