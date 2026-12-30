-- Vault main.db, migration 44: the model may also name a better category that is not there yet: a new
-- subcategory under a listed one, or a new top category, with an icon word. JSON, or NULL.
ALTER TABLE category_guess ADD COLUMN suggest TEXT CHECK (suggest IS NULL OR length(suggest) <= 300);
