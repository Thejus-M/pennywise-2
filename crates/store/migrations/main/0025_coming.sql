-- Vault main.db, migration 25: tables the coming features need, so each can be
-- built without changing what existing rows mean (docs/DB-AUDIT.md).
-- Columns are minimal; a feature may add columns in its own migration.

-- Push and in-app notices: fetch result, bill due, sync failed.
CREATE TABLE notification (
    id         TEXT PRIMARY KEY,
    kind       TEXT NOT NULL CHECK (length(kind) BETWEEN 1 AND 40),
    title      TEXT NOT NULL CHECK (length(title) <= 120),
    body       TEXT CHECK (body IS NULL OR length(body) <= 500),
    ref_kind   TEXT CHECK (ref_kind IS NULL OR length(ref_kind) <= 40),
    ref_id     TEXT,
    due_on     TEXT CHECK (due_on IS NULL OR due_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    read_at    TEXT,
    sent_at    TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;
CREATE INDEX notification_unread ON notification (created_at) WHERE deleted_at IS NULL AND read_at IS NULL;

-- A browser or phone that takes push notices (the endpoint is a secret of the device).
CREATE TABLE push_subscription (
    id         TEXT PRIMARY KEY,
    endpoint   TEXT NOT NULL CHECK (length(endpoint) <= 1000),
    p256dh     TEXT NOT NULL,
    auth       TEXT NOT NULL,
    label      TEXT CHECK (label IS NULL OR length(label) <= 80),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;
CREATE UNIQUE INDEX push_subscription_endpoint ON push_subscription (endpoint) WHERE deleted_at IS NULL;

-- Tags on payments (saved views).
CREATE TABLE tag (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 40),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;
CREATE UNIQUE INDEX tag_name ON tag (lower(name)) WHERE deleted_at IS NULL;

CREATE TABLE txn_tag (
    tag_id     TEXT NOT NULL REFERENCES tag (id) ON DELETE RESTRICT,
    txn_id     TEXT NOT NULL REFERENCES txn (id) ON DELETE RESTRICT,
    updated_at TEXT NOT NULL,
    deleted_at TEXT,
    PRIMARY KEY (tag_id, txn_id)
) STRICT;

-- A claim: an expense waiting for someone (an employer) to pay it back.
CREATE TABLE claim (
    id               TEXT PRIMARY KEY,
    expense_txn_id   TEXT NOT NULL REFERENCES txn (id) ON DELETE RESTRICT,
    credit_txn_id    TEXT REFERENCES txn (id) ON DELETE RESTRICT,
    status           TEXT NOT NULL CHECK (status IN ('expected', 'received', 'written_off')),
    amount_minor     INTEGER NOT NULL CHECK (amount_minor > 0),
    note             TEXT CHECK (note IS NULL OR length(note) <= 500),
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    deleted_at       TEXT,
    CHECK ((status = 'received') = (credit_txn_id IS NOT NULL))
) STRICT;

-- Insights and frozen reports (docs/INSIGHTS.md).
CREATE TABLE insight (
    id          TEXT PRIMARY KEY,
    rule_id     TEXT NOT NULL,
    period      TEXT NOT NULL,
    evidence    TEXT NOT NULL CHECK (json_valid(evidence)),
    basis       TEXT NOT NULL CHECK (basis IN ('verified', 'user', 'derived', 'estimated', 'projection')),
    fingerprint TEXT NOT NULL,
    status      TEXT NOT NULL CHECK (status IN ('new', 'seen', 'dismissed', 'acted')),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT
) STRICT;
CREATE UNIQUE INDEX insight_fp ON insight (fingerprint) WHERE deleted_at IS NULL;

CREATE TABLE report (
    id            TEXT PRIMARY KEY,
    kind          TEXT NOT NULL CHECK (kind IN ('month', 'fy', 'custom')),
    period_key    TEXT NOT NULL,
    input_seq     INTEGER NOT NULL,
    rules_version TEXT NOT NULL,
    body          TEXT NOT NULL CHECK (json_valid(body)),
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    deleted_at    TEXT
) STRICT;
CREATE INDEX report_period ON report (kind, period_key) WHERE deleted_at IS NULL;

-- Offline writes: the phone queues a command with an id; the server remembers
-- the ids it applied, so a replay after a lost reply changes nothing twice.
-- (Not user data, so no history.)
CREATE TABLE _client_op (
    op_id      TEXT PRIMARY KEY CHECK (length(op_id) BETWEEN 8 AND 64),
    applied_at TEXT NOT NULL,
    result     TEXT
) STRICT;
