-- Vault main.db, migration 16: the card network of an account (VISA, RuPay,
-- Mastercard...), so the app can show its mark next to the account name.
ALTER TABLE account ADD COLUMN network TEXT
    CHECK (network IS NULL OR network IN ('visa', 'mastercard', 'rupay', 'amex', 'diners'));
