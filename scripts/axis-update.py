#!/usr/bin/env python3
"""Axis: only what is new: the savings account, then the credit card back to the
last saved payment (you scroll the card's page in your own browser).

    uv run --no-project scripts/axis-update.py --user <your Pennywise user>
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools" / "import"))

from axis_sync import main  # noqa: E402

if __name__ == "__main__":
    main(full=False)
