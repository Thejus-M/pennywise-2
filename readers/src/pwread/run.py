"""Pennywise 2.0 entry point: one bill photo in (stdin JSON), its fields out (stdout JSONL).

The bill's text and amounts go to stdout only; nothing is logged or kept.
"""

from __future__ import annotations

import base64
import binascii
import dataclasses
import json
import os
import shutil
import sys
import tempfile
import threading
from pathlib import Path

METHOD = "H-vision-llm-gemma"
MAX_BYTES = 15 * 1024 * 1024
FIELDS = (
    "merchant", "date", "time", "gstin", "invoice_no", "total", "subtotal", "discount", "round_off",
    "tax_total", "items", "fees", "taxes", "platform", "order_id", "delivery_date", "payment_method", "printed_total",
    "saved", "category", "confidence", "warnings", "method", "kind", "kind_sure", "ticket", "fuel",
)


_LINE = threading.Lock()


def out(**m) -> None:
    line = json.dumps(m, ensure_ascii=False) + "\n"
    with _LINE:  # the watcher of a model that loads writes too (llm.watch_load)
        sys.stdout.write(line)
        sys.stdout.flush()


def chunk(text: str) -> None:
    """A piece of the model's reply, as it comes (the live view)."""
    if text:
        out(t="chunk", text=text)


def bill_json(parse) -> dict:
    d = dataclasses.asdict(parse)
    out = {k: d.get(k) for k in FIELDS}
    # Each item carries its category: the model's own pick for it, else the
    # bill's (marked "bill"), as the widget shows them.
    picks = {p.get("line"): p for p in getattr(parse, "item_categories", None) or d.get("item_categories") or [] if isinstance(p, dict)}
    bill = d.get("category") if isinstance(d.get("category"), dict) else None
    items = []
    for n, it in enumerate(out.get("items") or [], start=1):
        if not isinstance(it, dict):
            continue
        it = dict(it)
        p = picks.get(n)
        if p and p.get("category"):
            it["category"] = {"category": p["category"], "subcategory": p.get("subcategory") or "", "from": "item"}
        elif bill and bill.get("category"):
            it["category"] = {"category": bill["category"], "subcategory": bill.get("subcategory") or "", "from": "bill"}
        items.append(it)
    out["items"] = items
    return out


def printed_on(parse) -> str | None:
    """The day the bill itself says. A ticket says the day of the show, which is not the day it was paid."""
    return None if parse.kind == "movie" else parse.meta.get("printed_date")


def use_printed(parse) -> None:
    """No camera date, or a file's date only: take the date (and time) printed on the bill."""
    if parse.meta.get("printed_date") and (not parse.date or (parse.meta.get("date_source") == "modified" and parse.kind != "movie")):
        parse.date = parse.meta["printed_date"]
        # A file's time belongs to the file's day.
        parse.time = parse.meta.get("printed_time") or (None if parse.meta.get("date_source") == "modified" else parse.time)
        parse.warnings = [w for w in parse.warnings if not w.startswith("no date")]


def take_turn() -> None:
    """The photo is ready for the model: the server says when it is free, and which jobs there were ours."""
    from . import home_llm

    places, busy = home_llm.places()
    out(t="ready", places=places, busy=busy)
    try:
        go = json.loads(sys.stdin.readline() or "{}")
        home_llm._ours.update(int(x) for x in go.get("ours") or [])
        home_llm.AT = int(go.get("at") or 0)
    except (ValueError, TypeError, AttributeError):
        pass


def set_categories(cats: list) -> None:
    from . import llm

    kinds: dict[str, tuple[str, list[str]]] = {}
    for c in cats if isinstance(cats, list) else []:
        if isinstance(c, dict) and c.get("name"):
            kinds[str(c["name"])] = (str(c.get("type") or "expense"), [str(x) for x in c.get("subcategories") or []])
    llm.CATEGORY_KINDS = kinds
    llm.CATEGORIES = {n: s for n, (_k, s) in kinds.items()}


def find_categories(req: dict) -> int:
    """`t: classify`: a category for the bill and its items, from their names only (no photo)."""
    from . import llm
    from .parse import bill_clock, classify
    from .validate import Parse

    items = [{"description": str(i or "")} for i in req.get("items") or []]
    set_categories(req.get("categories") or [])
    parse = Parse(merchant=req.get("merchant"), platform=req.get("platform"), items=items)
    out(t="progress", msg="Finding the categories")
    try:
        classify(parse, llm.DEFAULT_VISION_MODEL, on_chunk=chunk, clock=bill_clock(req.get("time")))
    except Exception as e:  # noqa: BLE001 - one bill must never crash the server's job
        out(t="error", msg=f"the categories could not be found ({type(e).__name__})")
        return 1
    d = bill_json(parse)
    if not d.get("category") and not any(i.get("category") for i in d["items"]):
        out(t="error", msg="the local model is not running" if not llm.any_model() else "the model found no category for this bill")
        return 1
    out(t="categories", category=d.get("category"), items=[i.get("category") for i in d["items"]])
    return 0


def main() -> int:
    from . import home_llm, llm

    home_llm.ON_TASK = lambda n: out(t="task", id=n)
    llm.ON_TIMING = lambda t: out(t="timing", **t)
    llm.ON_STATE = lambda s: out(t="state", **s)
    line = sys.stdin.readline()
    try:
        req = json.loads(line)
        if isinstance(req, dict):
            from . import tune

            tune.use(req.get("set"))
            if req.get("hold"):
                llm.TURN = take_turn
            if req.get("t") == "models":
                out(t="models", **tune.models())
                return 0
        if isinstance(req, dict) and req.get("t") == "guess":
            from . import guess

            guess.ON_TEXT = chunk
            return guess.run(req)
        if isinstance(req, dict) and req.get("t") == "classify":
            return find_categories(req)
        if isinstance(req, dict) and req.get("t") == "same":
            from .same import run as same

            return same(req)
        if isinstance(req, dict) and req.get("t") == "look":
            from .look import run as look

            out(t="look", **look(req))
            return 0
        if isinstance(req, dict) and req.get("t") == "turn":
            from .turn import run as turn

            try:
                out(t="turn", turn=turn(req))
            except Exception:  # noqa: BLE001 - a broken picture stays as it is
                out(t="turn", turn=0)
            return 0
        if isinstance(req, dict) and req.get("t") == "twin":
            from .twin import run as twin

            try:
                out(t="twin", **twin(req))
                return 0
            except Exception:  # noqa: BLE001 - a broken picture is no answer
                out(t="error", msg="the pictures could not be compared")
                return 2
        data = base64.b64decode(req["image_b64"], validate=True)
    except (ValueError, KeyError, TypeError, binascii.Error):
        out(t="error", msg="the request could not be read")
        return 2
    if not data or len(data) > MAX_BYTES:
        out(t="error", msg="the photo is empty or too large")
        return 2
    suffix = Path(str(req.get("name") or "bill.jpg")).suffix.lower()
    if suffix not in (".jpg", ".jpeg", ".png", ".webp"):
        suffix = ".jpg"
    set_categories(req.get("categories") or [])
    base = os.environ.get("XDG_RUNTIME_DIR") or None
    folder = tempfile.mkdtemp(prefix="pwread-", dir=base)
    try:
        os.chmod(folder, 0o700)
        path = Path(folder) / f"bill{suffix}"
        path.write_bytes(data)
        out(t="progress", msg="Reading the bill")
        from . import normalize
        from .meta import photo_metadata
        from .parse import read_photo

        if req.get("turn") in (0, 90, 180, 270):
            normalize.FORCED = req["turn"]
        # The temporary copy's file date is "now": only the camera's own date
        # counts. Without one, the date printed on the bill is used.
        meta = {k: v for k, v in photo_metadata(path).items() if k != "modified"}
        # The phone says when a picture was made that has no camera date (a screenshot).
        if req.get("taken"):
            # The date of a file (not of a picture's name) can be the day of a download: a weak word.
            meta.setdefault("modified" if req.get("weak") else "taken", str(req["taken"]))
        # The items the phone read before (names as the user split them): one item keeps one name.
        if isinstance(req.get("seen"), list):
            meta["seen"] = [s for s in req["seen"] if isinstance(s, dict)][:80]
        try:
            parse, seconds = read_photo(path, METHOD, on_chunk=chunk, meta=meta, kind=req.get("kind"))
        except Exception as e:  # noqa: BLE001 - one bill must never crash the server's job
            out(t="error", msg=f"the bill could not be read ({type(e).__name__})")
            return 1
        if isinstance(parse, dict):
            if parse.get("kind") in ("upi", "salary") and parse.get("date"):
                parse["printed_on"] = parse["date"]
            out(t="bill", turn=normalize.LAST, seconds=round(seconds, 1), **parse)
            return 0
        use_printed(parse)
        out(t="bill", turn=normalize.LAST, seconds=round(seconds, 1), printed_on=printed_on(parse), **bill_json(parse))
        return 0
    finally:
        shutil.rmtree(folder, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
