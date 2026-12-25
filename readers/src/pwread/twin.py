"""Are two files the same picture? A photo that was sent again has another size and other bytes, but it
looks the same everywhere. No model: the pixels answer.

Two bills of one shop differ in a few letters only, so every small part must agree, not the average.
"""

from __future__ import annotations

import base64
import io

import numpy as np
from PIL import Image, ImageFilter, ImageOps

WIDTH = 720  # one letter of a phone screen is still some points wide
CELL = 6
SHAPE = 0.015  # width to height may differ by this part
PART = 11.0  # the most that one small part may differ (0 to 255)
WHOLE = 5.0


def look(data: bytes) -> np.ndarray:
    im = ImageOps.exif_transpose(Image.open(io.BytesIO(data)))
    if im.mode in ("RGBA", "LA", "P"):
        im = im.convert("RGBA")
        im = Image.alpha_composite(Image.new("RGBA", im.size, "white"), im)
    im = im.convert("L")
    im = im.resize((WIDTH, max(CELL, round(im.height * WIDTH / im.width))), Image.Resampling.LANCZOS)
    return np.asarray(im.filter(ImageFilter.GaussianBlur(1)), dtype=np.float32)


def alike(a: np.ndarray, b: np.ndarray) -> bool:
    ha, hb = a.shape[0], b.shape[0]
    if abs(ha - hb) > SHAPE * max(ha, hb):
        return False
    if ha != hb:
        b = np.asarray(Image.fromarray(b).resize((WIDTH, ha), Image.Resampling.BILINEAR))
    # One of the two may be a little lighter as a whole.
    d = np.abs((a - a.mean()) - (b - b.mean()))
    h, w = d.shape[0] // CELL * CELL, WIDTH // CELL * CELL
    parts = d[:h, :w].reshape(h // CELL, CELL, w // CELL, CELL).mean(axis=(1, 3))
    return float(d.mean()) <= WHOLE and float(parts.max()) <= PART


def run(req: dict) -> dict:
    """`a`: the photos of one bill, `b`: the other photo."""
    pic = lambda s: look(base64.b64decode(s, validate=True))  # noqa: E731
    b = pic(req["b"])
    return {"same": any(alike(pic(a), b) for a in list(req["a"])[:12])}
