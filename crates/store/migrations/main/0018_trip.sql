-- Vault main.db, migration 18: trips (the widget's trips). Payments in a
-- trip's dates join it by themselves; the owner can take one out or add one
-- from outside the dates. Categories in trip_never never join a trip.

CREATE TABLE trip (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    place         TEXT CHECK (place IS NULL OR length(place) <= 80),
    start_on      TEXT NOT NULL CHECK (start_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    end_on        TEXT NOT NULL CHECK (end_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    budget_minor  INTEGER CHECK (budget_minor IS NULL OR budget_minor >= 0),
    note          TEXT CHECK (note IS NULL OR length(note) <= 500),
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    deleted_at    TEXT,
    CHECK (start_on <= end_on)
) STRICT;

CREATE TABLE trip_member (
    trip_id  TEXT NOT NULL REFERENCES trip (id) ON DELETE CASCADE,
    txn_id   TEXT NOT NULL REFERENCES txn (id) ON DELETE RESTRICT,
    mode     TEXT NOT NULL CHECK (mode IN ('add', 'remove')),
    deleted_at TEXT,
    PRIMARY KEY (trip_id, txn_id)
) STRICT;

CREATE TABLE trip_never (
    category_id TEXT PRIMARY KEY REFERENCES category (id) ON DELETE CASCADE,
    deleted_at  TEXT
) STRICT;
