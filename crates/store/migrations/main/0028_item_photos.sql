-- Vault main.db, migration 28: a photo of each bill item, cut from the bill's
-- photo (the "re-crop" tool). Derived data: it can be made again from the bill
-- photo and the items, so like `d_bill_item` it has no history. The picture
-- itself is a blob in blobs.db (by its SHA-256).

CREATE TABLE d_bill_item_photo (
    id         TEXT PRIMARY KEY,
    bill_id    TEXT NOT NULL REFERENCES bill (id) ON DELETE CASCADE,
    line       INTEGER NOT NULL CHECK (line >= 0),
    blob_id    TEXT NOT NULL CHECK (length(blob_id) = 64),
    x          INTEGER,
    y          INTEGER,
    w          INTEGER,
    h          INTEGER,
    confidence REAL,
    made_at    TEXT NOT NULL,
    UNIQUE (bill_id, line)
) STRICT;
