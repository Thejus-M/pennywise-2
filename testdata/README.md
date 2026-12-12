# testdata

Golden files for parsers, fetchers and rules.

- `golden/<bank>/<case>.{html,pdf,csv}` with the expected `<case>.jsonl`.
- `rules/*.yaml`: rule cases run against native Rust and WASM.

**Only anonymised data goes here.** Real bank pages and statements must pass the
scrub script first. CI greps for canary values and fails on any real name,
account number or amount from a personal file.
