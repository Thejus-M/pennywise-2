-- Vault main.db, migration 6: payees from narrations (build step 8).
-- A payee_key maps a narration's payee key (pennywise_core::payee) to a payee.
-- Merging payees moves keys; nothing is deleted.

CREATE TABLE payee_key (
    id          TEXT PRIMARY KEY,
    payee_id    TEXT NOT NULL REFERENCES payee (id) ON DELETE RESTRICT,
    key         TEXT NOT NULL CHECK (length(key) BETWEEN 1 AND 80),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT
) STRICT;
CREATE UNIQUE INDEX payee_key_by_key ON payee_key (key) WHERE deleted_at IS NULL;
CREATE INDEX payee_key_by_payee ON payee_key (payee_id) WHERE deleted_at IS NULL;
