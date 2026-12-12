# Pennywise 2.0

A self-hosted, multi-user personal finance app. Each user has a private,
encrypted vault. No user can see another user's data, and nothing is shared
between users.

- Bank data comes from server-side fetchers (OTP and QR in the browser) or from
  uploaded PDF and CSV statements.
- A payment keeps one id forever, every change is recorded, and undo works.
- One Rust core holds all money rules; the PWA uses the same code as WASM.

Status: **Phase 0 (foundations)**. The encrypted storage, history, undo and the
`pw` admin CLI work; there is no server or UI yet.

```sh
pw --data ./data init
pw --data ./data user add anu          # asks for a password, prints a recovery code
pw --data ./data user ls
pw --data ./data vault check anu       # unlocks with anu's password, checks health
```

## Docs

- [Principles](docs/PRINCIPLES.md): the six hard requirements.
- [Plan](docs/PLAN.md): scope, schema, phases.
- [Architecture](docs/ARCHITECTURE.md)
- [Security](docs/SECURITY.md): threat model, key hierarchy, sandbox.
- [Fetcher protocol](docs/PROTOCOL.md)
- [Decisions](docs/adr/)

## Layout

```
crates/   core · core-wasm · crypto · store · server · cli   (Rust workspace)
web/      SvelteKit PWA (bun)
fetchers/ bank fetchers (uv, Python + Playwright)
parsers/  statement parsers (uv, no network)
testdata/ anonymised golden files only
deploy/   systemd units, Caddy examples, sandbox profiles
docs/     plan, architecture, security, protocol, ADRs
```

## Develop

Tools come from `mise.toml` (rust, bun, just). Python uses uv only.

```sh
just check   # cargo check, web check, uv sync
just test
```
