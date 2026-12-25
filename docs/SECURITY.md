# Pennywise 2.0 — security design

Pennywise 2.0 is a self-hosted, multi-user finance app. Every user has a private,
encrypted vault. No user can read another user's data, and no data is shared
between users.

## 1. Threat model

| Threat | Protected | How |
|---|---|---|
| Stolen disk, VPS snapshot, leaked backup | Yes | Every vault is SQLCipher with a random per-user data key (DEK). Files at rest are ciphertext. |
| A query or handler bug reads another user's data | Yes, by structure | One DB file per user. The connection is chosen only from the session (type-enforced). Financial tables have no `user_id`. |
| The admin role, or anyone with file access | Yes | `system.db` holds no financial data. A vault cannot be read without the user's secret. |
| Root on the running server with intent (swaps the binary, reads process memory, captures a password at the next login) | **No** | No self-hosted design can stop this. Tell users plainly: "the operator could change the software to capture your password the next time you log in". Mitigations: reproducible builds, signed release hash, audit log of binary changes. |
| A user loses both the password and the recovery code | Data is lost, by design | There is no key escrow. Signup says so and asks the user to confirm. The admin can only delete the vault and create a new empty one. |

"The admin cannot see data" means "the admin role and anyone with file access
cannot read it". It does not cover root with intent. Write it that way everywhere.

## 2. Storage

- SQLCipher through rusqlite `bundled-sqlcipher-vendored-openssl` (static build,
  no system libcrypto drift). TLS stays on rustls.
- Open with a raw key, so SQLCipher skips its own PBKDF2:
  `PRAGMA key = "x'<64 hex>'"`, then `cipher_memory_security = ON`,
  `foreign_keys = ON`, `journal_mode = WAL`, `synchronous = FULL`.
- Two files per vault, each with its own subkey:
  - `vaults/<vault_uuid>/main.db`: key `HKDF(DEK, "pw2/main")`;
  - `vaults/<vault_uuid>/blobs.db`: key `HKDF(DEK, "pw2/blobs")`. It holds
    receipt photos, statement originals and bank browser sessions.
- File names are opaque UUIDs, never usernames.
- Phase 0 spike results, kept as tests (`crates/store/tests/sqlcipher_spike.rs`):
  the main file, WAL and SHM hold no plaintext; a wrong or missing key cannot read;
  `ATTACH … KEY` + `sqlcipher_export` makes a keyed backup (used for backups);
  `VACUUM INTO` writes no plaintext; open + first query takes under 1 ms;
  a main-schema trigger cannot read a temp table (so the purge switch is a
  connection-scoped SQL function).

## 3. Key hierarchy (`crates/crypto`)

```
DEK (32 bytes random, per vault)
 ├─ wrapped by KEK_pw  = HKDF(Argon2id(password, salt; m=64 MiB, t=3, p=1), "kek")   slot kind=password
 ├─ wrapped by KEK_rc  = HKDF(Argon2id(recovery_code, salt; lighter), "kek")          slot kind=recovery
 ├─ wrapped by KEK_prf = HKDF(WebAuthn PRF output, "kek")                             slot kind=passkey_prf (optional)
 └─ wrapped by KEK_dev = HKDF(device_secret, "kek")                                    slot kind=device (opt-in, off by default)
```

- Wrapping: XChaCha20-Poly1305, 24-byte random nonce,
  AAD = `vault_id || slot_id || kind || version`, so a wrapped key cannot move
  between slots.
- One Argon2id run gives 64 bytes. HKDF splits them into `auth_key` (the server
  stores only `SHA-256(auth_key)`) and `kek`. Nothing that can rebuild the KEK is
  stored.
- Recovery code: 160 random bits, shown once as 8 groups of 4 base32 characters. The user types
  two groups back. It is stored only as its wrapped slot.
- Password change: rewrap one slot in one system-DB transaction. Data is never
  re-encrypted. All `device` slots are revoked.
- `pw vault rekey`: new DEK + `PRAGMA rekey` on both files. Only after a
  suspected compromise.
- Memory: DEK and KEKs in `secrecy::SecretBox<[u8; 32]>` + `zeroize`;
  `prctl(PR_SET_DUMPABLE, 0)`; systemd `LimitCORE=0`,
  `MemoryDenyWriteExecute=yes`, `LockPersonality=yes`; encrypted swap or none.
- Login DoS guard: rate-limit per IP and per account before hashing; at most 2
  Argon2 runs at once; an unknown username runs Argon2 on a dummy salt, so
  timing does not reveal which usernames exist.

## 4. Authenticated is not unlocked

Session states: `anonymous` → `authenticated` → `unlocked` (DEK in memory).

| Login method | Authenticates | Unlocks |
|---|---|---|
| Password (+ TOTP) | yes | yes (password slot) |
| Passkey with PRF | yes | yes (passkey_prf slot) |
| Passkey without PRF | yes | no: the PWA asks for the password to unlock |
| Device token (opt-in, 30 days) | yes | yes (device slot) |

- After a server restart every DEK is gone. The API answers `423 Locked`, and the
  PWA shows the unlock sheet. It does not log the user out.
- Idle lock: 30 minutes by default, per user from 5 minutes to 12 hours. A running
  job holds a lease that keeps the vault open, at most 2 hours.
- On lock, logout of the last session or timeout: checkpoint the WAL, close all
  connections, zeroize the key.

### What runs while a vault is locked

| Task | Needs the key | Runs |
|---|---|---|
| Bank fetch | yes | Only while unlocked. It also needs the user's OTP or QR. |
| Statement parse, OCR, AI guess | yes | Only while unlocked. Queued jobs wait for the next unlock. |
| Derived recompute, `pw check`, `cipher_integrity_check` | yes | At unlock, after each import, on demand. |
| Backup of a locked vault | no | Nightly plain file copy (ciphertext). |
| Backup of an unlocked vault | yes | Backup API onto a keyed copy. |
| Bill-due push | content: yes | At unlock and after imports the server writes `scheduled_push(user_id, fire_at, opaque_id)`. At fire time it sends generic text only: "pennywise: a card bill needs a look". |

## 5. System DB (`data/system.db`)

Holds: users, key slots, WebAuthn credentials, TOTP (secret sealed with a server
key from `systemd-creds` or a 0600 file outside `data/`), sessions, devices,
invites, auth events, job runs (kind and state only), push subscriptions.

It never holds financial data, merchant names, bank names, account last-4 digits
or amounts. A canary test enforces this.

## 6. Tenancy in code

- The `SessionVault` extractor reads the cookie, hashes the token, loads the
  session and returns `UserDb`, a newtype with a private constructor
  (`crates/server/src/tenancy.rs`). It is the only type that reaches a vault.
- No route takes a user id, vault id or path. Admin routes get `AdminCtx`, which
  has no vault access.
- Each open vault: one writer actor (commands run one at a time per user) and a
  read pool of 2. An LRU closes idle connections, at most 64 open vaults.
- Ids inside a vault mean something only in that file. Another user's id is a 404.

## 7. Internet hardening

| Area | Decision |
|---|---|
| TLS | Caddy in front (ACME on a VPS; `tailscale serve` or internal CA on the LAN). The daemon listens on 127.0.0.1 or a unix socket. `X-Forwarded-For` is trusted only from the proxy. |
| Login | Invite-only signup (single-use 72 h token, stored hashed). Password: 12+ characters, zxcvbn score 3+. TOTP + 10 hashed backup codes. Passkeys (webauthn-rs). |
| Sessions | Server-side, `SHA-256(token)` stored. Cookie `__Host-pw_s`: Secure, HttpOnly, SameSite=Strict, Path=/. 30 days absolute + idle expiry. Rotated on login and unlock. "Log out other devices". |
| Rate limits | `tower_governor` per IP and per username. Lockout after 5 failures, doubling delay, 24 h cap. Every lockout goes to `auth_event`. |
| CSRF | SameSite=Strict + Origin/Host check + `X-PW-CSRF` header on every non-GET. SSE is GET-only. |
| CSP | `default-src 'none'; script-src 'self' 'wasm-unsafe-eval' <hashes>; style-src 'self'; img-src 'self' blob: data:; connect-src 'self'; manifest-src 'self'; worker-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'` (SvelteKit `csp.mode = 'hash'`). |
| Headers | HSTS, `nosniff`, `Referrer-Policy: no-referrer`, `Permissions-Policy: camera=(self), geolocation=()`, COOP and CORP `same-origin`. |
| Admin panel | User list, role, created, last login, 2FA on/off, storage size, locked or unlocked, invites, disable or delete, job counts. No impersonation and no vault access. "Reset user" deletes the vault and makes a new empty one after a typed confirmation. |
| Logs | `tracing` with an allowlist of fields. Bodies are never logged. Errors have a redacted `Display`. Fetcher and parser stderr goes through a redactor into the user's own vault `job.log`, never to journald. The panic hook drops payloads. |
| Uploads | 20 MB limit. Magic-byte check (`%PDF-`, PNG/JPEG/HEIC/WebP, UTF-8 CSV). Page cap 200, pixel cap 40 MP. Images re-encoded (EXIF stripped). Files are parsed only in the sandbox. |
| Supply chain | `cargo-deny`, `cargo-audit`, `bun audit`, `uv lock` with hashes + `uvx pip-audit`, pinned Playwright Chromium. |

## 8. Fetcher and parser sandbox

- Each run: `bwrap` inside `systemd-run --user --scope -p MemoryMax=1.5G
  -p CPUQuota=150% -p RuntimeMaxSec=900`.
  - Read-only binds: the uv venv, the Playwright browsers, `/usr`.
  - `--tmpfs /tmp`, `--die-with-parent`, `--new-session`, `--cap-drop ALL`.
  - No bind of `data/`, `vaults/` or `$HOME`.
  - Parsers: `--unshare-net` (no network). Fetchers: network, but loopback,
    RFC1918, Tailscale (100.64.0.0/10) and the Ollama port are blocked.
- Chromium runs with `--no-sandbox`; bwrap + seccomp is the boundary. Ubuntu 24.04
  needs `deploy/apparmor/bwrap-pennywise` for unprivileged user namespaces.
- Secrets go only through stdin: credentials and the saved browser session in the
  first JSON line. Never in argv, env or logs. The new session state comes back as
  a `session_state` message and is stored in `blobs.db`.
- Each connector can be set to "ask me each time": credentials are typed for one
  run and never stored.
- At most 2 browsers in total and 1 fetch per user, with a fair queue.

## 9. Backups

- `pw backup` (systemd timer, nightly): locked vaults are copied as files;
  unlocked vaults use `ATTACH … KEY` + `sqlcipher_export` into a keyed copy. `system.db` and the server
  key are kept apart from the vault backups.
- Offsite: restic or borg over the backup folder. It is all ciphertext.
- Retention: 14 daily, 8 weekly. Restore per user with `pw vault restore`.
- Users can download their encrypted vault and a plain CSV/JSON export.

## Phase 1 implementation notes (2026-12-10)

- **Login without holding locks.** Argon2 runs off the async runtime, behind a
  two-permit semaphore, and never while `system.db` is locked (read slot → hash →
  verify and record). Unknown users hash dummy parameters of the same cost.
- **Lockout.** From the 5th failed login the account locks for 1 minute, doubling
  each time, up to 24 hours. A locked, disabled or unknown account and a wrong
  password all get `401 auth_failed` with the same text.
- **TOTP.** Seeds are sealed (XChaCha20-Poly1305, AAD `totp|<user_id>`) with
  `data/server.key` (0600). Not yet in `systemd-creds`: anyone who can read both
  `system.db` and `server.key` can read TOTP seeds (not vault data). A code's time
  step is used once; ten backup codes are stored as hashes and used once.
  `totp_required` is returned only after a correct password, which tells a caller
  the password was right; the lockout bounds this.
- **Recovery** needs the second factor when TOTP is on, sets a new password and
  issues a new recovery code; all sessions and device slots are revoked.
- **Sessions.** 256-bit token in `__Host-pw` (`Secure; HttpOnly; SameSite=Strict`),
  stored as SHA-256. Every write needs the exact `Origin` and the session's
  `X-PW-CSRF` token. A new login revokes the cookie it replaces; a password change
  revokes every session.
- **Vault keys in memory.** The data key is used to open the vault and then
  dropped (zeroized). The open SQLCipher connection holds the derived page key
  until the vault locks (logout, idle sweep, admin disable, shutdown).
- **Logs** name the route template, method, status and time only. `axum::rejection`
  logging is off by default because parser messages may quote request values. The
  API test captures all logs at TRACE and checks them for the canary, passwords and
  cookies.
- **Change feed** (SSE) carries sequence numbers only.

## Bank fetch implementation notes (2026-12-10)

- Bank logins are stored in the vault's `blobs.db` (`bank_secret`), which has
  no history table. They are never returned by any route; the Banks view
  shows only `has_login`.
- The server starts the fetcher (`PW_FETCHER_DIR`, default `./fetchers`) with
  a cleared environment (only PATH, HOME, LANG, TMPDIR, XDG_CACHE_HOME). The
  login goes only in the `hello` line on stdin, never in argv or env.
- The fetcher's stderr is read and dropped, because it can hold bank page
  text. Nothing a fetch reads is written outside the vault; lines stay in
  memory until the single `import.commit` command.
- Vehicles: "Find a picture" asks en.wikipedia.org for a vehicle model, and
  Wikimedia for the pictures. It is the only request to the internet that is not
  to the user's bank. It runs only on that button, sends only the model that the
  user typed and a neutral client name, follows no redirect, and is blocked in the
  demo. The page itself loads nothing from there (the CSP stays closed): the
  server hands the pictures over, and a chosen one is kept in the vault.
- The bill reader may use the owner's own model server on the home network
  (`PW_LLM_DIR`: a folder with `url` and `key`; `readers/src/pwread/home_llm.py`).
  Only a private address is accepted, with no proxy and no redirect, and only
  while no other job uses it; else Ollama on this computer answers. The key is
  read from a file, never in argv. Plain HTTP: the text of payments crosses the
  home network unencrypted, so use it only on a network you trust.
- One job per bank and vault, at most 3 browsers at once on the server. Logins
  of one vault run one after another, and a code goes only to the bank that
  asked for it. 20 minute limit, line size and line count limits.
- Pictures of bank pages are kept only when the connector names the step, only
  after its login, and only in the owner's encrypted `blobs.db`: 16 a fetch,
  the last 10 fetches of a bank. Removing the bank empties them.
- **Not done yet:** the bwrap sandbox of section 8. For now the fetcher runs
  as the server user, with network access. Add the sandbox before the server
  takes users other than the owner.
- The web app can no longer send payment or account-create commands
  (`cmd::CLIENT_COMMANDS`); payments come from the bank only.
- Each bank connection keeps its own browser profile (cookies and site
  storage) so the bank sees the same device each time. It is stored as tar.gz
  in the vault's `blobs.db` (`bank_profile`), sent to the fetcher in
  `hello.session_state`, unpacked only in the fetch's private temp workdir
  (removed at the end), and saved back only after a whole fetch. Caches are
  pruned first; the limit is 8 MiB. Unpacking refuses paths that leave the
  folder. Removing the bank blanks the profile.
