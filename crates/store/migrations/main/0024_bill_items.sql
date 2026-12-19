-- Vault main.db, migration 24: a bill's items and charges as real rows.
--
-- Until now every screen read them out of `bill.details` (JSON) its own way.
-- These two tables are a derived copy (rebuilt by `items::project` whenever a
-- bill is read, edited or assigned, and once for old bills when a vault opens).
-- `bill.details` stays the stored truth for now; the app reads one shape from
-- here. `pw check` compares the two. A later migration can make these the truth.
-- Ids are `<bill id>:<line>` and `<bill id>:<kind>:<n>`, so a rebuild is an upsert.

CREATE TABLE d_bill_item (
    id           TEXT PRIMARY KEY,
    bill_id      TEXT NOT NULL REFERENCES bill (id) ON DELETE CASCADE,
    line         INTEGER NOT NULL CHECK (line >= 0),
    name         TEXT NOT NULL,
    qty_e6       INTEGER,
    rate_minor   INTEGER,
    amount_minor INTEGER,
    unit         TEXT,
    category     TEXT,
    subcategory  TEXT,
    UNIQUE (bill_id, line)
) STRICT;
CREATE INDEX d_bill_item_name ON d_bill_item (lower(name));

CREATE TABLE d_bill_charge (
    id           TEXT PRIMARY KEY,
    bill_id      TEXT NOT NULL REFERENCES bill (id) ON DELETE CASCADE,
    pos          INTEGER NOT NULL,
    kind         TEXT NOT NULL CHECK (kind IN ('discount', 'fee', 'tax', 'round')),
    label        TEXT NOT NULL,
    rate_bps     INTEGER,
    amount_minor INTEGER NOT NULL,
    waived       INTEGER NOT NULL DEFAULT 0 CHECK (waived IN (0, 1)),
    UNIQUE (bill_id, pos)
) STRICT;
