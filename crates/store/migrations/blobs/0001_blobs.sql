-- Vault blobs.db, migration 1. Content-addressed and append-only; deletes are
-- refused by a guard trigger except in purge mode.

CREATE TABLE blob (
    id         TEXT PRIMARY KEY,           -- blake3 hex of bytes
    mime       TEXT NOT NULL,
    size       INTEGER NOT NULL,
    bytes      BLOB NOT NULL,
    created_at TEXT NOT NULL
) STRICT;

CREATE TABLE bank_session (
    connector_id TEXT PRIMARY KEY,
    state        BLOB NOT NULL,
    saved_at     TEXT NOT NULL
) STRICT;
