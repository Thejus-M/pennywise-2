-- What a fetch could not read, in words for the user (a JSON list): shown on
-- the Accounts page until the next fetch.
ALTER TABLE import_run ADD COLUMN notes TEXT;
