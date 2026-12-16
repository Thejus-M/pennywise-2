-- Account health reads observations per account and per run; without these
-- it scanned the whole table once per import run (seconds on a real vault).
CREATE INDEX observation_by_account ON observation (account_id, run_id);
CREATE INDEX observation_by_run ON observation (run_id, account_id, ordinal);
