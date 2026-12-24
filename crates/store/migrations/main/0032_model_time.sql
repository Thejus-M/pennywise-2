-- Vault main.db, migration 32: how long each answer of the local model took.
-- A log of the machine, not of the money: no text of a bill or a payment is
-- here, there is no undo and nothing is worked out from it.
CREATE TABLE model_time (
    id            INTEGER PRIMARY KEY,
    at            TEXT NOT NULL,
    -- read, retry, kind, display, classify, same, guess
    job           TEXT NOT NULL CHECK (length(job) BETWEEN 1 AND 20),
    model         TEXT NOT NULL CHECK (length(model) BETWEEN 1 AND 64),
    seconds       REAL NOT NULL CHECK (seconds >= 0),
    -- Of those: loading the model, reading the question, writing the answer.
    load_s        REAL,
    prompt_s      REAL,
    answer_s      REAL,
    prompt_tokens INTEGER,
    answer_tokens INTEGER,
    -- 0: the model gave no usable answer.
    ok            INTEGER NOT NULL CHECK (ok IN (0, 1)),
    -- The bill it was about; it may be gone.
    bill_id       TEXT
) STRICT;
CREATE INDEX model_time_at ON model_time (at);
