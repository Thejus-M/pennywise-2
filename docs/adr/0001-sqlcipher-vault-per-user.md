# 0001 — One SQLCipher vault per user

Status: accepted (2026-12-10)

## Context
Users must never see each other's data. A shared database with a user_id column leaks data when one query forgets the filter.

## Decision
Each user has their own SQLCipher files (main.db and blobs.db) under vaults/<uuid>/, encrypted with a random per-user DEK. A small system.db holds only logins and metadata, never financial data.

## Consequences
- A query bug cannot cross users: the connection comes from the session.
- Stolen files and backups are ciphertext.
- Cross-user reports are impossible by design.
- Lost password plus lost recovery code means lost data.
