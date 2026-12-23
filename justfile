# Pennywise 2.0 tasks. Tools come from mise.toml; Python uses uv only.

default:
    @just --list

# Type-check and sync everything
check:
    cargo check --workspace
    cd web && bun run check
    cd fetchers && uv sync
    cd parsers && uv sync
    cd readers && uv sync

# Run all tests
test:
    cargo test --workspace
    cd web && bun run test
    cd fetchers && uv run pytest -q || test $? -eq 5
    cd parsers && uv run pytest -q || test $? -eq 5
    cd readers && uv run pytest -q || test $? -eq 5

# Lints
lint:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo deny check --hide-inclusion-graph

# Build the PWA (the server embeds web/build; build this before the server)
web:
    cd web && bun run build

# What CI runs
ci: web lint check test
