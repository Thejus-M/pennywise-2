"""Axis credit card payments from pictures of the card page.

    uv run python -m pwread.axiscard <folder of PNGs>     one JSON object on stdout

The owner scrolls the page in their own browser while tools/import/card_capture.py
takes pictures of it, so each payment is usually on several pictures, at any
height, and some are cut at the edge. A row is found by its day box (a grey
square on the white panel). Each field is read alone, the amount without its
rupee sign (tesseract reads the sign as a digit) and at two sizes that must
agree. What is not certain is left out: the caller compares the count with the
one the page itself shows, so a left-out row is never silently lost.
"""
from __future__ import annotations

import hashlib
import json
import re
import subprocess
import sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from dataclasses import asdict, dataclass
from functools import lru_cache
from pathlib import Path

import cv2
import numpy as np

MONTHS = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"]
_COUNT = re.compile(r"All\s+Transactions\s*\((\d{1,4})\)", re.I)
_LAST4 = re.compile(r"(?:easy|card|[•e*+.xX]{2,}|\s[e•+]+)\s*[•e*+#]*\s*(\d{4})\b", re.I)
_FULL_DATE = re.compile(r"\b(\d{1,2})(?:st|nd|rd|th)?\s+([A-Za-z]{3,9})\.?,?\s+(20\d\d|'\d\d)\b")
_MONTH_YEAR = re.compile(r"\b([A-Za-z]{3,9})\.?,?\s+(20\d\d)\b")


@dataclass(frozen=True)
class Row:
    day: int
    month: int
    text: str
    ref: str          # "" when the page shows none
    amount_minor: int  # below 0: spent
    pending: bool     # "IN PROCESS": Axis changes it when it settles


# ------------------------------------------------------------------ tesseract

@lru_cache(maxsize=4096)
def _ocr(png: bytes, psm: int, allowed: str) -> str:
    cmd = ["tesseract", "-", "-", "--psm", str(psm), "-l", "eng"]
    if allowed:
        cmd += ["-c", f"tessedit_char_whitelist={allowed}"]
    r = subprocess.run(cmd, input=png, capture_output=True, timeout=60, env=_env())
    return r.stdout.decode("utf-8", "replace").strip()


@lru_cache(maxsize=1)
def _env() -> dict:
    import os
    return {**os.environ, "OMP_THREAD_LIMIT": "1"}


def ocr(gray: np.ndarray, height: int, psm: int = 7, allowed: str = "") -> str:
    """The text of a crop, drawn `height` pixels high with a white border."""
    if not gray.size:
        return ""
    k = height / gray.shape[0]
    big = cv2.resize(gray, None, fx=k, fy=k, interpolation=cv2.INTER_CUBIC)
    big = cv2.copyMakeBorder(big, 20, 20, 20, 20, cv2.BORDER_CONSTANT, value=255)
    return _ocr(cv2.imencode(".png", big)[1].tobytes(), psm, allowed)


def twice(gray: np.ndarray, allowed: str) -> str:
    """Read at two sizes; "" unless both agree."""
    a, b = ocr(gray, 48, 7, allowed), ocr(gray, 72, 7, allowed)
    a, b = re.sub(r"\s", "", a), re.sub(r"\s", "", b)
    return a if a == b else ""


# ------------------------------------------------------------------ geometry

def day_boxes(image: np.ndarray) -> list[tuple[int, int, int]]:
    """(x, y, side) of each whole day box, top to bottom."""
    low, high = image.min(axis=2), image.max(axis=2)
    mask = ((low >= 244) & (high <= 252) & (high - low <= 2)).astype(np.uint8)
    n, _, stats, _ = cv2.connectedComponentsWithStats(mask, connectivity=4)
    out = []
    for i in range(1, n):
        x, y, w, h, area = (int(v) for v in stats[i])
        if 30 <= w <= 220 and abs(w - h) <= max(2, w * 0.05) and area >= 0.55 * w * h:
            out.append((x, y, (w + h) // 2))
    if not out:
        return []
    # The day boxes of one page share their left edge and size.
    (left, side), _ = Counter((b[0], b[2]) for b in out).most_common(1)[0]
    return sorted((b for b in out if abs(b[0] - left) <= 2 and abs(b[2] - side) <= 2), key=lambda b: b[1])


def runs(ink: np.ndarray, gap: int) -> list[tuple[int, int]]:
    """[start, end) of the stretches of True, joined over gaps of at most `gap`."""
    out: list[list[int]] = []
    for i in np.flatnonzero(ink):
        if out and i - out[-1][1] <= gap:
            out[-1][1] = int(i) + 1
        else:
            out.append([int(i), int(i) + 1])
    return [(a, b) for a, b in out]


def trim(gray: np.ndarray) -> np.ndarray:
    ink = gray < 200
    if not ink.any():
        return gray[:0]
    ys, xs = np.flatnonzero(ink.any(axis=1)), np.flatnonzero(ink.any(axis=0))
    return gray[ys[0]:ys[-1] + 1, xs[0]:xs[-1] + 1]


def hue(patch: np.ndarray) -> str:
    """"out" (red), "in" (green) or "" from the coloured pixels of a BGR patch."""
    b, g, r = (patch[..., i].astype(int) for i in range(3))
    red = int(((r - g > 60) & (r - b > 60)).sum())
    green = int(((g - r > 25) & (g - b > -15)).sum())
    if max(red, green) < 8 or min(red, green) * 4 > max(red, green):
        return ""
    return "out" if red > green else "in"


# ------------------------------------------------------------------ one row

def read_row(image: np.ndarray, x: int, y: int, side: int) -> Row | None:
    u = side / 71  # 71 px at the size the page was first seen
    gray = cv2.cvtColor(image, cv2.COLOR_BGR2GRAY)

    box = gray[y + int(4 * u):y + side - int(4 * u), x + int(4 * u):x + side - int(4 * u)]
    lines = [r for r in runs((box < 200).any(axis=1), max(1, int(2 * u))) if r[1] - r[0] >= 6 * u]
    if len(lines) != 2:
        return None
    day, month = (trim(box[a:b]) for a, b in lines)
    d, m = twice(day, "0123456789"), twice(month, "ABCDEFGJLMNOPRSTUVY").upper()
    if not re.fullmatch(r"\d{1,2}", d) or not 1 <= int(d) <= 31 or m not in MONTHS:
        return None

    # The white panel right of the box, up to its own edge.
    strip = gray[y:y + side, x + side + int(4 * u):]
    edge = np.flatnonzero((strip < 252).mean(axis=0) > 0.97)
    if edge.size:
        strip = strip[:, :edge[0]]
    colour = image[y:y + side, x + side + int(4 * u):][:, :strip.shape[1]]
    ink = strip < 200
    if not ink.any():
        return None
    # Two lines on the right: amount and arrow, then a label (IN PROCESS, CONVERT TO EMI).
    right = strip.shape[1]
    right_part = ink[:, int(right * 0.7):]
    bands = runs(right_part.any(axis=1), max(1, int(2 * u)))
    bands = [b for b in bands if b[1] - b[0] >= 8 * u]
    if not bands:
        return None
    top, bottom = bands[0]
    cols = runs(ink[top:bottom].any(axis=0), int(9 * u))  # words
    if len(cols) < 2:
        return None
    arrow, money = cols[-1], cols[-2]
    way = hue(colour[top:bottom, arrow[0]:arrow[1]])
    if not way or arrow[1] - arrow[0] > 30 * u:
        return None

    amount = read_amount(strip[top:bottom, money[0]:money[1]], u)
    if amount is None:
        return None
    # The text left of the money: the shop, then "REF# 123".
    left = strip[:, :max(0, money[0] - int(6 * u))]
    words = runs((left < 200).any(axis=0), int(22 * u))
    ref, shop_end = "", left.shape[1]
    for a, b in words[1:][::-1]:
        got = re.fullmatch(r"REF\s*#?\s*(\d{5,20})", ocr(trim(left[:, a:b]), 60), re.I)
        if got:
            ref = read_ref(left[:, a:b], u) or ""
            if not ref:
                return None
            shop_end = a
            break
    shop_img = trim(left[:, :shop_end])
    if not shop_img.size:
        return None
    tall = shop_img.shape[0] > 34 * u
    text = " ".join(ocr(shop_img, 130 if tall else 60, 6 if tall else 7).split())
    if len(re.findall(r"[A-Za-z0-9]", text)) < 2:
        return None
    # Green shop text is money back: it must agree with the arrow.
    shop_way = hue(colour[:, :shop_end])
    if (shop_way == "in") != (way == "in"):
        return None
    label = ""
    if len(bands) > 1:
        a, b = bands[1]
        label = ocr(trim(strip[a:b, int(right * 0.7):]), 60)
    pending = bool(re.search(r"process", label, re.I))
    return Row(int(d), MONTHS.index(m) + 1, text, ref, amount if way == "in" else -amount, pending)


def read_amount(img: np.ndarray, u: float) -> int | None:
    """Paise. The rupee sign is cut off, and the digits read must be as many
    as the signs drawn (two digits can touch, so a wide sign counts as two)."""
    signs = runs((img < 190).any(axis=0), 0)
    if len(signs) < 3:
        return None
    first = signs[0]
    if first[1] - first[0] > 18 * u:  # the sign touches the first digit
        signs[0:1] = [(first[0], first[0] + int(13 * u)), (first[0] + int(13 * u), first[1])]
    number = signs[1:]
    drawn = sum(max(1, round((b - a) / (14.5 * u))) for a, b in number)
    crop = trim(img[:, number[0][0]:])
    texts = [re.sub(r"\s", "", ocr(crop, h, 7, "0123456789.,")) for h in (48, 72)]
    # A dot and a comma look alike at this size: their place decides.
    if not all(re.fullmatch(r"\d{1,3}(?:[.,]\d{2,3})*[.,]\d{2}", t) and len(t) == drawn for t in texts):
        return None
    a, b = (re.sub(r"\D", "", t) for t in texts)
    return int(a) or None if a == b else None


def read_ref(img: np.ndarray, u: float) -> str | None:
    """The digits after "REF#", read alone."""
    words = runs((img < 200).any(axis=0), max(2, int(5 * u)))
    if len(words) < 2:
        return None
    got = twice(trim(img[:, words[-1][0]:words[-1][1]]), "0123456789")
    return got if re.fullmatch(r"\d{5,20}", got) else None


# ------------------------------------------------------------------ a folder

def join(pictures: list[list[Row]]) -> tuple[list[Row], list[str]]:
    """Each payment once. Equal rows in one picture are different payments;
    the same row in two pictures is one. Also the refs read in two ways."""
    best: Counter = Counter()
    seen: Counter = Counter()
    for rows in pictures:
        here = Counter((r.ref, r.day, r.month, r.amount_minor, r.pending) if r.ref
                       else ("", r.day, r.month, r.amount_minor, r.text, r.pending) for r in rows)
        for k, n in here.items():
            best[k] = max(best[k], n)
            seen[k] += 1
    by_key: dict = {}
    for rows in pictures:
        for r in rows:
            k = ((r.ref, r.day, r.month, r.amount_minor, r.pending) if r.ref
                 else ("", r.day, r.month, r.amount_minor, r.text, r.pending))
            by_key.setdefault(k, Counter())[r] += 1
    refs = Counter(k[0] for k in best if k[0])
    unsure = sorted(r for r, n in refs.items() if n > 1)
    out = []
    for k, n in best.items():
        # The shop's name as most pictures show it.
        out += [by_key[k].most_common(1)[0][0]] * n
    return out, unsure


def outstanding_of(image: np.ndarray) -> str:
    """The rounded "5.31K" under "Total Outstanding", without its ₹; "" if none."""
    r = subprocess.run(["tesseract", "-", "-", "--psm", "11", "-l", "eng", "tsv"],
                       input=cv2.imencode(".png", image)[1].tobytes(), capture_output=True, timeout=60, env=_env())
    words = [ln.split("\t") for ln in r.stdout.decode("utf-8", "replace").splitlines()[1:]]
    for w in words:
        if len(w) < 12 or not re.search(r"outstanding", w[11], re.I):
            continue
        x, y, h = int(w[6]), int(w[7]), int(w[9])
        area = image[y + int(h * 1.5):y + h * 5, max(0, x - h * 5):x + int(w[8])]
        gray = 255 - cv2.cvtColor(area, cv2.COLOR_BGR2GRAY) if area.size else None  # white on black
        if gray is None or gray.mean() < 150:
            continue
        for a, b in runs((gray < 110).any(axis=1), 1):
            if not 0.8 * h <= b - a <= 3 * h:
                continue
            line = gray[a:b]
            words_x = runs((line < 110).any(axis=0), max(3, (b - a) // 2))
            if not words_x:
                continue
            word = line[:, words_x[0][0]:words_x[0][1]]
            signs = runs((word < 110).any(axis=0), 0)
            if len(signs) < 3:
                continue
            got = twice(trim(word[:, signs[1][0]:]), "0123456789.,KL")
            if re.fullmatch(r"[\d,]+(\.\d+)?[KL]?", got):
                return got
    return ""


def headings(text: str) -> dict:
    """What the page says about itself, from its whole text."""
    out: dict = {"counts": [int(m.group(1)) for m in _COUNT.finditer(text)],
                 "unbilled": bool(re.search(r"made after your current bill", text, re.I)), "dates": []}
    for m in _FULL_DATE.finditer(text):
        mon = m.group(2)[:3].upper()
        if mon in MONTHS and 1 <= int(m.group(1)) <= 31:
            year = int(m.group(3).replace("'", "20"))
            out["dates"].append([year, MONTHS.index(mon) + 1, int(m.group(1))])
    for m in _MONTH_YEAR.finditer(text):
        mon = m.group(1)[:3].upper()
        if mon in MONTHS:
            out["dates"].append([int(m.group(2)), MONTHS.index(mon) + 1, 0])
    out["last4"] = [m.group(1) for ln in text.splitlines() for m in _LAST4.finditer(ln)
                    if not re.search(r"ref|₹|\.\d\d\b", ln, re.I)]
    return out


def read_picture(path: Path) -> dict:
    image = cv2.imread(str(path))
    if image is None:
        return {"rows": [], "boxes": 0, "head": headings(""), "outstanding": ""}
    boxes = day_boxes(image)
    rows = [r for b in boxes if (r := read_row(image, *b))]
    head = headings(_ocr(cv2.imencode(".png", image)[1].tobytes(), 6, ""))
    return {"rows": rows, "boxes": len(boxes), "head": head,
            "outstanding": "" if rows else outstanding_of(image)}


def most(values: list):
    return Counter(values).most_common(1)[0][0] if values else None


def read_folder(folder: Path) -> dict:
    files, seen = [], set()
    for f in sorted(folder.glob("*.png")):
        digest = hashlib.sha256(f.read_bytes()).hexdigest()
        if digest not in seen:
            seen.add(digest)
            files.append(f)
    with ThreadPoolExecutor() as pool:
        got = list(pool.map(read_picture, files))
    rows, unsure = join([g["rows"] for g in got])
    listed = [g for g in got if g["rows"]]
    counts = [c for g in got for c in g["head"]["counts"]]
    return {
        "pictures": len(files),
        "rows": [asdict(r) for r in rows],
        "unsure": unsure,
        "count": most(counts),
        "counts": sorted(set(counts)),
        "unbilled": any(g["head"]["unbilled"] for g in got),
        # Dates printed on the pictures that show the payments or their count.
        "dates": sorted({tuple(d) for g in got if g["rows"] or g["head"]["counts"] for d in g["head"]["dates"]}),
        "last4": most([x for g in got for x in g["head"]["last4"]]),
        "outstanding": most([g["outstanding"] for g in got if g["outstanding"]]) or "",
        "boxes": max((g["boxes"] for g in got), default=0),
        "listed": len(listed),
    }


def main() -> None:
    if len(sys.argv) != 2 or not Path(sys.argv[1]).is_dir():
        raise SystemExit("usage: python -m pwread.axiscard <folder of PNGs>")
    print(json.dumps(read_folder(Path(sys.argv[1])), ensure_ascii=False))


if __name__ == "__main__":
    main()
