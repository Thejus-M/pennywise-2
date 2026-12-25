"""The film's poster on a photo of a movie ticket: a portrait picture (about 2:3), full of colour,
alone on a plain card. Pixels only, no model. Most booking screens have none: then nothing is found.
"""

from __future__ import annotations

import cv2
import numpy as np

WORK = 900  # px wide while searching
WIDE = 600  # px wide at most when kept


def _bins(rgb: np.ndarray, step: int) -> np.ndarray:
    n = 256 // step
    e = (rgb // step).reshape(-1, 3).astype(np.int32)
    return np.bincount(e @ np.array([n * n, n, 1]), minlength=n**3)


def _trim(p: np.ndarray, card: np.ndarray) -> tuple[int, int, int, int]:
    """Without the soft shadow at the sides and a one-colour button under the picture: x0, y0, x1, y1."""
    h, w = p.shape[:2]
    light = np.abs(p.astype(np.int16) - card).max(2) < 60
    x0, x1, y0, y1 = 0, w, 0, h
    while x0 < w // 6 and light[:, x0].mean() > 0.6:
        x0 += 1
    while x1 > w - w // 6 and light[:, x1 - 1].mean() > 0.6:
        x1 -= 1
    while y1 > h - h // 6 and light[y1 - 1, x0:x1].mean() > 0.6:
        y1 -= 1
    while y0 < h // 6 and light[y0, x0:x1].mean() > 0.6:
        y0 += 1
    # The button: rows from the bottom that are mostly one strong colour.
    edge = p[max(y1 - max(3, h // 25), 0) : y1, x0 + (x1 - x0) // 4 : x1 - (x1 - x0) // 4]
    tone = np.median(edge.reshape(-1, 3), axis=0)
    if tone.max() - tone.min() > 90:
        flat = (np.abs(p[:, x0:x1].astype(np.int16) - tone).max(2) < 40).mean(1) > 0.5
        rows = np.flatnonzero(~flat[:y1])
        # Letters on the button break a row or two: the last row of the picture has ten such rows above it.
        cut = next((int(r) + 1 for r in rows[::-1] if r >= 10 and not flat[r - 10 : r].any()), y1)
        if 0.05 * h < y1 - cut < 0.25 * h:
            y1 = cut
    return x0, y0, x1, y1


def find(img: np.ndarray) -> tuple[int, int, int, int] | None:
    """x, y, width, height of the poster in `img` (BGR), or None."""
    k = min(1.0, WORK / max(img.shape[1], 1))
    g = cv2.resize(img, None, fx=k, fy=k, interpolation=cv2.INTER_AREA) if k < 1 else img
    h, w = g.shape[:2]
    lab = cv2.cvtColor(g, cv2.COLOR_BGR2LAB).astype(np.int16)
    counts, best = _bins(lab, 8), None
    # The card is one of the commonest plain colours.
    for v in np.argsort(-counts)[:4]:
        if counts[v] < 0.06 * h * w:
            continue
        c = np.array([v // 1024, v // 32 % 32, v % 32]) * 8 + 4
        m = (np.abs(lab - c).max(2) > 14).astype(np.uint8)
        m = cv2.morphologyEx(m, cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8))
        m = cv2.morphologyEx(m, cv2.MORPH_OPEN, np.ones((9, 9), np.uint8))
        n, _, stats, _ = cv2.connectedComponentsWithStats(m, connectivity=4)
        for x, y, pw, ph, area in stats[1:n]:
            if not (0.10 * w <= pw <= 0.75 * w and 0.58 <= pw / ph <= 0.80 and area >= 0.90 * pw * ph):
                continue
            p = g[y : y + ph, x : x + pw]
            # Many colours: not a QR code, a button or a block of text.
            if np.count_nonzero(_bins(p, 32)) < 40 or p.reshape(-1, 3).std(0).mean() < 25:
                continue
            if best is None or pw * ph > best[2] * best[3]:
                card = cv2.cvtColor(np.uint8([[c]]), cv2.COLOR_LAB2BGR)[0, 0].astype(np.int16)
                best = (int(x), int(y), int(pw), int(ph), card)
    if best is None:
        return None
    x, y, pw, ph = (int(round(v / k)) for v in best[:4])
    x0, y0, x1, y1 = _trim(img[y : y + ph, x : x + pw], best[4])
    return x + x0, y + y0, x1 - x0, y1 - y0


def cut(photo: bytes) -> dict | None:
    """The poster of a photo's bytes: {"crop": {x, y, w, h}, "png": bytes}, or None."""
    img = cv2.imdecode(np.frombuffer(photo, np.uint8), cv2.IMREAD_COLOR)
    box = None if img is None else find(img)
    if box is None:
        return None
    x, y, w, h = box
    art = img[y : y + h, x : x + w]
    if w > WIDE:  # a camera photo: the ticket shows it small
        art = cv2.resize(art, (WIDE, max(1, round(h * WIDE / w))), interpolation=cv2.INTER_AREA)
    ok, png = cv2.imencode(".png", art)
    return {"crop": {"x": x, "y": y, "w": w, "h": h}, "png": png.tobytes()} if ok else None
