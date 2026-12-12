# 0009 — Public market data, downloaded whole

Status: proposed (2026-12-10) — for the Wealth phase

## Context
Net worth and returns need NAVs, gold prices, stock prices and FX rates. Asking an
outside service for the price of one scheme or one stock would tell that service what a
user holds, and could link the request to the server.

## Decision
- A server-wide `market.db` holds public prices only. It has no user data and no link to
  any user.
- It is filled by downloading **whole public files** on a schedule (for example the full
  daily NAV list), never by per-holding queries.
- Vault code reads `market.db` read-only. A value computed from it has basis `derived`
  with the price date shown; a stale price is labelled.

## Consequences
- Some instruments have no public file; their value is entered by the user (basis `user`).
- `market.db` is not secret, but it is still not shared outside the server.
