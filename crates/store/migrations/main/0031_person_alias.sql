-- Vault main.db, migration 31: the other names of a person. "ASHA K" in the bank's
-- text and "Asha" in my splits are one friend; after a merge or a rename the old
-- name still finds the person (a waiting bill, an import, an older screen).
CREATE TABLE person_alias (
    id         TEXT PRIMARY KEY,
    person_id  TEXT NOT NULL REFERENCES person (id) ON DELETE RESTRICT,
    name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;
CREATE UNIQUE INDEX person_alias_one ON person_alias (lower(name)) WHERE deleted_at IS NULL;
CREATE INDEX person_alias_of ON person_alias (person_id) WHERE deleted_at IS NULL;
