#!/usr/bin/env python3
"""Axis credit card: take pictures of the payments while you scroll them.

    uv run --no-project scripts/axis-card.py

You log in and scroll in your own browser; this only takes pictures of that
window. It does not read the payments yet (the reader is made from the first
pictures). They are kept in data/axis-samples/, which git ignores.
"""
import argparse
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools" / "import"))

import card_capture  # noqa: E402


def main() -> None:
    p = argparse.ArgumentParser(description="Pictures of the Axis card page, while you scroll it.")
    p.add_argument("--title", default=card_capture.TITLE, help="words of the card page's window title (a pattern)")
    p.add_argument("--no-open", action="store_true", help="the Axis page is already open")
    a = p.parse_args()
    for tool in ("grim", "hyprctl"):
        if not shutil.which(tool):
            raise SystemExit(f"{tool} is not installed.")
    c = card_capture.capture(a.title, open_login=not a.no_open)
    if c.files:
        print(f"Done: {len(c.files)} pictures in {c.files[0].parent}")
        return
    print("No picture was taken: the card page was never the window in front.")
    for t in sorted(c.titles):
        print("  Axis window seen:", t)
    if c.titles:
        print("If one of these is the card page, run this again with --no-open --title \"<words from it>\"")


if __name__ == "__main__":
    main()
