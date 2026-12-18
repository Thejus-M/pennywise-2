-- Vault blobs.db, migration 4: the log of the last fetches of each bank, to see
-- afterwards what a fetch did (steps, and per account what was read, saved,
-- matched or held). Steps and counts only: no login, no OTP, no bank page.
-- blobs.db refuses deletes, so this is a ring of 10 slots per bank
-- (slot = seq % 10): a new fetch overwrites the oldest.

CREATE TABLE fetch_log (
    connector_id TEXT NOT NULL,
    slot         INTEGER NOT NULL,
    seq          INTEGER NOT NULL,
    started_at   TEXT NOT NULL,
    finished_at  TEXT NOT NULL,
    full_read    INTEGER NOT NULL,
    outcome      TEXT NOT NULL,
    error        TEXT,
    steps        TEXT NOT NULL,
    warnings     TEXT NOT NULL,
    result       TEXT,
    PRIMARY KEY (connector_id, slot)
) STRICT;
