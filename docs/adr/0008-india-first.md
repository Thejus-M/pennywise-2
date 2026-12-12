# 0008 — India first

Status: accepted (2026-12-10)

## Context
The users are in India. The FY runs April to March, payments move by UPI, IMPS, NEFT,
RTGS, cards and cash, and savings sit in EPF, PPF, NPS, FD/RD, mutual funds and gold.
Tax rules change by year.

## Decision
- Defaults: currency INR, lakh/crore number format, timezone Asia/Kolkata,
  `fy_start_month` = 4. All are vault settings, so other regions stay possible.
- Payment rail is a first-class field (`upi`, `upi_lite`, `upi_credit`, `imps`, `neft`,
  `rtgs`, `nach`, `atm`, `cash`, card kinds …). Bank text patterns for rails live in
  `rules/rails/IN.toml`.
- Indian savings products are account kinds (`epf`, `vpf`, `ppf`, `nps`, `fd`, `rd`,
  `mutual_fund`, `gold`, …) with side tables for their terms.
- Tax slabs, sections, caps, cess, surcharge and year labels (for example "FY 2025-26"
  or "Tax Year 2026-27") are versioned data in `rules/tax/IN/<year>.toml`. Each tax
  year's file must cite its official source when it is written; nothing about tax is
  hardcoded.

## Consequences
- Reports default to the financial year, with calendar-year and custom periods too.
- A tax estimate is always basis `estimated` and names the rule file version used.
