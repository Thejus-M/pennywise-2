-- Vault main.db, migration 13: savings goals (step 18). A goal is a target
-- amount by a day. Its progress is the balance of the account it lives in,
-- or, with no account, the amount the user says is put by.

CREATE TABLE goal (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    target_minor  INTEGER NOT NULL CHECK (target_minor > 0),
    by_on         TEXT CHECK (by_on IS NULL OR by_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    account_id    TEXT REFERENCES account (id) ON DELETE RESTRICT,
    saved_minor   INTEGER NOT NULL DEFAULT 0 CHECK (saved_minor >= 0),
    icon          TEXT CHECK (icon IS NULL OR (length(icon) BETWEEN 1 AND 40 AND icon NOT GLOB '*[^a-z0-9-]*')),
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    deleted_at    TEXT
) STRICT;
