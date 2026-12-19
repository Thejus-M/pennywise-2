# DB audit: features against tables (2026-12-19)

Status: **ok** = real tables; **JSON** = stored inside a JSON column; **copy** = rows
derived from the JSON (migration 24); **new** = table added empty for a coming feature
(migration 25); **missing** = no table yet.

| Feature | Where it lives | Status |
|---|---|---|
| Accounts, cards, banks, balances, reconcile/lock | `account`, `card_terms`, `balance_reading`, `account_lock`, `connector*` | ok |
| Payments, categories, rules, payees, notes | `txn`, `txn_user`, `txn_alloc`, `category`, `payee*` | ok |
| Transfers, refunds | `transfer_link`, `refund_link` | ok |
| Recurring, goals, envelopes, trips, wealth holdings | `recurring`, `goal`, `envelope*`, `trip*`, `holding` | ok |
| Split with people, paid-back state | `person`, `split`, `split_share` | ok |
| Who had which bill item, clubs, modes | `split.detail` (JSON) | JSON (next: `split_item`, `receipt_club`) |
| Bill photo, link to payment | `bill` + `blobs.db` | ok |
| Bill items (qty, rate, amount, category) | `bill.details` JSON, copy in `d_bill_item` | copy |
| Bill fees, tax slabs, discount, round-off | `bill.details` JSON, copy in `d_bill_charge` | copy |
| Item price history (goods) | re-parses `bill.details` | JSON (next: read `d_bill_item`, add `product`) |
| Item picks (`assign`), bill plan | `bill.details` JSON | JSON |
| Fetch log (last 10) | `blobs.db` `fetch_log` | ok |
| Notifications, push devices | `notification`, `push_subscription` | new |
| Tags | `tag`, `txn_tag` | new |
| Reimbursement claims | `claim` | new |
| Insights, frozen reports | `insight`, `report` | new |
| Offline queued writes (replay once) | `_client_op` | new (server and web side not built) |
| Passkeys | system.db | missing |
| Product, aliases, item photos | | missing |
| Instruments, buy/sell, valuations, payslips, tax | | missing (sketched in DATA-MODEL Part 3) |

## Rules this keeps
- Migration 24 tables start with `d_`: derived, no history, rebuilt by `items::project`
  after every bill read and item edit, and once for old bills when a vault opens.
- `bill.details` stays the stored truth until the copy has run on real data.
  `items::mismatches` compares the two (a test covers it).
- Migration 25 tables are ordinary user tables: history, undo, `deleted_at`.
