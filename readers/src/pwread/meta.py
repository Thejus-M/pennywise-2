"""What the photo file itself knows: when it was taken, by what, how big.

None of this is printed on the bill, which is the point: a bill that prints
"05/11/26" next to a photo taken on 2026-11-05 settles which of DD/MM and
MM/DD was meant, and a smudged year is read off the camera instead. It also
goes into the receipt window's info panel.

GPS is deliberately never read: a shop bill's location is nobody's business
but the person who took the photo, and nothing here needs it.
"""
from __future__ import annotations

from datetime import datetime
from pathlib import Path

from PIL import Image

EXIF_IFD = 0x8769          # the sub-directory that holds DateTimeOriginal
_TAKEN_TAGS = (36867, 36868)   # DateTimeOriginal, DateTimeDigitized
_DATETIME_TAG = 306
_MAKE, _MODEL, _SOFTWARE, _ORIENTATION = 271, 272, 305, 274


def _iso_from_exif(value) -> str | None:
    """'2026:06:25 22:39:08' -> '2026-06-25 22:39:08'."""
    text = str(value or "").strip().strip("\x00")
    if len(text) < 10 or text[:4] == "0000":
        return None
    date = text[:10].replace(":", "-")
    return (date + text[10:]) if len(text) > 10 else date


def photo_metadata(path: str | Path) -> dict:
    """Everything readable, as a plain JSON-able dict; keys with nothing to
    say are left out. Never raises: a photo that will not open still has a
    name, a size and a modification time."""
    path = Path(path)
    out: dict = {"file_name": path.name}
    try:
        stat = path.stat()
        out["size_bytes"] = stat.st_size
        out["modified"] = datetime.fromtimestamp(stat.st_mtime).isoformat(sep=" ", timespec="seconds")
    except OSError:
        pass
    try:
        with Image.open(path) as im:
            out["format"] = im.format
            out["width"], out["height"] = im.size
            exif = im.getexif()
            try:
                sub = exif.get_ifd(EXIF_IFD)
            except Exception:
                sub = {}
            taken = next((v for v in (sub.get(t) for t in _TAKEN_TAGS) if v), None) or exif.get(_DATETIME_TAG)
            iso = _iso_from_exif(taken)
            if iso:
                out["taken"] = iso
            camera = " ".join(str(x).strip() for x in (exif.get(_MAKE), exif.get(_MODEL)) if x)
            if camera:
                out["camera"] = camera
            if exif.get(_SOFTWARE):
                out["software"] = str(exif.get(_SOFTWARE)).strip()
            if exif.get(_ORIENTATION):
                out["orientation"] = int(exif.get(_ORIENTATION))
    except Exception:
        pass
    return {k: v for k, v in out.items() if v not in (None, "")}


EARLIEST_YEAR = 2015          # a camera clock older than this was never set


def _usable_stamp(value) -> datetime | None:
    """A metadata stamp the app may trust: parses, is not in the future and is
    not before 2015 (a reset camera clock reads 1970 or 2000)."""
    try:
        stamp = datetime.fromisoformat(str(value).strip()[:19])
    except ValueError:
        return None
    if stamp.year < EARLIEST_YEAR or stamp.date() > datetime.now().date():
        return None
    return stamp


def _creation_stamp(meta: dict) -> tuple[datetime | None, str]:
    for key in ("taken", "modified"):
        stamp = _usable_stamp(meta.get(key)) if meta.get(key) else None
        if stamp:
            return stamp, key
    return None, ""


def creation_date(meta: dict) -> tuple[str | None, str]:
    """The bill's date: when the photo was created. (YYYY-MM-DD, source) where
    source is "taken" (the camera's own date), "modified" (the file's date, for
    a photo with no camera date such as a screenshot) or "" when neither exists
    or is believable (future, or before 2015)."""
    stamp, source = _creation_stamp(meta)
    return (stamp.strftime("%Y-%m-%d"), source) if stamp else (None, "")


def creation_time(meta: dict) -> str | None:
    """The bill's time, HH:MM (24h), from the SAME stamp as the date. A stamp
    at exactly 00:00:00 carries no time (a date-only value), so it gives None."""
    stamp, _ = _creation_stamp(meta)
    if not stamp or (stamp.hour, stamp.minute, stamp.second) == (0, 0, 0):
        return None
    return stamp.strftime("%H:%M")


def meal_period(clock: str | None) -> str | None:
    """The meal a HH:MM (24h) time of day points to, for filing a food bill:
    "breakfast", "brunch", "lunch", "evening snack", "dinner" or "late night".
    None when there is no usable time."""
    try:
        hh, mm = str(clock).split(":")[:2]
        minutes = int(hh) * 60 + int(mm)
    except (ValueError, TypeError):
        return None
    if not 0 <= minutes < 24 * 60:
        return None
    if minutes < 5 * 60:
        return "late night"
    if minutes < 10 * 60 + 30:
        return "breakfast"
    if minutes < 11 * 60 + 30:
        return "brunch"
    if minutes < 15 * 60 + 30:
        return "lunch"
    if minutes < 18 * 60 + 30:
        return "evening snack"
    return "dinner"


def taken_date(meta: dict) -> str | None:
    """YYYY-MM-DD of the shot, for reconciling the bill's printed date."""
    taken = meta.get("taken")
    return taken[:10] if taken else None


def prompt_context(meta: dict | None) -> str:
    """The paragraph handed to the model, or '' when there is nothing to say."""
    if not meta:
        return ""
    return _photo_facts(meta) + seen_context(meta.get("seen"))


def seen_context(seen) -> str:
    """The items the user's phone read on this photo before, with the names the user split them by."""
    rows = []
    for s in seen or []:
        name = str(s.get("d") or "").replace("\n", " ").strip()[:80]
        try:
            amount = float(s.get("a"))
        except (TypeError, ValueError):
            continue
        if name:
            rows.append(f"- {name}: {amount:.2f}")
    if not rows:
        return ""
    return ("ITEMS THE PHONE READ BEFORE (a quick reading on the user's phone; the user split the bill by these names):\n"
            + "\n".join(rows[:80]) + "\n"
            "Read every item from the photo yourself: the photo decides the amounts and which items there are. "
            "When an item on the photo is one of these, write its description exactly as written in this list, "
            "so that the user's split stays on it. Never add an item that is not on the photo.\n\n")


def _photo_facts(meta: dict) -> str:
    facts = []
    if meta.get("taken"):
        facts.append(f"photo taken: {meta['taken']}")
    if meta.get("modified"):
        facts.append(f"file last modified: {meta['modified']}")
    if meta.get("camera"):
        facts.append(f"camera: {meta['camera']}")
    if meta.get("width") and meta.get("height"):
        facts.append(f"size: {meta['width']}x{meta['height']} px")
    if not facts:
        return ""
    day, _ = creation_date(meta)
    clock = creation_time(meta)
    bill = ""
    if day:
        bill = f"The bill's date is {day}" + (f" and its time is {clock}" if clock else "") + ". "
    return ("PHOTO METADATA (from the image file, not printed on the bill): " + "; ".join(facts) + ".\n"
            "The metadata date and time of the photo ARE the bill's date and time. " + bill +
            "Do not return them, and never use them to fill or correct your answer. Read the date and "
            "time PRINTED on the bill into \"printed_date\" and \"printed_time\" exactly as printed "
            "(null when none is printed).\n\n")
