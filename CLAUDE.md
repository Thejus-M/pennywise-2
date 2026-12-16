# Pennywise 2.0 — rules for agents

Read `docs/PRINCIPLES.md` first, then `docs/DATA-MODEL.md` (schema rules for every new table), `docs/PLAN.md`, `docs/ARCHITECTURE.md` and `docs/SECURITY.md`.
The six principles (single source of truth, auditability, financial accuracy, privacy,
progressive intelligence, local-first receipts) are hard requirements: a change that
breaks one is a bug even when tests pass.

## Hard rules

- **No data crosses users.** Never add a route, query or job that takes a user id, a
  vault id or a file path from a request. Vault access goes only through `UserDb`
  (`crates/server/src/tenancy.rs`). Admin code gets `AdminCtx` and has no vault access.
- **No financial data outside the vault.** Never write amounts, merchants, bank names
  or last-4 digits to `system.db`, logs, panics, argv, env or `/tmp`.
- **Never delete user data by accident.** Foreign keys are `ON DELETE RESTRICT`. Use
  `deleted_at` and `merged_into`. Every new user table gets history triggers (generated
  in `crates/store/build.rs`).
- **One copy of each rule.** Money rules live only in `crates/core`. The web app uses
  `core-wasm`; it never re-implements a rule in TypeScript.
- **Fetchers and parsers only print JSONL** (`docs/PROTOCOL.md`). They never open a
  database and never make ids. Secrets travel only on stdin.
- **Real bank data never enters the repo.** `testdata/` holds anonymised files only.

## Tooling

- Tools come from `mise.toml`. Run `just check` and `just test`.
- Python: uv only (`uv sync`, `uv add`, `uv run`, `uvx`). Never pip.
- The repo lives on the external drive (`/run/media/pc/MY Drive/Projects/pennywise-2`);
  `~/Work/pennywise-2` is a symlink to it.

## Git

- Commit with plain `git` as the user (repo identity). Do not set `--author`.
- No AI attribution: no `Co-Authored-By` or similar lines in commits or PRs.
- Commit after each finished feature, on a branch off `main`.

## UI libraries

Installed in `web/`: `bits-ui` (headless primitives, the Radix/Base UI port; its `Command` is the cmdk port), `svelte-sonner` (toasts), `vaul-svelte` (drawer), `@number-flow/svelte` (animated numbers). Prefer them for new dialogs, popovers, drawers, toasts, command menus and changing numbers. shadcn-svelte is not set up (it needs Tailwind; the app uses its own CSS). Magic UI, Aceternity, 21st.dev, Beautiful UI and ShitUI are React: use them as design ideas only.
