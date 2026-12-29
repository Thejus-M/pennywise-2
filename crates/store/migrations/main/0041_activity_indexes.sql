-- The Activity page and the checks after an unlock read the command log from its end or by name. Without
-- an index each look read every command with all its arguments (a bill's can be a megabyte).
-- Every column that the list of commands shows is in the index, so the arguments stay unread.
CREATE INDEX command_log_done ON command_log (seq_to, seq_from, cmd_id, name, client, at)
  WHERE outcome = 'ok' AND seq_from IS NOT NULL;
CREATE INDEX command_log_by_name ON command_log (name, outcome, seq_to);
-- Older imports saved every waiting bill again as it was, some with a megabyte of pictures inside. The
-- Activity page says nothing about such a save; this small list lets it pass over the row unread.
CREATE INDEX history_same_bill ON history (seq)
  WHERE tbl = 'bill' AND op = 'update'
    AND json_remove(new, '$.updated_at') = json_remove(old, '$.updated_at');
-- The history of one payment: which rows of a bill named it. Without these it searched the text of every
-- row of every bill, a minute on a large vault.
CREATE INDEX history_bill_new ON history (json_extract(new, '$.txn_id')) WHERE tbl = 'bill';
CREATE INDEX history_bill_old ON history (json_extract(old, '$.txn_id')) WHERE tbl = 'bill';
