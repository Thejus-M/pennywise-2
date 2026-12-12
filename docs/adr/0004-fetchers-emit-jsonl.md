# 0004 — Fetchers and parsers only emit JSONL

Status: accepted (2026-12-10)

## Context
Old fetchers wrote to the database step by step, made ids from bank text and raced each other.

## Decision
Fetchers (Python + Playwright, uv) and parsers run in a bwrap sandbox. They get secrets on stdin and print JSONL (docs/PROTOCOL.md). The daemon stages, matches, guards and commits in one transaction.

## Consequences
- No partial imports; empty or strange reads are rejected or held.
- Fetchers cannot read any vault or reach the LAN.
- Python stays only in fetchers/ and parsers/.
