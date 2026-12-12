# 0005 — No Cashew sync in v1

Status: accepted (2026-12-10)

## Context
About 31 of 90 bugs in the old app came from Cashew sync.

## Decision
v1 has its own categories, budgets and PWA. A push-only Cashew adapter, opt-in per user, may come later as an outbox job.

## Consequences
- 'Tracked in Cashew' becomes a 'reviewed' mark.
- Users who want Cashew can export CSV until the adapter exists.
