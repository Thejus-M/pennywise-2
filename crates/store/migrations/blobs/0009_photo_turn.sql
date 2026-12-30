-- Vault blobs.db, migration 9: how far a photo has to be turned to stand upright (clockwise, after its own
-- Exif turn). Worked out once, without a model; the user's own turn stays. The photo itself never changes.
CREATE TABLE photo_turn (
    blob_id TEXT PRIMARY KEY,
    turn    INTEGER NOT NULL CHECK (turn IN (0, 90, 180, 270)),
    by_user INTEGER NOT NULL DEFAULT 0 CHECK (by_user IN (0, 1))
) STRICT;
