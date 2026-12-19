-- Vault main.db, migration 27: the user's own rules ("when a payment looks like this, do that").
--
-- `cond` and `act` are JSON in the shape of `pennywise_core::rule::{Cond, Act}`. Rules run in
-- `position` order; the first that matches a payment sets its category, kind, income source
-- and review mark (never over a pick the user made on that payment) and may add it to a trip.
-- `d_rule_hit` is derived (rebuilt with the payment): which rule matched, and its trip.

CREATE TABLE custom_rule (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    position   INTEGER NOT NULL CHECK (position >= 0),
    enabled    INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    cond       TEXT NOT NULL CHECK (json_valid(cond) AND length(cond) <= 4000),
    act        TEXT NOT NULL CHECK (json_valid(act) AND length(act) <= 2000),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;
CREATE INDEX custom_rule_order ON custom_rule (position) WHERE deleted_at IS NULL;

CREATE TABLE d_rule_hit (
    txn_id  TEXT PRIMARY KEY REFERENCES txn (id) ON DELETE CASCADE,
    rule_id TEXT NOT NULL,
    trip_id TEXT
) STRICT;
CREATE INDEX d_rule_hit_trip ON d_rule_hit (trip_id) WHERE trip_id IS NOT NULL;
CREATE INDEX d_rule_hit_rule ON d_rule_hit (rule_id);
