-- system.db, migration 2: sessions, invites, TOTP. Still no financial data.

CREATE TABLE session (
    token_hash   BLOB PRIMARY KEY,          -- SHA-256 of the cookie token
    user_id      TEXT NOT NULL REFERENCES user (id) ON DELETE RESTRICT,
    csrf         TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    last_seen_at TEXT NOT NULL,
    expires_at   TEXT NOT NULL,
    revoked_at   TEXT
) STRICT;
CREATE INDEX session_by_user ON session (user_id);

CREATE TABLE invite (
    token_hash BLOB PRIMARY KEY,            -- SHA-256 of the invite token
    role       TEXT NOT NULL CHECK (role IN ('admin', 'user')),
    created_by TEXT REFERENCES user (id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    used_by    TEXT REFERENCES user (id) ON DELETE RESTRICT,
    used_at    TEXT
) STRICT;

CREATE TABLE totp (
    user_id      TEXT PRIMARY KEY REFERENCES user (id) ON DELETE RESTRICT,
    secret_sealed BLOB NOT NULL,            -- sealed with the server key, AAD "totp|<user_id>"
    confirmed_at TEXT,                      -- NULL until the user proves one code
    last_step    INTEGER NOT NULL DEFAULT 0 -- refuses reuse of a code
) STRICT;

CREATE TABLE totp_backup (
    user_id   TEXT NOT NULL REFERENCES user (id) ON DELETE RESTRICT,
    code_hash BLOB NOT NULL,
    used_at   TEXT,
    PRIMARY KEY (user_id, code_hash)
) STRICT;
