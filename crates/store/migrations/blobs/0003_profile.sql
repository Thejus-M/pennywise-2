-- Vault blobs.db, migration 3: the bank's browser profile per connector
-- (cookies and site storage, tar.gz), so the bank sees the same device on
-- each fetch. Kept here, encrypted with the vault, never as a plain folder.

CREATE TABLE bank_profile (
    connector_id TEXT PRIMARY KEY,
    data         BLOB NOT NULL,
    saved_at     TEXT NOT NULL
) STRICT;
