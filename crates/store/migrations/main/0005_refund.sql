-- Vault main.db, migration 5: refunds and duplicate flags (build step 6).
--
-- A refund_link ties money back to the purchase it refunds. A purchase can
-- have many refunds (partial ones); a refund belongs to one purchase.
-- state: linked (counted as a refund), suggested (waits for the user),
-- rejected (never suggested again), pending (the user waits for a refund
-- that has not come yet: no refund_txn_id).

CREATE TABLE refund_link (
    id              TEXT PRIMARY KEY,
    purchase_txn_id TEXT NOT NULL REFERENCES txn (id) ON DELETE RESTRICT,
    refund_txn_id   TEXT REFERENCES txn (id) ON DELETE RESTRICT,
    certainty       INTEGER NOT NULL CHECK (certainty BETWEEN 1 AND 3),
    state           TEXT NOT NULL CHECK (state IN ('linked', 'suggested', 'rejected', 'pending')),
    source          TEXT NOT NULL CHECK (source IN ('auto', 'user')),
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    deleted_at      TEXT,
    CHECK ((state = 'pending') = (refund_txn_id IS NULL)),
    CHECK (refund_txn_id IS NULL OR refund_txn_id <> purchase_txn_id)
) STRICT;
CREATE UNIQUE INDEX refund_link_by_refund ON refund_link (refund_txn_id)
    WHERE deleted_at IS NULL AND refund_txn_id IS NOT NULL;
CREATE UNIQUE INDEX refund_link_pending ON refund_link (purchase_txn_id)
    WHERE deleted_at IS NULL AND state = 'pending';
CREATE INDEX refund_link_by_purchase ON refund_link (purchase_txn_id) WHERE deleted_at IS NULL;

-- The user said this payment is not a copy of another (a duplicate flag).
ALTER TABLE txn_user ADD COLUMN dup_ok INTEGER NOT NULL DEFAULT 0 CHECK (dup_ok IN (0, 1));
