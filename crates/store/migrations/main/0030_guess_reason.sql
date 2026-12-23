-- The AI says why it picked a category, and it also looks at payments that
-- have one already (payments with a note, or the user pressed Ask AI).
ALTER TABLE category_guess ADD COLUMN reason TEXT;
-- The category the payment had when the model was asked ("id:source"); NULL
-- when it had none. The guess waits as "Change to X?" only while the payment
-- still has exactly this category.
ALTER TABLE category_guess ADD COLUMN over TEXT;
-- Category ids the user said no to (a JSON list, newest last).
ALTER TABLE category_guess ADD COLUMN rejected TEXT NOT NULL DEFAULT '[]';
-- The note the model read. A different note later is asked about again.
ALTER TABLE category_guess ADD COLUMN note_seen TEXT;
