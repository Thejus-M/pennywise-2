-- What there was to know about a payment (its note, its bill, the user's picks for its payee) when the AI
-- was asked. With other facts later, a payment that got no answer is asked about again. NULL: asked
-- before facts were kept.
ALTER TABLE category_guess ADD COLUMN facts_seen TEXT;
