# Widget import (one script per bank)

Carries the widget's hand-made details onto payments that are already in
Pennywise 2.0: categories (the widget's own final category for each row),
payee names you set, notes, splits, and bills (photo, items, taxes, fees,
item photos, bill category). It can never add a payment.

    cd tools/import
    uv run --no-project python import_all.py --user <you> --apply   # every bank in one run, one login
    uv run --no-project python plan.py --user <you>            # envelopes and trips first (dry run)
    uv run --no-project python sbi.py  --user <you>            # dry run: counts only
    uv run --no-project python sbi.py  --user <you> --apply    # write
    uv run --no-project python hdfc.py --user <you> --apply

- All or nothing: if any old payment of that bank is not in Pennywise (or two
  fit the same one), it lists the old ids and changes nothing.
- Old data wins over Pennywise's guesses; a category you set by hand in
  Pennywise stays. Transfers and refunds keep Pennywise's own logic.
- Running it again changes nothing new.
- The widget database is opened read only.

Receipts with no payment in the widget: `scripts/import-receipts.py` (dry run;
`--apply` writes). Run it again after their payments came, to set the old split parts.

`scripts/fix-splits.py` checks every split against the widget (amounts, people,
paid back) and, with `--apply`, adds who had which item where an earlier import
left it out. It never changes an amount.
