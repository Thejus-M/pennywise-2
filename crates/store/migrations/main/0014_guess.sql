-- A category the local model suggests for a payment with none. Only a
-- suggestion: it is never counted, and the user takes it (txn.categorise) or
-- dismisses it. A cache, not history: no undo, rows are replaced or removed.
CREATE TABLE category_guess (
    txn_id      TEXT PRIMARY KEY REFERENCES txn (id) ON DELETE CASCADE,
    -- NULL: the model was asked and had no answer (so it is not asked again).
    category_id TEXT REFERENCES category (id) ON DELETE CASCADE,
    model       TEXT NOT NULL CHECK (length(model) BETWEEN 1 AND 64),
    created_at  TEXT NOT NULL
) STRICT;
