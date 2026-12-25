"""A very small look of a photo, to find the pictures that may be the same (`twin` then compares
those two in full). No model, and no word of the photo can be read from it.
"""
from __future__ import annotations

import base64
import io

from PIL import Image, ImageOps

SIZE = (16, 24)


def look(data: bytes) -> str:
    """"<height for a width of 1000>:<384 greys as hex>"."""
    im = Image.open(io.BytesIO(data))
    im.draft("L", (400, 600))  # a JPEG opens faster when it may open small
    im = ImageOps.exif_transpose(im)
    if im.mode in ("RGBA", "LA", "P"):
        im = im.convert("RGBA")
        im = Image.alpha_composite(Image.new("RGBA", im.size, "white"), im)
    tall = round(im.height * 1000 / im.width)
    return f"{tall}:{im.convert('L').resize(SIZE, Image.Resampling.BOX).tobytes().hex()}"


def run(req: dict) -> dict:
    """One look for each of `photos`; "" for one that does not open."""
    out = []
    for p in req["photos"]:
        try:
            out.append(look(base64.b64decode(p, validate=True)))
        except Exception:  # noqa: BLE001 - a broken picture has no copy
            out.append("")
    return {"looks": out}
