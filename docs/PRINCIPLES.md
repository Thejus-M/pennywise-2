# Pennywise 2.0 — principles

These six principles are hard requirements. A change that breaks one of them is a
bug, even if every test passes. Each principle names how the code enforces it and
which check proves it. `pw check` runs the invariants after every import, at every
unlock and in CI.

## 1. Single source of truth

**Every payment, refund, transfer and split must reconcile without double-counting.**

- Each user's vault (`main.db`) is the only truth for that user. There are no JSON
  state files and no second copies of data in other processes.
- One bank payment is one `txn`, whatever number of bank lines (page, pending,
  statement) describe it. Lines are `observation`s linked by `obs_link`.
- Every `txn` (or each of its allocation lines) gets exactly one `flow` in
  `d_txn`: income, expense, refund, reimbursement, transfer, lent, borrowed,
  repaid, loan_disbursal or adjustment. The effect of each flow on income,
  expense, savings and net worth is defined once, in `crates/core`
  (`docs/DATA-MODEL.md` R2). Totals are sums over `d_txn` only, never computed
  again somewhere else.
- Every store of value or debt is an account (cash, FD, MF, EPF, loans …). A card
  bill payment, a SIP, an ATM withdrawal and a loan's principal are transfers,
  never expenses.
- A UPI payment funded by a credit card is one txn on the card account; the rail
  (`upi_credit`) is a separate field. A UPI app's record of it is an observation.
- One copy of each money rule, in `crates/core` (the PWA uses the same code as WASM).

**Invariants (`pw check`):**
- every live `txn` has exactly one `d_txn` row, and `d_*` equals a full recompute;
- no observation links to two txns; a merged txn (`merged_into`) is never counted;
- a txn is in at most one transfer pair; both sides of a pair are counted as
  transfer (net 0), except the stated fee;
- a refund's linked amounts never exceed the original payment;
- a txn's allocation lines sum exactly to the txn amount;
- a split's shares plus my share equal the split total, to the paisa;
- settlements never allocate more than a person owes on a split;
- the month totals equal the sum of the month's `d_txn.my_cost`.

## 2. Auditability

**Every payment has a change history and undo.**

- Every write is a command with a `cmd_id`, recorded in `command_log` with its
  outcome (ok, rejected, conflict).
- Triggers write `history` (old and new row as JSON) for every user table. They
  are generated after each migration, and a test fails if any user table lacks them.
- Nothing is hard-deleted: foreign keys are `ON DELETE RESTRICT`, rows use
  `deleted_at`, duplicates use `merged_into`. A delete trigger refuses deletes
  unless the purge function is on (only `pw purge`).
- `undo{cmd_id}` applies the inverse from `history` as a new command. If a row
  changed since, it returns a conflict instead of overwriting.
- Each transaction's detail view shows its history.

## 3. Financial accuracy

**Account balances must reconcile against opening balances and transactions.**

- Money is integer minor units (paise). No floats anywhere in money paths. Split
  maths use integer largest-remainder, so parts sum exactly.
- Rates are basis points and units (MF units, grams) are millionths; one `core`
  function multiplies units by price, with one rounding rule.
- Each account has a `tracking` mode. A `ledger` account has an opening balance
  and date, and `d_balance` = opening + the sum of settled txns after that date.
  A `valuation` account (MF, EPF, gold, property …) takes its value from
  valuations, and its contributions must equal its recorded cost basis.
- Dates are the bank's local booking date. Month, weekday and financial year are
  derived from it with the vault's timezone and `fy_start_month` (default April).
- Every figure carries a basis: verified, user, derived, estimated or projection.
  An estimate (tax, amortisation, a forecast, a return scenario) is never shown
  as a fact.
- Every bank balance reading (`balance_reading`, statement opening and closing,
  card `card_state`) is compared with `d_balance`. A gap is shown on the account
  and goes to the review queue. It is never hidden or auto-corrected.
- What a card owes is the bank's own total plus the payments after it, never the
  payments alone (`pennywise_core::card`). The one correction made by itself:
  once per card, unsettled spends leave an opening balance that an older version
  worked out from the whole total. The user can accept a difference
  (`card.accept_bank`); it is undoable and changes no payment.
- An import whose opening + lines ≠ closing is flagged and held.
- A card's unbilled total must equal its unbilled txns.

## 4. Privacy

**Strict isolation between users, with encrypted personal data.**

- One SQLCipher vault per user, encrypted with a per-user key that only the
  user's password, recovery code or passkey can unwrap (`docs/SECURITY.md`).
- Request code reaches a vault only through `UserDb`, built from the session. No
  route, job or query takes a user id, vault id or path.
- `system.db`, logs, argv, env and `/tmp` never hold amounts, payees, bank names or
  account numbers. Canary tests scan them.
- No data is shared between users, ever. People in splits are names inside the
  user's own vault.
- Fetchers and parsers run sandboxed with no access to any vault.

## 5. Progressive intelligence

**Rules and user corrections first, AI suggestions second.**

The category and payee of a txn come from the first source that applies, in this
order. `d_txn.cat_source` records which one won:

1. the user's correction for this txn;
2. the user's correction for this payee;
3. the receipt (items the user confirmed);
4. the user's rules, by priority;
5. built-in defaults (for example the bank's own transfer markers);
6. an AI suggestion.

- An AI answer is **never applied without a mark and a reason**. For a payment
  with no category it counts at once, shows as "AI" with the reason, and waits for
  the user: approved, it becomes a user correction (source 1); rejected, it is
  removed. For a payment that has a category, nothing changes until the user
  approves ("Change to Groceries?").
- The AI reads payments with no category, and every payment with a note or a UPI
  remark. It asks again only when the note changes or the user asks.
- A user correction is never overwritten by a rule, an import or the AI. Re-parsing
  a receipt never overwrites a field the user edited (`receipt.user_edited`).
- When the user corrects a txn, the app offers to make a rule from it.
- Insights, forecasts and scores are computed by deterministic, tested code in
  `crates/core`. Each insight stores its evidence: the numbers, the comparison
  period, the formula and the txns behind it. AI may only word or rank them; it
  never creates or changes a number (`docs/INSIGHTS.md`).
- Tax slabs, deduction limits, year labels and score weights are versioned rule
  data, never code. A stored result records the rule version it used.

## 6. Local-first receipt processing

**Receipt images are processed by local AI.**

- OCR and AI category guesses use a local model (Ollama on the same host,
  loopback only). No image or receipt text is sent to an outside service.
- The daemon refuses an AI endpoint that is not loopback or a configured LAN host
  that the admin owns.
- Receipt images are stored only in the user's encrypted `blobs.db`.
- Every OCR result is checked by `core::receipt` (items + charges + taxes −
  discounts = total) before it can be linked. A failed check goes to review.
- If the local model is not available, receipts wait in a queue. They are never
  sent elsewhere.
