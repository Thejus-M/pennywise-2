-- Vault blobs.db, migration 5: the pictures of the bank's pages that belong to the fetch log
-- (the owner's order of 2026-12-25), to see afterwards what a fetch saw.
-- Only pages after the login: never a login, a code, a question or a QR code (docs/PROTOCOL.md, `keep`).
-- blobs.db refuses deletes: the same ring as fetch_log (10 slots per bank), and `n` within a fetch.
-- A fetch with fewer pictures empties what the older one left in its slot (seq 0, no bytes).

CREATE TABLE fetch_photo (
    connector_id TEXT NOT NULL,
    slot         INTEGER NOT NULL,
    n            INTEGER NOT NULL,
    seq          INTEGER NOT NULL,
    taken_at     TEXT NOT NULL,
    step         TEXT NOT NULL,
    jpeg         BLOB NOT NULL,
    PRIMARY KEY (connector_id, slot, n)
) STRICT;
