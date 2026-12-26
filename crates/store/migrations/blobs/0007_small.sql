-- Vault blobs.db, migration 7: a small copy of each bill photo for the lists, so that a list does not
-- load every photo in full size. Made from the photo when it is asked for the first time; empty for one
-- that needs none or does not open.

CREATE TABLE blob_small (
    blob_id TEXT PRIMARY KEY,
    jpeg    BLOB NOT NULL
) STRICT;
