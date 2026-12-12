-- pw:foreign-keys-off
-- Vault main.db, migration 17: more banks (HDFC, ICICI, Axis, INDmoney).
--
-- SQLite cannot change a CHECK in place, so `connector` is rebuilt (the
-- "12 steps" in https://sqlite.org/lang_altertable.html). The marker on the
-- first line makes `migrate.rs` turn foreign keys off for this migration (it
-- cannot be done inside the transaction) and run `PRAGMA foreign_key_check`
-- before the commit. The columns, their order and every row stay the same;
-- `connector_account` and `import_run` keep pointing at `connector` by name.
-- The history and delete-guard triggers are made again after the migration.

CREATE TABLE connector_new (
    id          TEXT PRIMARY KEY,
    bank        TEXT NOT NULL CHECK (bank IN ('sbi', 'hdfc', 'icici', 'axis', 'indmoney')),
    label       TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 60),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT
) STRICT;

INSERT INTO connector_new (id, bank, label, created_at, updated_at, deleted_at)
    SELECT id, bank, label, created_at, updated_at, deleted_at FROM connector;

DROP TABLE connector;
ALTER TABLE connector_new RENAME TO connector;
