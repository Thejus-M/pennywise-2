-- Vault main.db, migration 19: envelopes (the widget's money plan). Every
-- rupee of a month gets a job: an envelope has a group and the categories
-- whose spending comes out of it; each month gives each envelope an amount.

CREATE TABLE envelope (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    grp         TEXT NOT NULL CHECK (grp IN ('fixed', 'living', 'lifestyle', 'goals')),
    sort        INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT
) STRICT;

-- A category belongs to one envelope at most.
CREATE TABLE envelope_category (
    category_id TEXT PRIMARY KEY REFERENCES category (id) ON DELETE CASCADE,
    envelope_id TEXT NOT NULL REFERENCES envelope (id) ON DELETE CASCADE,
    deleted_at  TEXT
) STRICT;

CREATE TABLE envelope_month (
    envelope_id     TEXT NOT NULL REFERENCES envelope (id) ON DELETE CASCADE,
    month           TEXT NOT NULL CHECK (month GLOB '[12][0-9][0-9][0-9]-[01][0-9]'),
    assigned_minor  INTEGER NOT NULL CHECK (assigned_minor >= 0),
    deleted_at      TEXT,
    PRIMARY KEY (envelope_id, month)
) STRICT;
