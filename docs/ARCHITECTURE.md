# Pennywise 2.0 — architecture

The six hard requirements are in [PRINCIPLES.md](PRINCIPLES.md). The vault schema rules are in [DATA-MODEL.md](DATA-MODEL.md). The full plan is in [PLAN.md](PLAN.md). Security details are in
[SECURITY.md](SECURITY.md). The fetcher protocol is in [PROTOCOL.md](PROTOCOL.md).

## Shape

```
 PWA (SvelteKit + core.wasm) ──HTTPS (Caddy)──┐   pw CLI (admin/ops) ── unix socket ──┐
                                              ▼                                       ▼
 pennywised (Rust, axum): auth · tenancy (UserDb) · VaultRegistry · rate limit/CSRF/CSP
   Command bus {cmd_id, name, base_seq, args} → 1 txn: user tables + history (triggers)
        + command_log + derived d_* + changes → ack   (replay-safe, 409 on conflict, undo)
   pennywise-core (pure Rust, also WASM): matcher, split maths, bills, spend, transfers,
        refunds, payee keys, filters      ← the ONLY copy of the rules
   Job runner (only while unlocked): fetch · parse · ocr · derive · check
   Sandbox launcher (bwrap) → fetchers/ (uv, pwfetch) · parsers/ (uv, no network) → JSONL
   system.db (logins only)        vaults/<uuid>/{main,blobs}.db (SQLCipher, per user)
```

## Rules that shape the code

1. **One vault per user.** Each user's `main.db` is the single source of truth
   for that user. There are no JSON state files.
2. **A payment's id never changes.** A `txn` gets a UUIDv7 once. Each line a bank
   shows is an `observation` linked to it by `obs_link`. A new bank text adds an
   observation; it never makes a new payment.
3. **Nothing is deleted by accident.** Every foreign key is `ON DELETE RESTRICT`.
   User tables use `deleted_at`. A `BEFORE DELETE` trigger refuses deletes except
   in purge mode. Duplicates are merged (`merged_into`), never deleted.
4. **Every change is recorded.** Triggers write `history` for every user table.
   `command_log` keeps each command with its outcome. Undo replays the inverse.
5. **Commands, not raw writes.** Every write is a typed command with a client
   `cmd_id`. A replay returns the stored result. A stale `base_seq` on a changed
   row returns 409 with the current row.
6. **One copy of the rules.** `crates/core` is pure Rust with no IO. The server
   uses it natively, and the PWA uses the same code as WASM.
7. **Derived figures are stored.** `d_*` tables are updated in the same
   transaction as the command. `pw check --derived` compares them with a full
   recompute.
8. **Fetchers only print.** Fetchers and parsers run in a sandbox and emit JSONL.
   Import is all or nothing, with guards.

## Intelligence layer

Facts (vault tables) are the only truth. `d_*` tables are derived and rebuilt.
Insights, forecasts, plans and scores are pure functions in `crates/core`
(`analytics`, `detect`, `plan`, `tax`, `score`, `insight`) over the derived rows.
Each insight stores its evidence; AI only words it. See [DATA-MODEL.md](DATA-MODEL.md),
[INSIGHTS.md](INSIGHTS.md) and the owner's goals in
[roadmap/insights-notes.md](roadmap/insights-notes.md).

## Crates

| Crate | Role |
|---|---|
| `core` | Pure rules: payee keys, classification, matcher, split maths, bills, spend summary, transfers, refunds, receipt checks, filters. |
| `core-wasm` | `wasm-bindgen` facade over `core` for the PWA. |
| `crypto` | Argon2id, HKDF, XChaCha20-Poly1305 key wrapping, key slots, recovery codes. |
| `store` | Migrations (vault, blobs, system), history trigger generator, vault open/rekey/backup, derive engine, repositories. |
| `server` | axum daemon: auth, tenancy, command bus, views, SSE, jobs, sandbox, admin, security headers. |
| `cli` | `pw`: init, invite, user admin, check, backup, restore, purge, rekey. |

## Decisions

See [adr/](adr/).
