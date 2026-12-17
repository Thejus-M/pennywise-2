#!/usr/bin/env python3
"""Axis: only what is new since the last fetch (savings payments, and the list of credit cards).

    uv run --no-project scripts/axis-update.py --user <your Pennywise user>
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools" / "import"))

from axis_sync import main  # noqa: E402

if __name__ == "__main__":
    main(full=False)
