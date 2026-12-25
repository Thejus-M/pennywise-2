-- Vault main.db, migration 34: the user's vehicles, and the vehicle that a petrol payment was for.
-- What a payment was for is set by the user only: nothing here is ever guessed and saved.
CREATE TABLE vehicle (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    kind       TEXT NOT NULL CHECK (kind IN ('car', 'bike', 'scooter', 'other')),
    model      TEXT CHECK (model IS NULL OR length(model) <= 80),
    plate      TEXT CHECK (plate IS NULL OR length(plate) <= 20),
    fuel       TEXT CHECK (fuel IS NULL OR fuel IN ('petrol', 'diesel', 'cng', 'electric')),
    tank_ml    INTEGER CHECK (tank_ml IS NULL OR tank_ml BETWEEN 500 AND 500000),
    year       INTEGER CHECK (year IS NULL OR year BETWEEN 1900 AND 2100),
    -- A picture in blobs.db (its hash), and where it and the text about the model come from.
    blob_id    TEXT,
    about      TEXT CHECK (about IS NULL OR length(about) <= 1000),
    source_url TEXT CHECK (source_url IS NULL OR length(source_url) <= 500),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;

CREATE TABLE txn_vehicle (
    txn_id     TEXT PRIMARY KEY REFERENCES txn (id) ON DELETE RESTRICT,
    vehicle_id TEXT NOT NULL REFERENCES vehicle (id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;
CREATE INDEX txn_vehicle_of ON txn_vehicle (vehicle_id) WHERE deleted_at IS NULL;
