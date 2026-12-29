-- Vault blobs.db, migration 8: what a bill photo says about itself (time, camera, place; see exif.rs), read
-- once: when the photo is saved, and for an older photo when its info opens for the first time. The place
-- where a photo was made is private: it is here only, encrypted like the photo, and nothing works with it.
-- `name`, `way`: what the file was called and how it came, as the app said at the upload.

CREATE TABLE photo_fact (
    blob_id TEXT PRIMARY KEY,
    facts   TEXT NOT NULL CHECK (json_valid(facts)),
    name    TEXT CHECK (name IS NULL OR length(name) <= 200),
    way     TEXT CHECK (way IS NULL OR length(way) <= 40)
) STRICT;
