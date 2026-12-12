# 0007 — Ledger first, intelligence layer on top

Status: accepted (2026-12-10)

## Context
The owner's roadmap ([../roadmap/insights-notes.md](../roadmap/insights-notes.md)) asks for
income, spending, savings, goals, cash-flow forecasts, net worth, tax and AI insights.
Most of it is built after v1. Rebuilding the schema for each feature would break
Principle 1 (one truth) and Principle 2 (history), because old rows would change meaning.

## Decision
- The ledger (facts) is the foundation. Everything else reads it.
- Rules that decide what a row *means* are fixed before the first ledger migration
  (`DATA-MODEL.md` Part 1): every store of value is an account, one `flow` per payment
  (or allocation line) with its effects in one table in `core`, local booking dates,
  fixed-point units and rates, rail separate from the funding account, a fact/estimate
  `basis` on every figure.
- Later features add tables (history and guards come free) and pure `core` modules
  (`analytics`, `detect`, `plan`, `tax`, `score`, `insight`).
- Insights are made by deterministic rules with stored evidence. AI only words them.

## Consequences
- Phase 2 carries a few extra columns (`flow`, `rail`, `nature`, `fixity`,
  `income_source`, account `class`/`tracking`/`liquidity`/`purpose`) that early screens
  do not show yet.
- `pw check` checks the ledger balance only for `ledger` accounts; valuation accounts are
  checked against their cost basis.
