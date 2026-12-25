"""Are two files the same picture? A photo that was sent again has another size and other bytes, but it
looks the same everywhere. No model: the pixels answer.

Two bills of one shop differ in a few letters only, so every small part must agree, not the average.
"""

from __future__ import annotations

import base64
import io

import numpy as np
from PIL import Image, ImageFilter, ImageOps

READABLE = (480, 1400)  # a narrower copy (upright, lying) of a larger picture lost its letters
SMALLEST = 0.3  # and so did an upright copy under this part of the larger width: a page or a camera's photo
MOST = 2600  # as wide as a scanned page; a camera's photo is wider, its letters too
CELL = 6
SHAPE = 0.015  # width to height may differ by this part
PART = 7.6  # the most that one small part may differ (0 to 255)
WHOLE = 5.0


def look(data: bytes) -> Image.Image:
    im = ImageOps.exif_transpose(Image.open(io.BytesIO(data)))
    if im.mode in ("RGBA", "LA", "P"):
        im = im.convert("RGBA")
        im = Image.alpha_composite(Image.new("RGBA", im.size, "white"), im)
    return im.convert("L")


def _greys(im: Image.Image, size: tuple[int, int]) -> np.ndarray:
    im = im.resize(size, Image.Resampling.LANCZOS) if im.size != size else im
    return np.asarray(im.filter(ImageFilter.GaussianBlur(1)), dtype=np.float32)


def alike(a: Image.Image, b: Image.Image) -> bool:
    """Compared as large as the smaller one is: made smaller, the small print of a wide page is gone."""
    ta, tb = a.height / a.width, b.height / b.width
    if abs(ta - tb) > SHAPE * max(ta, tb):
        return False
    small = a if a.width <= b.width else b
    w = min(small.width, MOST)
    size = (w, max(CELL, round(small.height * w / small.width)))
    # A tall page from a chat app, or a computer's screen made much smaller: other letters look the same.
    large = max(a.width, b.width)
    lying = small.width > small.height
    least = READABLE[1] if lying else max(READABLE[0], SMALLEST * large)
    if w < CELL or (small.width < least and small.width < 0.75 * large):
        return False
    x, y = _greys(a, size), _greys(b, size)
    # One of the two may be a little lighter as a whole.
    d = np.abs((x - x.mean()) - (y - y.mean()))
    h, w = d.shape[0] // CELL * CELL, w // CELL * CELL
    parts = d[:h, :w].reshape(h // CELL, CELL, w // CELL, CELL).mean(axis=(1, 3))
    return float(d.mean()) <= WHOLE and float(parts.max()) <= PART


def run(req: dict) -> dict:
    """`a`: the photos of one bill, `b`: the other photo."""
    pic = lambda s: look(base64.b64decode(s, validate=True))  # noqa: E731
    b = pic(req["b"])
    return {"same": any(alike(pic(a), b) for a in list(req["a"])[:12])}
