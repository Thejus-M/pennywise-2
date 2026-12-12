-- Vault main.db, migration 4: transfers (build step 5, docs/FEATURES.md).
-- Money that only moves between the user's own accounts (or pays a card
-- bill, or tops up UPI Lite) is never income or spending. A link ties the
-- money out to the money in (in_txn_id NULL for one-sided kinds).
--
-- state: linked (counted as moved), suggested (shown to the user, counted as
-- before), rejected (the user said "not a transfer"; never suggested again).

CREATE TABLE transfer_link (
    id          TEXT PRIMARY KEY,
    out_txn_id  TEXT NOT NULL REFERENCES txn (id) ON DELETE RESTRICT,
    in_txn_id   TEXT REFERENCES txn (id) ON DELETE RESTRICT,
    kind        TEXT NOT NULL CHECK (kind IN ('own', 'fee_only', 'upi_lite', 'card_bill')),
    fee_minor   INTEGER CHECK (fee_minor IS NULL OR fee_minor > 0),
    certainty   INTEGER NOT NULL CHECK (certainty BETWEEN 1 AND 3),
    state       TEXT NOT NULL CHECK (state IN ('linked', 'suggested', 'rejected')),
    source      TEXT NOT NULL CHECK (source IN ('auto', 'user')),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT,
    CHECK (kind <> 'fee_only' OR (in_txn_id IS NOT NULL AND fee_minor IS NOT NULL)),
    CHECK (in_txn_id IS NULL OR in_txn_id <> out_txn_id)
) STRICT;
CREATE UNIQUE INDEX transfer_link_by_out ON transfer_link (out_txn_id) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX transfer_link_by_in ON transfer_link (in_txn_id) WHERE deleted_at IS NULL AND in_txn_id IS NOT NULL;
