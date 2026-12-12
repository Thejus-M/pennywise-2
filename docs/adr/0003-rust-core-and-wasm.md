# 0003 — One Rust core, also compiled to WASM

Status: accepted (2026-12-10)

## Context
The old app had the same rules in Model.js, a generated copy, maths.ts, Python and QML. They drifted (8 bugs, 'to sync' count wrong 6 times).

## Decision
crates/core holds every money rule as pure Rust with no IO. The server uses it natively. The PWA loads the same code as WASM for the split editor and live previews.

## Consequences
- One rules test suite (TOML cases) runs on native and WASM.
- Split maths use integer largest-remainder, so parts sum exactly.
- The WASM bundle is lazy-loaded to keep the first load small.
