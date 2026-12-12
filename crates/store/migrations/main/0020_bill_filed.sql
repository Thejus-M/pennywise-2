-- Vault main.db, migration 20: a bill photo the user files without a payment.
-- cash: paid in cash, so no bank line will come; ignored: not a bill (a menu,
-- a screenshot). A filed bill is never linked or suggested.
ALTER TABLE bill ADD COLUMN filed_as TEXT
    CHECK (filed_as IS NULL OR filed_as IN ('cash', 'ignored'));
