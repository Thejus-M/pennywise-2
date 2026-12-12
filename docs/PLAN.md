# Pennywise 2.0 — new multi-user project, built from scratch

> The six principles in [PRINCIPLES.md](PRINCIPLES.md) are hard requirements and override this plan where they differ.

## Context
- The old app has had 90 bugs in 8 days. Splits and bills are lost when an id changes, and nothing records why. The 06-from-scratch analysis found the root causes.
- The user wants a **new project, Pennywise 2.0**, in a new repo. It is built from scratch with all the improvements, and it is **multi-user**:
  - no user can see any detail of another user;
  - no data is shared between users;
  - each user's own DB is the single source of truth.
- **User decisions:**
  - **Hosting:** family and friends on the owner's server (LAN or Tailscale) **and** safe on the public internet (VPS).
  - **Data isolation:** one encrypted DB per user.
  - **Start:** empty; no data is imported from the old app.
  - **Bank data:** the server runs the bank fetchers for each user, and users can also upload PDF or CSV statements.
  - **Cashew:** a later, optional push-only adapter for each user.
  - **Bar widget:** later, as a thin client.
  - **Repo:** `Projects/pennywise-2`.
- **Reference design:** `/run/media/pc/MY Drive/Docs/Notes/architecture/06-from-scratch.md` and `06-db-structure.html`.

## Bootstrap steps (done when the repo was created)
1. Check the mount with `findmnt "/run/media/pc/MY Drive"`. Create `/run/media/pc/MY Drive/Projects/pennywise-2`. Run `git init -b main`. Link it with `ln -s … ~/Work/pennywise-2`.
2. Write the docs:
   - `docs/PLAN.md`: this plan in full;
   - `docs/SECURITY.md`: the threat model and key hierarchy;
   - `docs/ARCHITECTURE.md`;
   - `docs/PROTOCOL.md`: the fetcher JSONL protocol;
   - `docs/adr/0001…0006`: SQLCipher per user, unlocked vs authenticated, Rust core + WASM, fetchers emit JSONL only, no Cashew in v1, Caddy in front;
   - `README.md`;
   - `CLAUDE.md`: repo rules (uv only; commits by the user with no AI line; real bank data never in the repo; files stay on the external drive).
3. Add the Phase 0 skeleton:
   - the Cargo workspace with empty crates `core`, `core-wasm`, `crypto`, `store`, `server`, `cli`;
   - `web/`, created with SvelteKit + bun;
   - `fetchers/` and `parsers/`, each a uv project;
   - `testdata/`, `deploy/`, `justfile`, `mise.toml`, `deny.toml`, `.gitignore` (blocks `*.db`, `vaults/`, `.env`, `data/`).
   - Check that `cargo check`, `bun run check` and `uv sync` pass.
4. Make the first commit as the user, with no AI attribution. Then report and stop. Phase 0 coding starts only when the user says go.

## 1. Threat model (top of SECURITY.md)
| Threat | Protected | How |
|---|---|---|
| Stolen disk, VPS snapshot, leaked backup | Yes | Each vault is SQLCipher with a random per-user key (DEK). Files at rest are ciphertext. |
| Query or handler bug reads another user | Yes, by structure | One DB file per user. The connection comes only from the session. Financial tables have no `user_id`. |
| Admin or anyone with file access | Yes | The system DB has no financial data. Vaults cannot be read without the user's secret. |
| Root on the running server with intent (swaps the binary, reads memory) | **No** | No self-hosted design stops this. Say it to users plainly. Mitigations: signed release hash, audit of binary changes. |
| User loses the password **and** the recovery code | Data lost | No key escrow, by design. Signup says this and asks the user to confirm. |

## 2. Security and tenancy design
- **Storage:** SQLCipher via rusqlite `bundled-sqlcipher-vendored-openssl`.
  - Open with a raw key, then set `foreign_keys=ON`, WAL, `synchronous=FULL` and `cipher_memory_security=ON`.
  - Each vault has 2 files: `vaults/<uuid>/main.db` (data) and `blobs.db` (photos, statement originals, bank browser sessions). Each file has its own HKDF subkey.
  - File names are opaque UUIDs, never usernames.
- **Key hierarchy (`crates/crypto`):**
  - One random DEK per vault. It is wrapped (XChaCha20-Poly1305, AAD = vault|slot|kind|version) by one slot per method:
    - **password:** Argon2id 64 MiB, t=3;
    - **recovery code:** 160 bits (8 groups of 4), shown once, the user types 2 groups back;
    - **passkey PRF:** optional;
    - **device:** opt-in "keep this device unlocked 30 days", **off by default**.
  - One Argon2 run gives two keys through HKDF: an auth key (the server stores only its hash) and the KEK.
  - A password change rewraps one slot and revokes the device slots. `pw vault rekey` rotates the DEK.
  - DEK in `SecretBox` + zeroize; no core dumps (`PR_SET_DUMPABLE 0`, `LimitCORE=0`).
  - A semaphore allows at most 2 Argon2 runs at once. An unknown username gets a dummy hash, so timing reveals nothing.
- **Logged in vs unlocked:** session states are anonymous → authenticated → unlocked (DEK in memory).
  - After a server restart, the API returns `423 Locked`, and the PWA shows an unlock sheet without a logout.
  - Idle lock is 30 min by default, per user from 5 min to 12 h.
  - A running job holds a lease of at most 2 h.
  - On lock: checkpoint, close and zeroize.
- **Jobs need the vault unlocked:** fetch (it needs an OTP anyway), parse, OCR, derived recompute and checks.
  - Locked vaults: nightly backup only, as a plain file copy of ciphertext.
  - Bill-due push: the server keeps only `scheduled_push(user, fire_at)` and sends generic text ("a card bill needs a look"). No names or amounts.
- **System DB (`data/system.db`):** users, key slots, webauthn creds, TOTP (sealed with a server key from systemd-creds), sessions, devices, invites, auth events, job_run (kind and state only), push subscriptions.
  - **No financial data, bank names, last-4 digits or amounts.**
  - A canary test enforces this.
- **Tenancy in code:**
  - The `SessionVault` extractor gives `UserDb`, a newtype with a private constructor in `server/src/tenancy.rs`. It is the only route to a vault.
  - No route takes a user id, vault id or path.
  - Admin routes get `AdminCtx` with no vault access.
  - Each open vault has one writer actor and a read pool of 2. An LRU allows at most 64 open vaults.
- **Internet hardening:**
  - **TLS and proxy:** Caddy in front (ACME on a VPS; tailscale or internal CA on the LAN). The daemon listens on 127.0.0.1 or a unix socket.
  - **Login:** invite-only signup; password (12+ characters, zxcvbn ≥ 3) + TOTP + backup codes + passkeys (webauthn-rs).
  - **Sessions:** `__Host-` cookie, SameSite=Strict, hashed token, rotated on login.
  - **Rate limits:** `tower_governor` per IP and per user; lockout with a doubling delay.
  - **CSRF:** Origin check + header token.
  - **Headers:** strict CSP (SvelteKit hash mode, `wasm-unsafe-eval`); HSTS, nosniff, no-referrer, COOP and CORP.
  - **Admin panel:** user list, storage, invites, disable or delete, job counts. **No impersonation and no data.**
  - **Logs:** allowlisted `tracing` fields; bodies never logged; fetcher stderr is redacted into the user's own vault `job.log`.
  - **Uploads:** 20 MB limit, magic-byte check, page and pixel caps, images re-encoded (EXIF stripped), files parsed only in the sandbox.
  - **Supply chain:** `cargo-deny`, `cargo-audit`, `bun audit`, `uv lock` + `uvx pip-audit`.
- **Fetcher and parser sandbox:**
  - Each run is `bwrap` inside `systemd-run --scope` (MemoryMax, CPUQuota, RuntimeMaxSec=900), with read-only binds of the venv and the browsers.
  - It sees a tmpfs only, with no `data/`, `vaults/` or `$HOME`.
  - Network: parsers have none (`--unshare-net`). Fetchers have egress, but not to loopback, LAN, Tailscale or Ollama.
  - Credentials and the saved browser session go **only through stdin**. The new session state comes back as a JSONL message and is stored in `blobs.db`.
  - At most 2 browsers in total and 1 fetch per user, with a fair queue.
- **Backups:**
  - `pw backup` timer: locked vaults are copied as files; unlocked vaults use `ATTACH … KEY` + `sqlcipher_export` into a keyed copy.
  - `system.db` and the server key are kept separate. Offsite restic on ciphertext is optional.
  - Restore is per user (`pw vault restore`).
  - Users can download their encrypted vault and a plain CSV/JSON export.

## 3. Architecture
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
- **Core:** pure (no IO). `store` maps rows to core structs.
- **Commands:** typed Rust enums per family (`account`, `txn`, `rule`, `payee`, `split`, `person`, `refund`, `transfer`, `card`, `receipt`, `import`, `review`, `settings`, `undo`). TS types come from `ts-rs`.
- **Reads:** paged `/api/v1/views/*` + an SSE `/changes` feed for each session.
- **Fetcher protocol v1 (JSONL):**
  - stdout: `hello`, `progress`, `need_otp`, `qr`, `need_input`, `account{ext_ref}`, `line`, `card_cycle`, `card_state`, `balance`, `window{complete}`, `session_state`, `end`/`error`;
  - stdin: `hello` (with credentials), `otp`, `input`, `cancel`.
  - Fetchers never make ids and never assume the owner's accounts. Each user maps `ext_ref` to their own account once.
- **Import:** stage → matcher → guards → commit, hold or reject.
  - An empty read is rejected.
  - More than 20% unmatched is held.
  - Balance mismatch (opening + lines ≠ closing) is flagged.
  - Ambiguous matches go to the review queue, never auto-merged.

## 4. Schema v1 (per-user `main.db`)

> **Superseded in detail by [DATA-MODEL.md](DATA-MODEL.md)** (2026-12-10), which
> adds the rules for the future insights in [roadmap/insights-notes.md](roadmap/insights-notes.md):
> every store of value is an account, one `flow` per payment, allocation lines,
> local booking dates and FY, fixed-point units and rates, payment rail, and a
> fact/estimate basis. The list below is the original summary.
- **Conventions:**
  - money is integer `*_minor`, with a currency on each account (INR first; foreign spend keeps `orig_amount` + `orig_currency`);
  - every FK is `ON DELETE RESTRICT`;
  - user tables have `deleted_at`, and a BEFORE DELETE trigger refuses deletes except in purge mode;
  - history triggers are generated after each migration from the live schema, and a test fails if any user table lacks them;
  - the delete guard calls a connection-scoped SQL function (`pw_purge_allowed()`), because a main-schema trigger cannot read a temp table (spike result).
- **Tables:**
  - **Meta:** `vault_meta`, `setting` (replaces all JSON state).
  - **Accounts:** `account` (user-defined: institution, kind, last4, currency, **opening balance + date**, limit, statement/due day, pool, connector), `credit_pool`, `connector` (bank login, encrypted in the vault), `connector_account(ext_ref → account)`.
  - **Ingest:** `import_run`, `observation`, `txn` (UUIDv7, status pending/settled/lapsed/reversed, `merged_into`), `obs_link` (method, score, pinned), `match_review`, `csv_profile`.
  - **Cards:** `card_state`, `card_statement`, `bill_mark`, `balance_reading`.
  - **Classify:** `category` (default tree seeded at signup), `payee`, `payee_key`, `rule`, `txn_user` (category with scope txn/payee, payee, note, reviewed_at).
  - **People and splits:** `person`, `person_group(+member)`, `split` (txn or receipt), `split_share`, `settlement`, `settlement_alloc`.
  - **Links:** `transfer` (a rejected pair is remembered), `refund_link`, `refund_flag`.
  - **Receipts:** `receipt` (`user_edited` fields are never overwritten by OCR), `receipt_item`, `receipt_charge`, `receipt_link`.
  - **Infra:** `command_log`, `history`, `changes`, `job`, `notification`.
  - **Suggestions:** `suggestion` (txn, kind, proposed value, model, state open/accepted/dismissed): AI output never writes `txn_user` directly.
  - **Derived:** `d_txn` (category, cat_source, payee, flow, rail, my_cost, owed_to_me, transfer, refund_of, statement, month, FY); `d_month`, `d_month_category`, `d_month_payee`, `d_card`, `d_balance`, `d_person`.
  - **v1.1:** `trip`, `trip_txn`, `envelope*`, `recurring`, `tag`.
- **`blobs.db`:** `blob(blake3 id, mime, bytes)`, `bank_session(connector_id, state)`.

## 5. Repo layout
```
pennywise-2/
  crates/{core, core-wasm, crypto, store (migrations + trigger gen + derive), server, cli}
  web/        SvelteKit Svelte 5 SPA, bun, vite-plugin-pwa, Playwright e2e
  fetchers/   uv: pwfetch/{protocol,guard,browser,otp,run} + banks/{hdfc,axis,sbi,icici}
  parsers/    uv: pwparse/{pdf,csv,generic_csv} + banks/*   (no network)
  testdata/   anonymised golden files only (+ canary grep in CI), rules/*.toml
  deploy/     pennywised.service (hardened), pw-backup timer, Caddyfile.{lan,vps}, apparmor, bwrap
  docs/       PLAN, ARCHITECTURE, SECURITY, PROTOCOL, OPERATIONS, adr/
  justfile  mise.toml  deny.toml  .github/workflows/ci.yml (mirrored by `just ci`)
```
No Docker in v1: bwrap needs the host. systemd is the supported path.

## 6. Feature scope
The current, complete feature list with status is [FEATURES.md](FEATURES.md); the table below is the original scope.
| v1 | v1.1 | Later |
|---|---|---|
| Invite signup, password, recovery code, TOTP, devices, lock/unlock, admin panel, passkeys + PRF | Receipts: upload, share target, viewer, link | Cashew push-only adapter, per user |
| User-defined accounts, credit pools, manual and cash txns | Receipt OCR (local Ollama) + autolink, split from items | Thin Omarchy widget client |
| CSV upload with column mapper; PDF/CSV parsers for HDFC, Axis, SBI, ICICI | Trips, budgets/envelopes, recurring | LAN "fetch agent" if banks block the VPS |
| Server fetch for 4 banks (OTP, QR and captcha in the browser, cancel, status) | AI category guess | INDmoney portfolio, deliveries, calendar |
| Import review queue; list, search, filters, details, keyboard | Charts, FY view, saved views | Offline command queue |
| Categories, payees, rules editor, "reviewed" mark (replaces "tracked") | Offline encrypted read cache | |
| Transfers, card bill pay, refunds, splits + people + settle, owed to me | | |
| Cards: cycles, bills, due, limits; month summary; balances; breakdowns | | |
| Undo + per-txn history; export CSV/JSON + vault download; generic bill-due push; PWA, dark/light, a11y | | |
| **Never:** any data shared between users | | |

## 7. Phases (one developer with AI help)
| # | Weeks | Ships | Key tests |
|---|---|---|---|
| 0 Foundations | 2 | Workspace, CI, crypto crate, SQLCipher spike, migrations + trigger generator, command bus + undo on a toy table, `pw init`/`pw user add` | Wrong password fails; rewrap keeps the DEK; recovery unlock; AAD swap fails; raw file has no canary; backup opens only with the key; delete guard; cmd replay |
| 1 Auth + tenancy + shell | 3 | Invite signup, recovery, password+TOTP, sessions/devices, idle lock, 423 unlock, CSRF/CSP/headers, rate limits, admin panel, web shell (old tokens.css/DESIGN.md as reference), SSE, Caddy on the LAN | **Tenancy suite:** two canary vaults; every route walked with A's session and B's ids gives 404; SSE never carries B's data; **leak scan** of system.db, journald and /tmp |
| 2 Ledger core | 3 | Accounts, manual txns, CSV import → matcher → txn, list/search/filters/details, categories/payees/rules, month summary, d_*, review queue, `pw check`. **A friend can use it with CSV only** | Matcher property tests (re-import is a no-op, order does not matter, k equal lines → k txns, user data never detached, merge/unmerge, missing → review); `pw check --derived` |
| 3 Statements + fetchers | 4 | pwfetch, sandbox launcher, credentials + bank session in the vault, OTP/QR sheet, cancel; HDFC, then Axis, SBI, ICICI; PDF parsers with a password prompt; import guards | Golden files per bank; protocol conformance in Rust and Python; sandbox cannot read vaults or reach LAN/loopback; no secrets in argv/env; fuzzing of ingest; old bank-quirk bugs become fixtures |
| 4 Money features | 3 | Transfers, card pay, cards/bills/limits, refunds, splits + people + settlements (editor on core.wasm), bill-due push | Split parts sum **exactly** (integer largest remainder), native = WASM; TOML cases ported from the old maths/insights tests |
| 5 PWA polish | 2 | Install, service worker, keys, a11y, perf budget (JS < 60 KB gzip without the lazy WASM), export, vault download | Playwright e2e at 390 and 1440: signup → CSV → categorise → split → undo → lock → unlock; axe |
| 6 Hardening | 2 | Passkey PRF, device slot, VPS docs (India region), backup timer + restore drill, SECURITY.md, ASVS L2 check | Restore drill in CI; session fixation and replay tests; virtual-authenticator PRF test; port scan |
| **v1** | **~19** | | |
| v1.1 | 5–6 | Receipts + OCR, trips, envelopes, recurring, offline cache, AI guess | OCR golden images; `receipt_check` properties |

Order: auth and vault come first, then CSV use, and scraping comes last. Each milestone works without the riskiest part.

## 8. Old code to port by reading (copy no data)
- **`core::spend`:** `home.transactions/Model.js` (`isTransferRow`, `isRefundRow`, `isCardPayRow` with the bank patterns moved into per-bank data, `isOwnMoveRow`, `isPaybackRow`, `rowCost`, `spendSummary`).
- **`core::bills`:** Model.js (`billParts`, `cardGap`, `creditLimitPools`, `dueCountdown`).
- **`core::split`:** `penniwise/web/src/lib/split/maths.ts` + `maths.test.ts`. Change float maths to integer largest remainder.
- **Other core modules:**
  - `core::payee_key` from `txdb/keys.py`;
  - `core::transfer` from `txdb/transfers.py`;
  - `core::refund` from `txdb/refunds.py` + Model.js `refundMatchScore`;
  - `core::filter` from Model.js `filterTransactions` and `parseAmountInput`;
  - `core::receipt` (v1.1) from the Model.js receipt functions + `receipt-ledger-stitcher`.
- **Server:** `penniwise/server/src/{auth,passkey,fetch,secrets}.rs`: the argon2 lockout, the webauthn builder, the process-group spawn with stdin OTP and killpg, the XChaCha pattern.
- **Fetchers:** `finance-fetchers/*/src/{guard,browser}.py` (5 copies become 1), plus the per-bank login/navigation/parse files. Remove `store.py`, `make_row_id`, `.env` secrets and the owner-specific maps.
- **Seed:** the category tree from `txdb/cashew_categories.json` only. Never take `cashew_rules.json`, because it holds personal names.
- **Fixtures:** real bank HTML must be anonymised by a scrub script before it enters `testdata/`. A CI canary grep checks this.

## 9. Risks and defaults (the user can change them later)
- **Banks may block VPS traffic.** Prefer an India-region VPS or fetching from the home node. Statement upload always works, and it ships first (Phase 2).
- **Friends' bank credentials:** each connector has an option "ask me each time" (not stored). Storing credentials is opt-in.
- **Defaults:**
  - device slot **off**;
  - idle lock 30 min;
  - signup by invite only;
  - the admin is a separate account from the owner's normal user;
  - plan for about 10 users.
- **Spikes in week 1 of the phase:**
  - SQLCipher backup encryption and build time (Phase 0);
  - bwrap with Chromium on the VPS distro, including the AppArmor userns limit (Phase 3);
  - PRF support on the user's phone and browser (Phase 6).
- **OCR** on a CPU-only VPS is slow, so it is behind a feature flag with a queue of 1.

## 10. Verification
- **Setup (this session):**
  - `git -C "/run/media/pc/MY Drive/Projects/pennywise-2" log` shows 1 commit by the user, with no AI line;
  - `test -L ~/Work/pennywise-2`;
  - `cargo check --workspace`, `bun run check` (in web/) and `uv sync` (in fetchers/ and parsers/) pass;
  - `.gitignore` blocks `*.db` and `vaults/`.
- **Each phase:** run its test column above with `just ci`. The tenancy suite and the leak scan run on every CI run from Phase 1 on.

## 10b. Roadmap after v1 (proposal, 2026-12-10, waits for the owner)
The owner's insight goals are saved in [roadmap/insights-notes.md](roadmap/insights-notes.md).
Proposal: the schema hooks (flow, rail, category nature/fixity, income source, account
class/tracking/liquidity/purpose, allocation lines, local dates and FY) go into
**Phase 2**. The features come after v1: **Intelligence I** (overview, spending,
savings, emergency fund, goals, recurring, 30-day forecast, safe-to-spend, FY report),
**Wealth** (investments, loans, deposits, net worth, retirement, payslips), **India
tax** (rule data per tax year), **AI advisor** (insight rules, monthly report, health
score). Details: [INSIGHTS.md](INSIGHTS.md).

## 11. Status and carried-over items
- **Phase 0 — done (2026-12-10, branch `phase-0`).** Crypto key slots, SQLCipher vaults,
  migrations, generated history and delete-guard triggers, command bus with replay and
  undo, recorded purge, private file modes, `pw init` / `user add` / `user ls` /
  `vault check`, cargo-deny in CI.
- **Before migration 0002 lands:** `Vault::open` migrates silently. Take a keyed backup
  (`backup_to`) before applying a migration to an existing vault, and make
  `pw vault check` report "needs migration" instead of applying it.
- **Phase 1:** after an unlock with the recovery code, issue a new recovery code (the old
  one may have been seen). `UserDb` must not deref to a raw connection; request code gets
  commands and views only.
- **Phase 1:** SQLCipher logs decrypt failures to stderr ("ERROR CORE …"). They hold no
  data, but route them through the log redactor with the rest of stderr.
- **Phase 1 (server, 2026-12-10):** `pennywised` with tenancy extractors, auth routes,
  CSRF/Origin, limits, headers and SSE (commit a174151). Still open in Phase 1: the web
  shell, Caddy on the LAN, `deploy/` files.
- **Before deploying behind Caddy:** set `PW_TRUSTED_PROXY=127.0.0.1` in the systemd
  unit and Caddy docs. Without it every client is 127.0.0.1 and shares one login
  bucket. Log a startup warning when binding to loopback with secure cookies and no
  trusted proxy.
- **Router and `ROUTES`:** mount the router by looping over `ROUTES`, so a route can
  never be added without the tenancy walk seeing it.
- **`system.rs` manual transactions:** `set_password`, `reset_after_recovery` and
  `totp_confirm` use `BEGIN IMMEDIATE`/`COMMIT` by hand; with mutex-poison recovery a
  panic inside could leave a transaction open. Move them to rusqlite transactions.
- **SSE** keeps running after logout or lock (it carries sequence numbers only); close
  streams when the session or vault ends.
- **Temp files:** check where SQLCipher puts temp files, or set `temp_store=MEMORY`, so
  the `/tmp` leak scan in the plan holds.
