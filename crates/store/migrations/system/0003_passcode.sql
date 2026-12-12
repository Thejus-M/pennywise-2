-- Wrong passcode tries on a device slot; at 5 the slot is removed and the
-- password is needed again.
ALTER TABLE key_slot ADD COLUMN tries INTEGER NOT NULL DEFAULT 0;
