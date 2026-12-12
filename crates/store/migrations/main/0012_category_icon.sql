-- Vault main.db, migration 12: an icon for a category the user made (an icon
-- name from the app's icon set); built-in categories keep the icon of their key.
ALTER TABLE category ADD COLUMN icon TEXT CHECK (icon IS NULL OR (length(icon) BETWEEN 1 AND 40 AND icon GLOB '[a-z0-9-]*'));
