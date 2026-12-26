# pwfetch

Bank fetchers (Python + Playwright). Managed with uv only. They speak the JSONL
protocol in `docs/PROTOCOL.md` and never touch a database.

```sh
uv sync
uv run pytest
uv run playwright install chromium   # once
uv run patchright install chromium   # once, for Axis
uv run python -m pwfetch.run         # the server runs this; hello comes on stdin
```

Banks: SBI (savings and credit card, one YONO login and one OTP). The SBI code
in `src/pwfetch/banks/sbi/` comes from `finance-fetchers/sbi-statement-fetcher`
(commit d098083) with these changes: credentials come from the `hello` line,
prompts go through `guard.ASK` (the server's clipboard is never read), the
run's files live in a temporary folder removed at the end, and
`transactions.collect_all` takes `stop_before` for the overlap read.
Torch is CPU-only (see `pyproject.toml`).
