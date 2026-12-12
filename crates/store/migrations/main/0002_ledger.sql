-- Vault main.db, migration 2: the ledger (docs/DATA-MODEL.md R1-R9).
-- Closed lists in CHECKs must equal the enums in crates/core (tested in
-- crates/store/tests/ledger.rs). Dates are local booking dates, YYYY-MM-DD.
-- Money is signed integer minor units from the account's view: money in is positive.

CREATE TABLE account (
    id                TEXT PRIMARY KEY,
    name              TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    kind              TEXT NOT NULL CHECK (kind IN ('savings', 'current', 'credit_card', 'wallet', 'upi_lite', 'cash', 'fd', 'rd', 'ppf', 'epf', 'vpf', 'nps', 'mutual_fund', 'broker', 'bond', 'gold', 'property', 'vehicle', 'insurance', 'loan', 'lent', 'other_asset', 'other_liability')),
    class             TEXT NOT NULL CHECK (class IN ('asset', 'liability')),
    tracking          TEXT NOT NULL CHECK (tracking IN ('ledger', 'valuation', 'both')),
    liquidity         TEXT NOT NULL CHECK (liquidity IN ('instant', 'days', 'locked', 'illiquid')),
    locked_until      TEXT CHECK (locked_until IS NULL OR locked_until GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    purpose           TEXT NOT NULL CHECK (purpose IN ('salary', 'spending', 'emergency', 'savings', 'goal', 'investment', 'retirement', 'business', 'other')),
    currency          TEXT NOT NULL DEFAULT 'INR' CHECK (length(currency) = 3),
    institution       TEXT CHECK (institution IS NULL OR length(institution) <= 60),
    last4             TEXT CHECK (last4 IS NULL OR last4 GLOB '[0-9][0-9][0-9][0-9]'),
    -- The balance at the END of opening_date; later payments add to it.
    opening_minor     INTEGER NOT NULL DEFAULT 0,
    opening_date      TEXT NOT NULL CHECK (opening_date GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    min_balance_minor INTEGER,
    sort              INTEGER NOT NULL DEFAULT 0,
    archived_at       TEXT,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    deleted_at        TEXT
) STRICT;

CREATE TABLE card_terms (
    account_id    TEXT PRIMARY KEY REFERENCES account (id) ON DELETE RESTRICT,
    limit_minor   INTEGER CHECK (limit_minor IS NULL OR limit_minor >= 0),
    statement_day INTEGER CHECK (statement_day IS NULL OR statement_day BETWEEN 1 AND 31),
    due_day       INTEGER CHECK (due_day IS NULL OR due_day BETWEEN 1 AND 31),
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    deleted_at    TEXT
) STRICT;

CREATE TABLE category (
    id           TEXT PRIMARY KEY,
    -- Built-in key from rules/categories/*.toml; NULL for the user's own categories.
    key          TEXT,
    parent_id    TEXT REFERENCES category (id) ON DELETE RESTRICT,
    name         TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 40),
    flow_default TEXT NOT NULL CHECK (flow_default IN ('income', 'expense', 'refund', 'reimbursement', 'transfer', 'lent', 'borrowed', 'repaid', 'loan_disbursal', 'adjustment')),
    nature       TEXT CHECK (nature IS NULL OR nature IN ('essential', 'discretionary')),
    fixity       TEXT CHECK (fixity IS NULL OR fixity IN ('fixed', 'variable')),
    report_group TEXT NOT NULL,
    color        TEXT CHECK (color IS NULL OR color GLOB '#[0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f]'),
    sort         INTEGER NOT NULL DEFAULT 0,
    archived_at  TEXT,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    deleted_at   TEXT
) STRICT;
CREATE UNIQUE INDEX category_by_key ON category (key) WHERE key IS NOT NULL AND deleted_at IS NULL;
CREATE INDEX category_by_parent ON category (parent_id);

CREATE TABLE income_source (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    kind       TEXT NOT NULL CHECK (kind IN ('salary', 'bonus', 'freelance', 'business', 'interest', 'dividend', 'rent', 'capital_gain', 'gift', 'other')),
    regular    INTEGER NOT NULL DEFAULT 0 CHECK (regular IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
) STRICT;

-- A payee-wide correction (category, flow) lives on the payee row.
CREATE TABLE payee (
    id               TEXT PRIMARY KEY,
    name             TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    category_id      TEXT REFERENCES category (id) ON DELETE RESTRICT,
    flow             TEXT CHECK (flow IS NULL OR flow IN ('income', 'expense', 'refund', 'reimbursement', 'transfer', 'lent', 'borrowed', 'repaid', 'loan_disbursal', 'adjustment')),
    income_source_id TEXT REFERENCES income_source (id) ON DELETE RESTRICT,
    merged_into      TEXT REFERENCES payee (id) ON DELETE RESTRICT,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    deleted_at       TEXT
) STRICT;

-- One real payment. Bank lines (observations, Phase 2 import) link to it; the user's
-- own data (txn_user, txn_alloc) is keyed by txn.id and is never detached.
CREATE TABLE txn (
    id           TEXT PRIMARY KEY,
    account_id   TEXT NOT NULL REFERENCES account (id) ON DELETE RESTRICT,
    booked_on    TEXT NOT NULL CHECK (booked_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    value_on     TEXT CHECK (value_on IS NULL OR value_on GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    amount_minor INTEGER NOT NULL CHECK (amount_minor <> 0 AND abs(amount_minor) <= 1000000000000000),
    currency     TEXT NOT NULL DEFAULT 'INR' CHECK (length(currency) = 3),
    rail         TEXT NOT NULL DEFAULT 'unknown' CHECK (rail IN ('upi', 'upi_lite', 'upi_credit', 'card_pos', 'card_online', 'netbanking', 'imps', 'neft', 'rtgs', 'nach', 'atm', 'cash', 'cheque', 'wallet', 'internal', 'unknown')),
    status       TEXT NOT NULL DEFAULT 'settled' CHECK (status IN ('pending', 'settled', 'lapsed', 'reversed', 'void')),
    -- The bank's narration, or what the user typed for a manual payment.
    text         TEXT NOT NULL CHECK (length(text) <= 500),
    payee_key    TEXT,
    origin       TEXT NOT NULL CHECK (origin IN ('manual', 'import')),
    merged_into  TEXT REFERENCES txn (id) ON DELETE RESTRICT,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    deleted_at   TEXT
) STRICT;
CREATE INDEX txn_by_account ON txn (account_id, booked_on);
CREATE INDEX txn_by_date ON txn (booked_on, id);

-- What the user said about one txn (classification source 1).
CREATE TABLE txn_user (
    txn_id           TEXT PRIMARY KEY REFERENCES txn (id) ON DELETE RESTRICT,
    category_id      TEXT REFERENCES category (id) ON DELETE RESTRICT,
    payee_id         TEXT REFERENCES payee (id) ON DELETE RESTRICT,
    flow             TEXT CHECK (flow IS NULL OR flow IN ('income', 'expense', 'refund', 'reimbursement', 'transfer', 'lent', 'borrowed', 'repaid', 'loan_disbursal', 'adjustment')),
    income_source_id TEXT REFERENCES income_source (id) ON DELETE RESTRICT,
    note             TEXT CHECK (note IS NULL OR length(note) <= 1000),
    reviewed_at      TEXT,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    deleted_at       TEXT
) STRICT;

-- Allocation lines (R3): when present, they sum exactly to the txn amount.
CREATE TABLE txn_alloc (
    id               TEXT PRIMARY KEY,
    txn_id           TEXT NOT NULL REFERENCES txn (id) ON DELETE RESTRICT,
    line_no          INTEGER NOT NULL CHECK (line_no BETWEEN 1 AND 50),
    amount_minor     INTEGER NOT NULL CHECK (amount_minor <> 0),
    category_id      TEXT REFERENCES category (id) ON DELETE RESTRICT,
    flow             TEXT CHECK (flow IS NULL OR flow IN ('income', 'expense', 'refund', 'reimbursement', 'transfer', 'lent', 'borrowed', 'repaid', 'loan_disbursal', 'adjustment')),
    income_source_id TEXT REFERENCES income_source (id) ON DELETE RESTRICT,
    note             TEXT CHECK (note IS NULL OR length(note) <= 200),
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    deleted_at       TEXT
) STRICT;
CREATE UNIQUE INDEX txn_alloc_line ON txn_alloc (txn_id, line_no) WHERE deleted_at IS NULL;

CREATE TABLE balance_reading (
    id           TEXT PRIMARY KEY,
    account_id   TEXT NOT NULL REFERENCES account (id) ON DELETE RESTRICT,
    as_of        TEXT NOT NULL CHECK (as_of GLOB '[12][0-9][0-9][0-9]-[01][0-9]-[0-3][0-9]'),
    amount_minor INTEGER NOT NULL,
    source       TEXT NOT NULL CHECK (source IN ('user', 'statement', 'import')),
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    deleted_at   TEXT
) STRICT;
CREATE INDEX balance_reading_by_account ON balance_reading (account_id, as_of);

-- ------------------------------------------------------------ derived (rebuilt)
-- No history, no delete guard. derive.rs keeps them equal to a full recompute;
-- `pw check --derived` compares. A later migration may drop and recreate them.

-- One row per counted txn line: line_no 0 is a txn without allocation lines.
CREATE TABLE d_txn (
    txn_id           TEXT NOT NULL,
    line_no          INTEGER NOT NULL,
    account_id       TEXT NOT NULL,
    booked_on        TEXT NOT NULL,
    month            TEXT NOT NULL,
    fy               INTEGER NOT NULL,
    weekday          INTEGER NOT NULL,
    amount_minor     INTEGER NOT NULL,
    -- NULL: money in that nobody classified yet. It is not counted anywhere.
    flow             TEXT,
    category_id      TEXT,
    cat_source       TEXT NOT NULL,
    payee_id         TEXT,
    income_source_id TEXT,
    rail             TEXT NOT NULL,
    nature           TEXT,
    fixity           TEXT,
    report_group     TEXT,
    income_minor     INTEGER NOT NULL,
    expense_minor    INTEGER NOT NULL,
    moved_minor      INTEGER NOT NULL,
    basis            TEXT NOT NULL,
    reviewed         INTEGER NOT NULL,
    search           TEXT NOT NULL,
    PRIMARY KEY (txn_id, line_no)
) STRICT;
CREATE INDEX d_txn_by_month ON d_txn (month, category_id);
CREATE INDEX d_txn_by_date ON d_txn (booked_on, txn_id);
CREATE INDEX d_txn_by_account ON d_txn (account_id, booked_on);

CREATE TABLE d_month (
    month                 TEXT PRIMARY KEY,
    income_minor          INTEGER NOT NULL,
    expense_minor         INTEGER NOT NULL,
    refund_minor          INTEGER NOT NULL,
    essential_minor       INTEGER NOT NULL,
    discretionary_minor   INTEGER NOT NULL,
    fixed_minor           INTEGER NOT NULL,
    variable_minor        INTEGER NOT NULL,
    moved_minor           INTEGER NOT NULL,
    unclassified_in_minor INTEGER NOT NULL,
    n_txn                 INTEGER NOT NULL,
    n_uncategorised       INTEGER NOT NULL,
    n_unclassified_in     INTEGER NOT NULL,
    n_to_review           INTEGER NOT NULL
) STRICT;

-- category_id '' is "no category".
CREATE TABLE d_month_category (
    month         TEXT NOT NULL,
    category_id   TEXT NOT NULL,
    income_minor  INTEGER NOT NULL,
    expense_minor INTEGER NOT NULL,
    moved_minor   INTEGER NOT NULL,
    n             INTEGER NOT NULL,
    PRIMARY KEY (month, category_id)
) STRICT;

CREATE TABLE d_balance (
    account_id    TEXT PRIMARY KEY,
    ledger_minor  INTEGER NOT NULL,
    last_txn_on   TEXT,
    reading_minor INTEGER,
    reading_on    TEXT,
    -- ledger balance at reading_on minus the reading; never corrected automatically.
    gap_minor     INTEGER
) STRICT;
