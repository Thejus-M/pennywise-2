# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

- A small group: the owner, family and friends. Each person uses it equally,
  each with their own private vault on the owner's server.
- They understand money and know how to use a website. They are not
  developers. Every screen must make sense without explanation.
- Mostly on an Android phone, on home Wi-Fi or over the internet. A PC is used
  sometimes.
- Job: see where the money went, what is due, and what is left, from real bank
  data, without typing payments in.

## Product Purpose

Pennywise reads each user's bank and card payments straight from the bank
(SBI first), keeps them in that user's encrypted vault, and turns them into
clear answers: what I spent, what came in, what is due on my cards, what I can
safely spend. Success: the user presses Fetch, types the OTP, and trusts the
numbers without checking the bank app.

## Positioning

- Payments come only from the bank. There is no manual entry, so the ledger is
  the bank's truth, never a guess.
- Self-hosted and private: one encrypted vault per person; nobody, the admin
  included, can read another person's money.
- Every change has history and undo; balances reconcile against the bank.
- India-first: ₹ with Indian grouping, UPI, FY from April, Indian banks.

## Operating Context

- A user opens it on the phone, usually for a quick look (this month's spend,
  card due) or to run a fetch: press Fetch, wait, type the SBI OTP, maybe a
  CAPTCHA, see "N new payments".
- Classifying payments (category, reviewed) is a repeated, thumb-driven task.
- The vault locks after idle time; unlocking with the password is frequent.

## Capabilities and Constraints

- Web app: SvelteKit + Svelte 5 in `web/`, embedded in the Rust server
  (`pennywised`). The JSON API and the command bus stay as they are.
- Screens today: login, signup (invite), recovery, unlock sheet, Home, Payments
  (list + detail sheet), Banks (add SBI, fetch sheet with OTP/CAPTCHA),
  Accounts, More/Settings, Security (TOTP, devices), Admin (users, invites).
- Payments are read-only. Only the category and the review mark change, with
  undo. Never add a manual-entry affordance.
- Plain HTTP on the LAN today (no `crypto.randomUUID`, no secure-context APIs);
  HTTPS and passkeys come later.
- Haptics: `navigator.vibrate` works on Android browsers; iOS Safari has no web
  vibration, so visual feedback must carry every interaction on its own.
- Feature list and build order: `docs/FEATURES.md`.

## Brand Commitments

- Name: **Pennywise** (keep it). A light, playful wink at the name is welcome;
  it must never feel scary.
- The owner wants a new logo; the current one is discarded.
- Owner's stated feel: fast like a native app, calm and private, clear numbers
  first, with some personality.
- Both dark and light themes are required; **dark is the default** (owner,
  2026-12-10). The user can switch.

## Evidence on Hand

- Real data lives only in users' vaults; screenshots of real data must never be
  shared. Demo data must be invented.
- No testimonials, users counts or claims exist; do not invent any.

## Product Principles

1. The bank is the source of truth; the app never asks the user to type money.
2. The answer first: the number the user came for is the first thing seen.
3. Private by default: nothing leaves the user's vault, and the UI says so plainly.
4. Every action can be undone, and the UI shows how.
5. Built for the thumb: one hand, one tap, instant feedback.

## Accessibility & Inclusion

- Touch targets at least 44 px; text readable at default phone sizes; inputs at
  16 px so phones do not zoom.
- Colour never carries meaning alone (money in/out also differ by sign and
  label). Respect reduced motion; vibration is an addition, never the only signal.
