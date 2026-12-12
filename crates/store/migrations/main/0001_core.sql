-- Vault main.db, migration 1: infrastructure tables.
-- Infra tables start with "_" or are listed in history::INFRA; they get no history triggers.

CREATE TABLE vault_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

-- One row. The command bus sets cmd_id at the start of each command transaction and
-- clears it before commit, so history triggers can tag every row change.
CREATE TABLE _ctx (
    id     INTEGER PRIMARY KEY CHECK (id = 1),
    cmd_id TEXT
) STRICT;
INSERT INTO _ctx (id, cmd_id) VALUES (1, NULL);

CREATE TABLE command_log (
    cmd_id      TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    args        TEXT NOT NULL CHECK (json_valid(args)),
    client      TEXT NOT NULL,
    outcome     TEXT NOT NULL CHECK (outcome IN ('ok', 'rejected', 'conflict')),
    result      TEXT CHECK (result IS NULL OR json_valid(result)),
    error       TEXT,
    seq_from    INTEGER,
    seq_to      INTEGER,
    at          TEXT NOT NULL
) STRICT;

-- Written only by triggers (see history.rs). Never updated or deleted.
CREATE TABLE history (
    seq     INTEGER PRIMARY KEY AUTOINCREMENT,
    tbl     TEXT NOT NULL,
    row_key TEXT NOT NULL CHECK (json_valid(row_key)),
    op      TEXT NOT NULL CHECK (op IN ('insert', 'update', 'delete')),
    old     TEXT CHECK (old IS NULL OR json_valid(old)),
    new     TEXT CHECK (new IS NULL OR json_valid(new)),
    cmd_id  TEXT,
    at      TEXT NOT NULL
) STRICT;
CREATE INDEX history_by_cmd ON history (cmd_id, seq);
CREATE INDEX history_by_row ON history (tbl, row_key, seq);

-- User settings: replaces every JSON state file of the old app.
CREATE TABLE setting (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL CHECK (json_valid(value)),
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;
