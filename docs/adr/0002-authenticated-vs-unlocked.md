# 0002 — Authenticated is not unlocked

Status: accepted (2026-12-10)

## Context
The DEK must not be stored where the server can use it without the user. But a server restart must not log every phone out.

## Decision
Sessions have three states: anonymous, authenticated, unlocked. The DEK lives in memory only while the vault is unlocked. After a restart or idle timeout the API returns 423 Locked, and the PWA asks for the password (or a PRF passkey) to unlock. An opt-in device slot (off by default) can unlock for 30 days.

## Consequences
- Background jobs (fetch, OCR, derive) run only while the vault is unlocked.
- Nightly backups of locked vaults are plain copies of ciphertext.
- Push notifications carry generic text only.
