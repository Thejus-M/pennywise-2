# Pennywise 2.0 — data model

This is the design of each user's vault (`main.db`, `blobs.db`). It is built so that
every insight in [roadmap/insights-notes.md](roadmap/insights-notes.md) can be
added later **as new tables and new code, without changing what existing rows
mean**. [INSIGHTS.md](INSIGHTS.md) maps each insight to the data below.

The model has three layers:

```
 FACTS (user tables, history, undo)     what happened and what the user said
   └─> DERIVED (d_* tables, rebuilt)    one classification per payment, totals
         └─> INTELLIGENCE (core, pure)   analytics, plans, forecasts, insights
               └─> NARRATION (optional, local AI)  words around computed numbers
```

Only the facts layer is truth. Everything below it can be deleted and rebuilt.

## Part 1 — Rules fixed now

These rules are expensive to change after Phase 2 writes real rows. They are
binding from the first ledger migration.

### R1. Every store of value or debt is an account

Bank accounts, credit cards, wallets, UPI Lite, **cash**, FD, RD, PPF, EPF, VPF,
NPS, mutual-fund folios, demat/broker accounts, bonds, gold, property, vehicles,
loans taken and money lent are all `account` rows.

Consequences:
- A SIP debit is a **transfer** from the bank account to the MF account, not an
  expense. An ATM withdrawal is a transfer to the cash account. A loan EMI is a
  transfer (principal) plus an expense (interest). A card bill payment is a
  transfer to the card account.
- Net worth = sum of asset account values − sum of liability account values.
- "Savings" are never "cash left in the bank": they are income − expense, and
  where they went is visible as transfers.

Each account has:

| Column | Values |
|---|---|
| `kind` | `savings`, `current`, `credit_card`, `wallet`, `upi_lite`, `cash`, `fd`, `rd`, `ppf`, `epf`, `vpf`, `nps`, `mutual_fund`, `broker`, `bond`, `gold`, `property`, `vehicle`, `insurance`, `loan`, `lent`, `other_asset`, `other_liability` |
| `class` | `asset` or `liability` (set by `kind`, stored for queries) |
| `tracking` | `ledger` (value = opening + transactions), `valuation` (value = latest valuation), `both` (cost from transactions, value from valuations) |
| `liquidity` | `instant`, `days`, `locked` (with `locked_until`), `illiquid` |
| `purpose` | `salary`, `spending`, `emergency`, `savings`, `goal`, `investment`, `retirement`, `business`, `other` |
| `currency` | ISO code; INR by default |
| `opening_minor`, `opening_date` | the reconciliation starting point (ledger accounts) |
| `min_balance_minor` | the user's preferred floor, for cash-flow warnings |

Kind-specific terms live in side tables, never in one wide `account` table (the
history generator refuses more than 60 columns): `card_terms` (limit, statement
day, due day, pool), `deposit_terms` (principal, rate, compounding, maturity),
`loan_terms` (principal, rate, tenure, EMI, EMI day), `policy_terms`.

**Principle 3 per tracking mode:**
- `ledger`: `d_balance` = opening + settled transactions; every bank balance
  reading must match.
- `valuation`: the value is the latest `valuation`; contributions (transfers in
  and out) must equal the recorded cost basis.
- `both`: both checks.

### R2. One classification per payment: `flow`

`spend_kind` from the first plan is replaced by **`flow`**. Every live txn (or
every allocation line, see R3) gets exactly one `flow` in `d_txn`. The effect of
each flow on the totals is defined **once**, in a table in `crates/core`. Every
report reads that table; no report decides on its own what counts as income.

| `flow` | Income | Expense | Savings | Net worth | Example |
|---|---|---|---|---|---|
| `income` | + | | + | + | salary, interest, dividend, rent, freelance |
| `expense` | | + | − | − | groceries, rent paid, fees, interest paid, tax paid |
| `refund` | | − (reduces) | + | + | merchant refund to card |
| `reimbursement` | | − (reduces, via claim) | + | + | employer pays back an expense |
| `transfer` | | | | 0 | own account to own account, SIP, ATM, card bill pay |
| `lent` | | | | 0 (asset moves to `lent`) | money given to a person |
| `borrowed` | | | | 0 (liability grows) | money received from a person as a loan |
| `repaid` | | | | 0 | a person pays back, or you pay back |
| `loan_disbursal` | | | | 0 | a bank loan arrives |
| `adjustment` | | | | ± | a user-approved balance correction; never counted as income or spend |

Sub-kinds (salary versus bonus, interest versus fee) are **categories**, not new
flows. `card_pay`, `payback` and `fee` from the old list become `transfer`,
`repaid` and `expense` with a fee category.

### R3. Allocation lines and splits

- A txn may be divided into **allocation lines** (`txn_alloc`): each line has an
  amount, a category and a flow. Examples: an EMI (principal = `transfer`,
  interest = `expense`), a mixed order, salary with a reimbursement inside it,
  receipt items. **The lines of a txn sum exactly to the txn amount.** No lines
  means one implicit line for the whole amount.
- A people-split applies to a **txn or to one allocation line**. A line-level
  split makes item splits (v1.1) possible without a schema change.
- `my_cost` = line amount − other people's shares. Category totals use
  `my_cost`, so other people's shares are never your spending.

### R4. Dates are local booking dates

- A payment's `booked_on` is a local `DATE` (`YYYY-MM-DD`) as the bank shows it,
  not a UTC timestamp. Times, if known, are a separate column.
- The vault has a `timezone` setting (default `Asia/Kolkata`) and a
  `fy_start_month` setting (default `4`, April).
- Month, week, weekday and financial year are **derived from `booked_on`** in
  `core`. `NOW_SQL` (UTC) stays for audit columns only (`created_at`,
  `updated_at`, `history.at`).
- FY and tax-year **labels** come from versioned rule data (see R8), not code.

### R5. Fixed-point numbers only

| Quantity | Storage |
|---|---|
| Money | integer minor units (`*_minor`, paise for INR) |
| Rates and percentages | integer basis points (`*_bps`; 8.25% = 825) |
| Units (MF units, shares, grams of gold) | integer `*_e6` (millionths) |
| Prices | integer minor units per **one** unit |

- `units × price`: compute in `i128` as `units_e6 × price_minor`, divide by 10⁶,
  round half to even. One function in `core` does it.
- `d_*` tables store only **sums and counts**. Ratios (savings rate, utilisation,
  growth) are computed when a view reads them, so they never drift from their
  parts.

### R6. Rail is separate from the funding account

- `rail` says how money moved: `upi`, `upi_lite`, `upi_credit` (UPI on a credit
  card), `card_pos`, `card_online`, `netbanking`, `imps`, `neft`, `rtgs`, `nach`
  (auto-debit), `atm`, `cash`, `cheque`, `wallet`, `internal`, `unknown`.
- The **funding account** is the txn's `account_id`. A UPI payment on a credit
  card is **one txn on the card account** with rail `upi_credit`. A line from a
  UPI app's history is an `observation` of that txn, never a second txn.

### R7. Basis: fact or estimate

Every figure a view or API returns carries a `basis`:

| `basis` | Meaning |
|---|---|
| `verified` | from bank or statement lines, or a statement balance |
| `user` | typed by the user (manual txn, valuation, goal target) |
| `derived` | computed only from `verified` and `user` facts |
| `estimated` | uses an assumption (tax rules, amortisation, a detected pattern) |
| `projection` | about the future (forecasts, goal dates, return scenarios) |

A figure's basis is the weakest basis of its inputs. The UI labels anything that
is not `verified`, `user` or `derived`.

### R8. Rule data is versioned and outside the vault

Seed categories, payment-rail text patterns, tax slabs and sections, FY labels
and health-score weights are **data files** in `rules/` (for example
`rules/tax/IN/2026-27.toml`), compiled into the binary and versioned. A stored
result records the rule version it used (`rules_version`). Tax slabs, deduction
caps and year labels are never written in code.

Rule data is **TOML**, not YAML: the Rust YAML crates have unsound or
unmaintained advisories (RUSTSEC-2025-0067, -0068; `yaml-rust` unmaintained),
and TOML is enough for tables of rules.

### R9. Table conventions

- Every user table has a stable primary key (UUIDv7 text `id` for entity tables;
  a natural key such as `setting.key` is allowed) and `updated_at`. Entity tables
  also have `created_at`.
- Every user table has `deleted_at`: undo of an insert sets it. **Enforced:** the
  trigger generator refuses a user table without it.
- No `BLOB` columns and at most 60 columns in a user table (**enforced** by the
  trigger generator). Bytes (statements,
  receipt images, Form 16 PDFs) live in `blobs.db` and are referenced by
  `blob_id`.
- Foreign keys are `ON DELETE RESTRICT`. Tables are `STRICT`.
- Tables whose name starts with `d_` are derived: no history, no delete guard,
  rebuilt by the derive engine. `pw check --derived` compares them with a full
  recompute.

## Part 2 — Ledger tables (v1, Phases 2–4)

Columns below are the design; the migration is the source of truth once written.

**Accounts**
- `account` (R1), `card_terms`, `credit_pool` (shared limits), `deposit_terms`,
  `loan_terms` (Phase 4 adds EMI split), `connector` (bank login, encrypted in the
  vault), `connector_account` (`ext_ref` → account).
- `balance_reading` (account, `as_of`, amount, source statement/page/user).

**Ingest**
- `import_run` (source, file blob, counts, outcome).
- `observation` (import_run, account, `booked_on`, `value_on`, amount, raw text,
  `rail`, bank reference, UPI reference, counterparty text).
- `txn` (account, `booked_on`, amount (signed, from the account's view),
  `rail`, status pending/settled/lapsed/reversed, `merged_into`).
- `obs_link` (observation → txn, method, score, pinned), `match_review`,
  `csv_profile`.

**Classify**
- `category` (tree; `flow_default`, `nature` essential/discretionary, `fixity`
  fixed/variable, `report_group`, e.g. housing, food, transport, convenience,
  travel, health, education, tax, fees). Seeded from `rules/categories/IN.toml`.
- `payee`, `payee_key`.
- `income_source` (name, kind salary/bonus/freelance/business/interest/dividend/
  rent/capital_gain/gift/other, `regular` flag, payee link). Income lines point
  to a source, so "income by source", "primary income" and "reliable income"
  need no new data.
- `rule` (match → category, payee, flow, income source, nature).
- `txn_user` (category, payee, flow override, note, `reviewed_at`; scope txn or
  payee).
- `txn_alloc` (R3).
- `suggestion` (AI or detector output; never applied without the user).

**Cards**: the last page figures as JSON in `setting` (`card.state.<account id>`,
written only by a fetch), `card_statement` (dates, total due, minimum due),
`bill_mark`.

**People**: `person`, `person_group`, `person_group_member`, `split` (on a txn or
a `txn_alloc` line; kind `share`, `on_behalf`, `loan`), `split_share`,
`settlement`, `settlement_alloc`.

**Links**: `transfer` (pair; a rejected pair is remembered), `refund_link`,
`refund_flag` (expected refund), `claim` (reimbursement: expense lines ↔ the
incoming credit, status expected/received/written_off).

**Infra**: `command_log`, `history`, `changes`, `job`, `notification`,
`setting` (`timezone`, `fy_start_month`, `currency`, `number_format` = `lakh`,
`emergency_months`, `idle_lock_minutes`, …).

## Part 3 — Later tables (sketches only; columns not frozen)

These are added by later migrations. History triggers and the delete guard come
for free. Columns will change when each is built.

| Area | Tables | Feeds |
|---|---|---|
| Budgets | `envelope` (flexible/fixed/sinking, amount, rollover), `envelope_category`, `budget_month` | budget vs actual, safe-to-spend, adherence |
| Goals | `goal` (kind, target, date, priority), `goal_fund` (goal ↔ account, share or amount), `goal_entry` (manual contribution) | goal progress, emergency fund, affordability |
| Recurring | `recurring` (kind income/subscription/emi/sip/rent/insurance/bill, payee, account, expected amount, tolerance, cadence, next due, status), `recurring_hit` (recurring ↔ txn, period) | subscriptions, price changes, forecast, reliable income |
| Investments | `instrument` (kind, ISIN/AMFI code/ticker, name, currency), `holding_txn` (buy/sell/sip/switch/dividend/bonus/split, `units_e6`, price, charges, bank txn link), `valuation` (account or instrument, `as_of`, value, source, basis) | net worth, returns, capital gains, retirement |
| Salary | `payslip` (income source, period, gross, net, net-credit txn), `payslip_line` (component, earning/deduction/employer contribution, amount) | gross vs net, EPF contributions, tax |
| Tax | `tax_profile` (tax year, regime, residency, age band), `tax_entry` (tax year, kind TDS/advance/self-assessment/deduction/exemption, section code from rule data, amount, doc, txn link), `tax_doc` (tax year, kind Form 16/26AS/AIS/payslip/CG statement/proof, blob, status) | tax planner, document checklist |
| Receipts | `receipt`, `receipt_item` (product, `qty_e6`, unit price, MRP, discount, tax), `receipt_charge`, `receipt_link`, `product` (name, brand, unit kind, pack size), `product_alias` | price history, basket cost, item splits |
| Trips | `trip` (name, dates, destination, budget), `trip_txn` | trip reports, travel envelope |
| Insights | `insight` (rule id, period, evidence JSON, basis, fingerprint, status new/seen/dismissed/acted), `report` (period kind month/fy/custom, period key, `input_seq`, `rules_version`, body JSON) | AI advisor, monthly report |
| Tags | `tag`, `txn_tag` | saved views |

`report` is a frozen snapshot: it records the `history.seq` it was built from and
shows "data changed since" when newer history exists.

## Part 4 — Derived tables (rebuilt, `d_*`)

| Table | Grain | Content (sums and counts only) |
|---|---|---|
| `d_txn` | txn or alloc line | flow, category, nature, fixity, payee, income source, rail, `my_cost`, owed to me, transfer/refund/claim links, statement, `booked_on`, month, FY, weekday |
| `d_balance` | account | ledger balance, last reading, gap |
| `d_account_day` | account × day | closing balance (ledger accounts) — lowest-balance day, daily cash |
| `d_month` | month | income, expense, essential, discretionary, fixed, variable, refunds, transfers out to investments, counts |
| `d_month_category`, `d_month_payee`, `d_month_source`, `d_month_rail` | month × key | sums and counts |
| `d_card` | card | outstanding, unbilled, unsettled, limit used, next due |
| `d_person` | person | owed to me, I owe, oldest open date |
| Later: `d_holding`, `d_gain`, `d_networth_month`, `d_price`, `d_goal`, `d_fy` | | |

Forecasts (30-day cash flow, goal dates, projections) are **computed on read**
in `core` from `d_*`, `recurring`, card terms and loan terms. They are not stored.

## Part 5 — Public market data (later)

NAVs, gold prices, exchange prices and FX rates are public, not user data. They
come from a separate server-wide `market.db`, filled by downloading **whole
public files** (for example the full daily NAV list). The server never asks an
outside service about one user's holding, so nothing outside learns what a user
owns. See [adr/0009-public-market-data.md](adr/0009-public-market-data.md).
