#!/usr/bin/env python3
"""Axis: every payment Axis keeps: the credit cards, then the savings account
(the fetch reads both).

    uv run --no-project scripts/axis-all.py --user <your Pennywise user>
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools" / "import"))

from axis_sync import main  # noqa: E402

if __name__ == "__main__":
    main(full=True)
