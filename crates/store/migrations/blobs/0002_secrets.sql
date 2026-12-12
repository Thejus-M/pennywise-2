-- Vault blobs.db, migration 2: bank logins. Encrypted with the vault like
-- everything else; kept here because blobs.db has no history, so replacing
-- a password leaves no copy of the old one behind.

CREATE TABLE bank_secret (
    connector_id TEXT PRIMARY KEY,
    secret       TEXT NOT NULL,
    saved_at     TEXT NOT NULL
) STRICT;
