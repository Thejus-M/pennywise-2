#!/usr/bin/env python3
"""Axis credit card: you scroll its payments in your own browser, this reads
them from pictures of that window and saves them after you say yes.

    uv run --no-project scripts/axis-card.py --user <your Pennywise user>
    ... --all            every past statement too
    ... --from <folder>  read pictures taken before

The pictures stay on this PC (data/axis-samples/) and are deleted after a save.
"""
import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools" / "import"))

import axis_card  # noqa: E402
import card_capture  # noqa: E402
from axis_sync import get_bank  # noqa: E402
from common import Api  # noqa: E402


def main() -> None:
    p = argparse.ArgumentParser(description="Axis credit card payments, read while you scroll them.")
    p.add_argument("--url", default="http://127.0.0.1:8640", help="your Pennywise server")
    p.add_argument("--user", required=True, help="your Pennywise user name")
    p.add_argument("--all", action="store_true", help="every past statement, not only back to the last saved payment")
    p.add_argument("--from", dest="old", type=Path, help="a folder of pictures of the unbilled list")
    p.add_argument("--title", default=card_capture.TITLE, help="words of the card page's window title (a pattern)")
    p.add_argument("--no-open", action="store_true", help="the Axis page is already open")
    p.add_argument("--keep", action="store_true", help="keep the pictures after the save")
    a = p.parse_args()
    if a.old and not a.old.is_dir():
        raise SystemExit(f"No such folder: {a.old}")
    api = Api(a.url)
    api.login(a.user)
    axis_card.read_card(api, get_bank(api), a.all, a.title, a.keep, a.all, a.old and a.old.resolve(), a.no_open)


if __name__ == "__main__":
    main()
