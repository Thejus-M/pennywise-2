# Pennywise 2.0 — intelligence layer

The owner's goals are in [roadmap/insights-notes.md](roadmap/insights-notes.md).
The tables are in [DATA-MODEL.md](DATA-MODEL.md). This file says how insights are
computed and what each group needs.

Pennywise answers three questions every month:
1. **Where did my money go?** History: income, spend, savings, categories, merchants.
2. **Where will my money go?** Forecast: bills, recurring, cash flow, goals.
3. **What should I do with my money?** Plans and explainable recommendations.

## How insights are computed

```
 facts (vault) ─> derive (d_*, same txn as the command) ─> core::analytics ─> core::plan ─> core::insight ─> view / report
                                                                                                   └─> optional local AI wording
```

| Module (`crates/core`) | Does | Example |
|---|---|---|
| `flow` | the one table of flow effects (DATA-MODEL R2) | is this line income? |
| `calendar` | month, week, weekday, FY from a local date and the rule data | FY 2026-27 |
| `analytics` | pure statistics over `d_*` rows: sums, averages, median, volatility, growth, shares, top-N, frequency | 3/6/12-month average spend |
| `detect` | pattern finders: recurring payments, anomalies, leakage, duplicates, price changes | "₹649 every month to X" |
| `plan` | forward maths: cash-flow forecast, emergency fund, goals, safe-to-spend, projections, loan amortisation, FD maturity, retirement | 30-day lowest balance |
| `tax` | tax estimate from rule data for a tax year | old vs new regime |
| `score` | health score from versioned weights | 0–100 with components |
| `insight` | deterministic rules that turn the above into `insight` rows with evidence | "food delivery +32% vs 3-month average" |

All of these are pure functions (no IO), so the server and the PWA (WASM) give
the same answer, and each rule has unit tests with fixed inputs.

## Rules for every insight

- **Numbers come from code, not from AI.** An insight is created by a
  deterministic rule. Its `evidence` holds the numbers, the comparison period,
  the formula and the txn ids behind it. A local model may only rephrase or rank
  insights; it never invents or changes a number (PRINCIPLES 5).
- **Facts and estimates are labelled** with a `basis` (DATA-MODEL R7). A tax
  estimate, a projection or a return scenario is never shown as a fact.
- **Every insight can be opened** to see its inputs: the transactions, the
  period and the calculation.
- **No insight leaves the vault.** Push notifications stay generic ("a card bill
  needs a look"); amounts and names are never sent.
- The health score is a personal progress indicator, not a credit or risk score.
  Its weights are versioned rule data.

## What each group needs

"Ledger" means the v1 tables (accounts, txns, categories, payees, income sources,
splits, transfers, refunds, cards). Later tables are from DATA-MODEL Part 3.

| # | Group | Data needed | Earliest phase |
|---|---|---|---|
| 1 | Income: total, by source, primary/secondary, average, median, growth, consistency, concentration, volatility, irregular | ledger + `income_source` (+ `recurring` for "reliable income") | Phase 2 (basic), Intelligence I |
| 2 | Spending: totals, fixed/variable, essential/discretionary, category, payee, daily, weekday/weekend, week, rail, leakage, largest, growth, refund-adjusted, anomalies, convenience cost | ledger (category `nature`, `fixity`, `report_group`; `rail`) | Phase 2 (basic), Intelligence I |
| 3 | Savings: amount, rate, averages, annual, consistency, trend, capacity, distribution, efficiency | ledger (flows) | Phase 2 (amount, rate), Intelligence I |
| 4A | Emergency fund: target, gap, coverage months, contribution, date | ledger + account `purpose`/`liquidity` + setting `emergency_months` | Intelligence I |
| 4B | Goals: progress, required monthly amount, date, on track | `goal`, `goal_fund` | Intelligence I |
| 4C | Projections at 0/6/8/10% | ledger (savings history) | Intelligence I |
| 4D | FI indicators, net worth, runway | all asset and liability accounts + `valuation` | Wealth |
| 5 | Cards: outstanding, unbilled, unsettled, utilisation, due, punctuality, minimum exposure, fees, best card per category | ledger (cards) | Phase 4 |
| 6 | Cash flow: daily balance, lowest day, 30-day forecast, idle cash | ledger + `d_account_day` + `recurring` + card and loan terms | Intelligence I |
| 7 | People: owed, owe, age, recovery rate, settlement time | ledger (splits, settlements) | Phase 4 |
| 8 | Categories and merchants: top-N, growth, YoY, leakage, cut-by-X% | ledger | Intelligence I |
| 9 | Budgets: vs actual, safe-to-spend, projection, adherence, recommended budget | `envelope`, `budget_month` | Intelligence I (v1.1 envelopes) |
| 10 | Recurring: totals, renewals, price changes, duplicates, failures | `recurring`, `recurring_hit` | Intelligence I (v1.1) |
| 11 | Accuracy: pending refunds, unmatched transfers, duplicates, balance gaps, review queue, data quality score | ledger + `pw check` results | Phase 2–4 |
| 12 | Receipts: item spend, price history, best merchant, discounts, taxes, basket | receipt tables + `product` | v1.1 receipts |
| 13 | Trips | `trip`, `trip_txn` | v1.1 |
| 14 | Health score | most of the above | AI advisor |
| 15 | AI insights and monthly report | `insight`, `report` | AI advisor |
| 16 | FY and annual reports | ledger + setting `fy_start_month` + rule data | Phase 2 (FY totals), Intelligence I |
| B2 | Indian income kinds, gross vs net salary | `income_source`, `payslip` | Phase 2 (kinds), Wealth (payslips) |
| B3 | UPI and rails, UPI on credit card | `rail` on observations and txns | Phase 2–3 |
| B4 | EPF/VPF/PPF/NPS/MF/FD/RD/gold/stocks/loans/property | accounts + terms + `instrument`, `holding_txn`, `valuation` | Wealth |
| B5 | Tax planner | `tax_profile`, `tax_entry`, `tax_doc`, `payslip`, rule data | India tax |
| B6 | Indian ratios (EMI burden, fixed obligations, investment rate, …) | ledger + loans + recurring | Intelligence I / Wealth |

## Proposed phases after v1 (to be confirmed by the owner)

| Phase | Ships |
|---|---|
| Intelligence I | Monthly overview, spending intelligence, savings rate and capacity, emergency fund, goals, projections, recurring detection, 30-day cash-flow forecast, safe-to-spend, FY report |
| Wealth | Investments, valuations, loans with amortisation, deposits, net worth, retirement planner, payslips |
| India tax | Tax profile per year, TDS and documents, regime comparison from rule data |
| AI advisor | Insight rules, monthly report, health score, optional local-model wording |
