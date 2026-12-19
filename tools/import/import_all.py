"""Import the widget's details for every bank into Pennywise 2.0 in one run.

    cd tools/import
    uv run --no-project python import_all.py --user admin            # dry run (counts only)
    uv run --no-project python import_all.py --user admin --apply    # write
    uv run --no-project python import_all.py --user admin --banks hdfc,icici --apply

One password, one login. Banks run in this order: SBI, HDFC, ICICI, AXIS. A bank that stops
(for example payments missing from Pennywise) does not stop the others; a summary at the end
says what happened. It is safe to run again: what is done stays, the saved matches make the
second run fast, and a 429 from the server makes it wait and go on. A payment that already has
its own category lines is left alone. Run `plan.py` first if you also want envelopes and trips.
The widget database is opened read only; nothing is deleted.
"""
from __future__ import annotations

import argparse

import common

ORDER = ["SBI", "HDFC", "ICICI", "AXIS"]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    common.add_args(ap)
    ap.add_argument("--banks", default=",".join(b.lower() for b in ORDER),
                    help="comma list, default: sbi,hdfc,icici,axis")
    a = ap.parse_args()
    wanted = [b.strip().upper() for b in a.banks.split(",") if b.strip()]
    bad = [b for b in wanted if b not in ORDER]
    if bad:
        raise SystemExit(f"unknown bank: {', '.join(bad)} (use {', '.join(b.lower() for b in ORDER)})")
    banks = [b for b in ORDER if b in wanted]

    api = common.Api(a.server)
    api.login(a.user)
    result: dict[str, str] = {}
    for bank in banks:
        print(f"\n=== {bank} ===")
        try:
            common.run(bank, a, api)
            result[bank] = "done" if a.apply else "checked (dry run)"
        except SystemExit as e:
            # a bank that stops says why; the others still run
            result[bank] = f"stopped: {e}"
            print(f"\n{bank} stopped: {e}")
    print("\n=== summary ===")
    for bank in banks:
        print(f"  {bank:6} {result[bank]}")
    return 0 if all(not r.startswith("stopped") for r in result.values()) else 1


if __name__ == "__main__":
    raise SystemExit(main())
