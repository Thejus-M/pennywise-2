"""Mirage (Cactus Compute, on this computer): boxes of the things on a bill photo. They help
`prodcrop` to find product pictures that its pixel search misses.

PW_MIRAGE is a folder with the engine (`libcactus.so`) and the model (`mirage.cact`); both are
called directly, so nothing is downloaded and nothing is sent. It runs in its own process
(`python -m pwread.mirage <photo> <out.json>`): a fault in the engine never stops the cutter.
"""

from __future__ import annotations

import ctypes
import json
import os
import subprocess
import sys
from pathlib import Path

BUFFER = 16 * 1024 * 1024


def kit() -> Path | None:
    d = Path(os.environ.get("PW_MIRAGE") or "/nonexistent")
    return d if (d / "libcactus.so").is_file() and (d / "mirage.cact").is_file() else None


def boxes(photo: Path, out: Path, timeout: float = 45) -> bool:
    """Write Mirage's answer for `photo` to `out`. False: not set up, or it failed."""
    if kit() is None:
        return False
    try:
        p = subprocess.run([sys.executable, "-m", "pwread.mirage", str(photo), str(out)], capture_output=True, timeout=timeout)
    except (subprocess.SubprocessError, OSError):
        return False
    return p.returncode == 0 and out.is_file()


def describe(folder: Path, photo: Path) -> dict:
    from PIL import Image, ImageOps

    lib = ctypes.CDLL(str(folder / "libcactus.so"))
    text, num = ctypes.c_char_p, ctypes.c_int
    lib.cactus_load.argtypes, lib.cactus_load.restype = [text, ctypes.c_uint64], num
    lib.cactus_describe.argtypes, lib.cactus_describe.restype = [text, num, num, text, text, text, text, num], num
    lib.cactus_last_error.restype = text
    model = (folder / "mirage.cact").read_bytes()
    buf = ctypes.create_string_buffer(BUFFER)
    with Image.open(photo) as im:
        rgb = ImageOps.exif_transpose(im).convert("RGB")
    if lib.cactus_load(model, len(model)) < 0 or lib.cactus_describe(rgb.tobytes(), rgb.width, rgb.height, b"{}", None, None, buf, BUFFER) < 0:
        raise RuntimeError((lib.cactus_last_error() or b"").decode("utf-8", "replace"))
    return json.loads(buf.value.decode("utf-8"))


def main() -> int:
    os.nice(10)  # the computer is the user's first
    folder = kit()
    if folder is None or len(sys.argv) != 3:
        return 2
    try:
        got = describe(folder, Path(sys.argv[1]))
    except (OSError, RuntimeError, ValueError) as e:
        print(f"mirage: {type(e).__name__}", file=sys.stderr)
        return 1
    Path(sys.argv[2]).write_text(json.dumps(got))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
