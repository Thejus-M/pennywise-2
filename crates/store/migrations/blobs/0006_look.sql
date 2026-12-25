-- Vault blobs.db, migration 6: a very small look of each bill photo (16 by 24 greys), to find the same
-- picture in another file. Worked out from the photo; '' for one that does not open.

CREATE TABLE blob_look (
    blob_id TEXT PRIMARY KEY,
    look    TEXT NOT NULL
) STRICT, WITHOUT ROWID;

-- What a person set for the models and pictures of their own bills (crates/server/src/tune.rs), the key of
-- their own model server with it: that is why it is here and not in `setting`, which the app can read.
-- No value: the default.
CREATE TABLE own_set (
    key   TEXT PRIMARY KEY,
    value TEXT
) STRICT, WITHOUT ROWID;
