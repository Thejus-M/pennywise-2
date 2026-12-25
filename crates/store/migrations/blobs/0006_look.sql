-- Vault blobs.db, migration 6: a very small look of each bill photo (16 by 24 greys), to find the same
-- picture in another file. Worked out from the photo; '' for one that does not open.

CREATE TABLE blob_look (
    blob_id TEXT PRIMARY KEY,
    look    TEXT NOT NULL
) STRICT, WITHOUT ROWID;
