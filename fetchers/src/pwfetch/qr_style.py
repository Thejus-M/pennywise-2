"""The login QR redrawn in the widget's look (ported from the old HDFC and
ICICI fetchers' `_render_qr` / `qr.render`, shown by the widget's QrCard).

The bank's own code is decoded (zbarimg, from stdin), encoded again at error
correction H (qrencode, from stdin) and drawn as light rounded modules on the
dark #0B1628 tile, the three finder rings in the bank's colours and the
bank's mark on a dark plate in the centre (safe at level H, which survives
about a third of the code being covered). Nothing touches the disk, and the
payload is never printed. When a tool is missing or the code cannot be read,
`restyle` returns None and the bank's own image is shown instead.
"""
from __future__ import annotations

import io
import subprocess

try:
    from PIL import Image, ImageDraw, ImageOps
except ImportError:  # pragma: no cover - a dependency of the fetchers
    Image = ImageDraw = ImageOps = None

DARK = (11, 22, 40)      # the tile and the centre plate
PALE = (214, 230, 247)   # the modules
# bank -> (outer ring, inner dot)
RINGS = {
    "hdfc": ((237, 35, 42), (237, 35, 42)),
    "icici": ((190, 42, 42), (239, 127, 26)),
}
OUTPUT_PX = 680
SUPERSAMPLE = 4
QUIET = 3
ICON = 0.19


def decode(png: bytes) -> str:
    try:
        r = subprocess.run(["zbarimg", "--quiet", "--raw", "-"], input=png, capture_output=True, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return ""
    return r.stdout.decode("utf-8", "replace").strip() if r.returncode == 0 else ""


def matrix(payload: str) -> list[list[bool]]:
    r = subprocess.run(["qrencode", "-t", "PNG", "-s", "1", "-m", "0", "-l", "H", "-o", "-"],
                       input=payload.encode(), capture_output=True, check=True, timeout=10)
    img = Image.open(io.BytesIO(r.stdout)).convert("RGBA").convert("L")
    if img.width != img.height:
        raise RuntimeError("qrencode returned a non-square matrix")
    px = img.load()
    return [[px[c, r_] < 128 for c in range(img.width)] for r_ in range(img.height)]


def _hdfc_icon(d, cx: int, cy: int, s: int) -> None:
    """Four red L-brackets round a blue square."""
    red, blue = (237, 35, 42), (0, 76, 143)
    a, t = int(0.45 * s), int(0.155 * s)
    x0, y0 = cx - s // 2, cy - s // 2
    for right in (False, True):
        for bottom in (False, True):
            X = x0 + s - a if right else x0
            Y = y0 + s - t if bottom else y0
            d.rectangle((X, Y, X + a - 1, Y + t - 1), fill=red)
            X = x0 + s - t if right else x0
            Y = y0 + s - a if bottom else y0
            d.rectangle((X, Y, X + t - 1, Y + a - 1), fill=red)
    b = int(0.367 * s)
    d.rectangle((cx - b // 2, cy - b // 2, cx + b // 2, cy + b // 2), fill=blue)


def _icici_icon(d, cx: int, cy: int, s: int) -> None:
    """A red-and-orange disc with a white "i"."""
    red, orange = RINGS["icici"]
    r = int(0.47 * s)
    d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=orange)
    d.pieslice((cx - r, cy - r, cx + r, cy + r), start=-78, end=42, fill=red)
    dr = int(0.11 * s)
    dx, dy = cx + int(0.03 * s), cy - int(0.26 * s)
    d.ellipse((dx - dr, dy - dr, dx + dr, dy + dr), fill=PALE)
    w = int(0.20 * s)
    x0, y0 = cx - w // 2 + int(0.01 * s), dy + int(0.14 * s)
    d.rounded_rectangle((x0, y0, x0 + w, cy + int(0.36 * s)), radius=w // 2, fill=PALE)


def render(payload: str, bank: str) -> bytes:
    m_ = matrix(payload)
    n = len(m_)
    total = n + 2 * QUIET
    m_final = max(1, round(OUTPUT_PX / total))
    m = m_final * SUPERSAMPLE
    side, off = total * m, QUIET * m
    outer, inner = RINGS.get(bank, (PALE, PALE))
    canvas = Image.new("RGB", (side, side), DARK)
    d = ImageDraw.Draw(canvas)
    finders = [(0, 0), (0, n - 7), (n - 7, 0)]

    def in_finder(r: int, c: int) -> bool:
        return any(fr <= r < fr + 7 and fc <= c < fc + 7 for fr, fc in finders)

    for r in range(n):
        for c in range(n):
            if m_[r][c] and not in_finder(r, c):
                x, y = off + c * m, off + r * m
                d.rounded_rectangle((x, y, x + m - 1, y + m - 1), radius=int(0.3 * m), fill=PALE)
    for fr, fc in finders:
        x, y = off + fc * m, off + fr * m
        d.rounded_rectangle((x, y, x + 7 * m - 1, y + 7 * m - 1), radius=int(1.6 * m), fill=outer)
        d.rounded_rectangle((x + m, y + m, x + 6 * m - 1, y + 6 * m - 1), radius=int(1.0 * m), fill=DARK)
        d.rounded_rectangle((x + 2 * m, y + 2 * m, x + 5 * m - 1, y + 5 * m - 1), radius=int(0.7 * m), fill=inner)
    s = int(ICON * n * m)
    cx = cy = side // 2
    d.rounded_rectangle((cx - s // 2 - m, cy - s // 2 - m, cx + s // 2 + m, cy + s // 2 + m),
                        radius=int(0.2 * s), fill=DARK)
    if bank == "hdfc":
        _hdfc_icon(d, cx, cy, s)
    elif bank == "icici":
        _icici_icon(d, cx, cy, s)
    out = io.BytesIO()
    canvas.resize((total * m_final, total * m_final), Image.BOX).save(out, format="PNG")
    return out.getvalue()


def restyle(png: bytes, bank: str) -> tuple[str, bytes] | None:
    """(payload, redrawn PNG), or None when the code cannot be redrawn."""
    if Image is None:
        return None
    payload = decode(png)
    if not payload:
        return None
    try:
        out = render(payload, bank)
    except (OSError, subprocess.SubprocessError, RuntimeError):
        return None
    # Only a redrawn code that reads back the same is shown (a small code can
    # lose too much under the centre mark).
    return (payload, out) if decode(_inverted(out)) == payload else None


def _inverted(png: bytes) -> bytes:
    """The redrawn code as dark on light: zbarimg reads only that way round
    (phone scanners read both)."""
    buf = io.BytesIO()
    ImageOps.invert(Image.open(io.BytesIO(png)).convert("L")).save(buf, format="PNG")
    return buf.getvalue()
