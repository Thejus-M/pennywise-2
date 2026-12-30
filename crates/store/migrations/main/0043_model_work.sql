-- Vault main.db, migration 43: more about each answer of a model: how long it waited for the server at home,
-- why this computer answered and not the server, and the answer itself. The answer can hold the text of a
-- bill: it is here only, in the vault, for the user's eyes. Nothing is worked out from it.
ALTER TABLE model_time ADD COLUMN wait_s REAL;
ALTER TABLE model_time ADD COLUMN why TEXT CHECK (why IS NULL OR length(why) <= 20);
ALTER TABLE model_time ADD COLUMN said TEXT CHECK (said IS NULL OR length(said) <= 20000);
