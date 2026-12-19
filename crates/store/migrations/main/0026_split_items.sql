-- Vault main.db, migration 26: who had which bill item, as rows.
--
-- `split.detail` (JSON, written by the splitter screen) stays the stored truth.
-- These are a derived copy, rebuilt by `items::project_split` after every change
-- to a split (also an undo), so queries and screens need not parse the JSON.
-- `line` is a bill line number (1-based) or a club id; a club is a set of lines
-- the splitter shows as one row.

CREATE TABLE d_split_item (
    split_id TEXT NOT NULL REFERENCES split (id) ON DELETE CASCADE,
    pos      INTEGER NOT NULL,
    line     TEXT NOT NULL,
    person   TEXT NOT NULL,
    mode     TEXT NOT NULL,
    value_e6 INTEGER,
    PRIMARY KEY (split_id, pos, person)
) STRICT;

CREATE TABLE d_split_club (
    split_id TEXT NOT NULL REFERENCES split (id) ON DELETE CASCADE,
    club_id  TEXT NOT NULL,
    name     TEXT NOT NULL,
    line     INTEGER NOT NULL,
    PRIMARY KEY (split_id, club_id, line)
) STRICT;

CREATE TABLE d_split_override (
    split_id     TEXT NOT NULL REFERENCES split (id) ON DELETE CASCADE,
    person       TEXT NOT NULL,
    amount_minor INTEGER NOT NULL,
    PRIMARY KEY (split_id, person)
) STRICT;
