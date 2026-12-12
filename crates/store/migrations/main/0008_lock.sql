-- Vault main.db, migration 8: reconcile and lock an account (build step 11).
-- The user checked the account against the bank up to `up_to`: the balance
-- at the end of that day was `balance_minor`. Payments on or before that day
-- are locked until the user unlocks (soft delete; undo brings it back).

CREATE TABLE account_lock (
    id            TEXT PRIMARY KEY,
    account_id    TEXT NOT NULL REFERENCES account (id) ON DELETE RESTRICT,
    up_to         TEXT NOT NULL CHECK (up_to GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    balance_minor INTEGER NOT NULL,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    deleted_at    TEXT
) STRICT;
CREATE UNIQUE INDEX account_lock_live ON account_lock (account_id) WHERE deleted_at IS NULL;
