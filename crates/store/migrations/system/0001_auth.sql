-- system.db, migration 1. Logins and key slots only.
-- NEVER store amounts, payees, bank names or account numbers here (docs/PRINCIPLES.md 4).

CREATE TABLE vault (
    id             TEXT PRIMARY KEY,     -- opaque UUID; also the folder name under vaults/
    schema_version INTEGER NOT NULL DEFAULT 0,
    size_bytes     INTEGER NOT NULL DEFAULT 0,
    created_at     TEXT NOT NULL
) STRICT;

CREATE TABLE user (
    id             TEXT PRIMARY KEY,
    username       TEXT NOT NULL UNIQUE COLLATE NOCASE,
    role           TEXT NOT NULL CHECK (role IN ('admin', 'user')),
    state          TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'disabled')),
    vault_id       TEXT NOT NULL UNIQUE REFERENCES vault (id) ON DELETE RESTRICT,
    created_at     TEXT NOT NULL,
    last_login_at  TEXT,
    failed_count   INTEGER NOT NULL DEFAULT 0,
    locked_until   TEXT
) STRICT;

CREATE TABLE key_slot (
    id            TEXT PRIMARY KEY,
    user_id       TEXT NOT NULL REFERENCES user (id) ON DELETE RESTRICT,
    kind          TEXT NOT NULL CHECK (kind IN ('password', 'recovery', 'passkey_prf', 'device')),
    kdf           TEXT CHECK (kdf IS NULL OR json_valid(kdf)),
    verifier      BLOB,                  -- SHA-256 of the auth key (password slot)
    nonce         BLOB NOT NULL,
    wrapped_dek   BLOB NOT NULL,
    version       INTEGER NOT NULL DEFAULT 1,
    credential_id TEXT,
    device_id     TEXT,
    expires_at    TEXT,
    created_at    TEXT NOT NULL,
    last_used_at  TEXT
) STRICT;
CREATE UNIQUE INDEX one_password_slot ON key_slot (user_id) WHERE kind = 'password';
CREATE UNIQUE INDEX one_recovery_slot ON key_slot (user_id) WHERE kind = 'recovery';

CREATE TABLE auth_event (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT,
    kind    TEXT NOT NULL,
    at      TEXT NOT NULL
) STRICT;
