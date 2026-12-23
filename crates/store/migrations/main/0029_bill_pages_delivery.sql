-- Vault main.db, migration 29: several photos of one bill, and deliveries.
--
-- bill_page: a bill that is a page of another one (a second screenshot of the
-- same order). The page keeps its own bill row and photo; its lines and the
-- fields the main bill lacked are on the main bill (`bill.details`, each added
-- line with `from: <page bill id>`). `filled` holds those fields and the values
-- given, so taking the page out again removes them and nothing the user typed.
-- kind: page (carries on the bill) or view (the same order shown another way:
-- it fills fields only, its lines never count).

CREATE TABLE bill_page (
    id         TEXT PRIMARY KEY,
    page_id    TEXT NOT NULL REFERENCES bill (id) ON DELETE RESTRICT,
    main_id    TEXT NOT NULL REFERENCES bill (id) ON DELETE RESTRICT,
    page_no    INTEGER NOT NULL CHECK (page_no >= 2),
    kind       TEXT NOT NULL CHECK (kind IN ('page', 'view')),
    filled     TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(filled)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT,
    CHECK (page_id <> main_id)
) STRICT;
CREATE UNIQUE INDEX bill_page_page ON bill_page (page_id) WHERE deleted_at IS NULL;
CREATE INDEX bill_page_main ON bill_page (main_id, page_no) WHERE deleted_at IS NULL;

-- Two bills the user said are not one order: never asked again.
CREATE TABLE bill_not_same (
    id         TEXT PRIMARY KEY,
    a_id       TEXT NOT NULL REFERENCES bill (id) ON DELETE RESTRICT,
    b_id       TEXT NOT NULL REFERENCES bill (id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT,
    CHECK (a_id < b_id)
) STRICT;
CREATE UNIQUE INDEX bill_not_same_pair ON bill_not_same (a_id, b_id) WHERE deleted_at IS NULL;

-- The user's answer to "Received it?", for a payment or for a bill that has no
-- payment yet. No row: `pennywise_core::delivery` guesses. waiting: wait for it
-- (also after "not yet" or a new date); received: it came; not_online: nothing
-- to wait for.
CREATE TABLE delivery (
    id           TEXT PRIMARY KEY,
    txn_id       TEXT REFERENCES txn (id) ON DELETE RESTRICT,
    bill_id      TEXT REFERENCES bill (id) ON DELETE RESTRICT,
    state        TEXT NOT NULL CHECK (state IN ('waiting', 'received', 'not_online')),
    due_on       TEXT CHECK (due_on IS NULL OR due_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    snooze_until TEXT CHECK (snooze_until IS NULL OR snooze_until GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    deleted_at   TEXT,
    CHECK ((txn_id IS NULL) <> (bill_id IS NULL))
) STRICT;
CREATE UNIQUE INDEX delivery_txn ON delivery (txn_id) WHERE deleted_at IS NULL AND txn_id IS NOT NULL;
CREATE UNIQUE INDEX delivery_bill ON delivery (bill_id) WHERE deleted_at IS NULL AND bill_id IS NOT NULL;
