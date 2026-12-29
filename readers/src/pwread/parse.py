"""The methods: each one a recipe of (engine, rendering) pairs, all feeding
the same referee.

They exist so the bench can answer a question with measurements instead of
opinion — is a slow deep model worth its seconds on these bills, or does
cheap OCR plus arithmetic get there? Adding a method is adding one entry to
METHODS; nothing else changes.
"""
from __future__ import annotations

import json
import re
import time
from dataclasses import dataclass, field
from pathlib import Path

from PIL import Image

from . import fields as F
from . import apporder, llm
from .engines import run_engine, text_from_words
from .meta import creation_date, creation_time, photo_metadata
from .normalize import Page, prepare
from .validate import (TOLERANCE_PAISE, Parse, add_warnings, check_parts, parts_gap, referee,
                       score_confidence)

# method name -> [(engine, rendering), ...]
METHODS: dict[str, list[tuple[str, str]]] = {
    "A-tess6":      [("tess-psm6", "gray")],
    "B-tess4":      [("tess-psm4", "gray")],
    "C-tess6-bin":  [("tess-psm6", "sauvola"), ("tess-psm6", "otsu")],
    "D-easyocr":    [("easyocr", "gray")],
    "E-consensus":  [("tess-psm6", "gray"), ("tess-psm4", "gray"), ("tess-psm6", "sauvola"),
                     ("tess-psm6", "otsu"), ("tess-psm6", "flat"), ("easyocr", "gray")],
    # A friend's suggested stack used full PaddleOCR; this is the same
    # PP-OCRv4 model lineage without the heavy paddle framework or a GPU
    # dependency (rapidocr-onnxruntime). Measured here, not assumed —
    # a dedicated document/receipt OCR engine SHOULD beat general-purpose
    # tesseract/EasyOCR on this kind of layout, but "should" is a
    # hypothesis for bench to confirm or reject like every other method.
    "J-rapidocr":   [("rapidocr", "gray")],
    "K-consensus+rapid": [("tess-psm6", "gray"), ("tess-psm4", "gray"), ("tess-psm6", "sauvola"),
                          ("tess-psm6", "otsu"), ("tess-psm6", "flat"), ("easyocr", "gray"),
                          ("rapidocr", "gray")],
}

# The plan's Stage C bake-off: a local LLM, run through ollama on this
# machine only (see llm.py — the loopback address is not configurable).
# method name -> ("text" | "vision", ollama model name). A text method
# reconciles already-OCR'd text; a vision method reads the photo directly.
# Neither is a default: they earn a place in METHODS only if `bench` shows
# they are worth their seconds over E-consensus.
LLM_METHODS: dict[str, tuple[str, str]] = {
    "F-text-llm": ("text", llm.TEXT_MODEL),
    "G-vision-llm": ("vision", llm.VISION_MODEL),
    "G2-vision-llm-alt": ("vision", llm.VISION_MODEL_ALT),
    # The default reader. The name is historical (it was gemma3n:e2b); the
    # widget calls it by this name, so it stays. See llm.DEFAULT_VISION_MODEL.
    "H-vision-llm-gemma": ("vision", llm.DEFAULT_VISION_MODEL),
}
ALL_METHODS: list[str] = [*METHODS, *LLM_METHODS]


@dataclass
class Reading:
    """What one (engine, rendering) pair saw."""
    engine: str
    variant: str
    doc: F.Doc
    confidence: float = 0.0
    seconds: float = 0.0
    candidates: dict = field(default_factory=dict)
    items_by_layout: dict = field(default_factory=dict)


def exif_date(path: Path) -> str | None:  # kept for callers; src.meta.photo_metadata is the fuller reader
    """When the photo was taken — the fallback for bills that print no date,
    and the only date a cart screenshot has."""
    try:
        with Image.open(path) as im:
            taken = (im.getexif() or {}).get(36867) or (im.getexif() or {}).get(306)
    except Exception:
        return None
    if not taken:
        return None
    try:
        return str(taken)[:10].replace(":", "-")
    except Exception:
        return None


def reconcile_date(read_date: str | None, shot_date: str | None,
                   warnings: list[str]) -> str | None:
    """Settle the bill's printed date against the photo's timestamp.

    A real bill dated 05/11/2026 was read as 2025: a single digit, and a
    whole year wrong, which would hide the matching transaction completely.
    The photo's own timestamp is the cross-check. The day and month come
    from the bill (the photo may be taken later), the year from the camera
    when the two disagree but the day and month line up.
    """
    if not read_date:
        if shot_date:
            warnings.append("no date on the bill; using the photo's timestamp")
        return shot_date
    if not shot_date:
        return read_date
    if read_date == shot_date:
        return read_date
    if read_date[5:] == shot_date[5:] and read_date[:4] != shot_date[:4]:
        warnings.append(f"bill reads {read_date}, photo taken {shot_date}; "
                        "took the year from the photo")
        return shot_date
    # A real case this exists for: a bill read as 2023-07-10 (10 July) next
    # to a photo taken 2026-10-07 (7 October) - not just a wrong year, but
    # day and month swapped (DD/MM read as MM/DD, or the reverse). Without
    # this, the receipt lands three years in the past, where no ledger
    # fetch has ever reached, and the linker finds nothing to offer - not
    # because the bill has no matching transaction, but because its date
    # was never one the ledger could possibly cover.
    read_month, read_day = read_date[5:7], read_date[8:10]
    shot_month, shot_day = shot_date[5:7], shot_date[8:10]
    if read_month == shot_day and read_day == shot_month:
        warnings.append(f"bill reads {read_date}, photo taken {shot_date}; "
                        "day and month were swapped, year taken from the photo")
        return shot_date
    return read_date


def extract(doc: F.Doc) -> tuple[dict, dict]:
    """Candidate values per field, plus the item rows each layout found."""
    lines = doc.line_texts
    candidates = {
        "total": F.find_total(lines),
        "subtotal": F.find_labelled_value(lines, F.SUBTOTAL_LABELS),
        "discount": F.find_labelled_value(lines, F.DISCOUNT_LABELS),
        "round_off": F.find_labelled_value(lines, F.ROUNDOFF_LABELS),
        "tax_total": F.find_labelled_value(lines, F.TAX_LABELS),
        "cgst": F.find_labelled_value(lines, F.CGST_LABELS),
        "sgst": F.find_labelled_value(lines, F.SGST_LABELS),
        "igst": F.find_labelled_value(lines, F.IGST_LABELS),
        "cess": F.find_labelled_value(lines, F.CESS_LABELS),
    }
    items = {"single": F.items_single_line(lines), "two-line": F.items_two_line(lines)}
    return candidates, items


def read(page: Page, engine: str, variant: str) -> Reading:
    image = next((v.image for v in page.variants if v.name == variant), page.base)
    started = time.monotonic()
    words = run_engine(engine, image)
    seconds = time.monotonic() - started
    doc = F.Doc.build(words)
    confidence = (sum(w.conf for w in words) / len(words)) if words else 0.0
    candidates, items = extract(doc)
    return Reading(engine=engine, variant=variant, doc=doc, confidence=confidence,
                   seconds=seconds, candidates=candidates, items_by_layout=items)


# Lines whose amounts say nothing about how much was paid: the price before the
# discount, what was saved, the cash handed over and its change, points, and ids.
_NOT_PAID = re.compile(
    r"\b(?:m\.?r\.?p|sav(?:ed|ings?)|you save|tender(?:ed)?|cash (?:received|given|paid)|change|balance|"
    r"points?|limit|gstin?(?:in)?\s*(?:no|:)|fssai|cin|phone|mobile|mob|tel|(?:txn|transaction|order|invoice|bill|utr|rrn|ref)"
    r"\.?\s*(?:id|no|number)?\s*[:#])", re.I)


def _printed_amounts(text: str) -> frozenset[int]:
    """Every amount `text` prints with both decimals, in paise."""
    return frozenset(round(float(m.replace(",", "")) * 100) for m in re.findall(r"(?<![\d.,])\d[\d,]*\.\d{2}(?![\d.])", text))


def _anchor_in_text(text: str) -> float | None:
    """The largest amount printed in full (with a rupee mark or decimals) on a
    line of `text` that can be about the amount paid. It is the only defence
    against a scale error, which the bill's own arithmetic cannot see."""
    best = 0.0
    for match in F.MONEY_RE.finditer("\n".join(ln for ln in text.splitlines() if not _NOT_PAID.search(ln))):
        token = match.group(0)
        # A rupee sign misread as %/£/¥ with a decimal-less run of 4+ digits is
        # most likely a dropped decimal ("%1738" for 17.38): it must not
        # inflate the anchor and push the true total under the floor.
        if token[0] in "%£¥" and "." not in token and len(re.sub(r"\D", "", token)) >= 4:
            continue
        value = F.money_value(token)
        if value and value > best:
            best = value
    return best or None


def _printed_anchor(readings: list[Reading]) -> float | None:
    return _anchor_in_text("\n".join(r.doc.text for r in readings))


def _merge(readings: list[Reading]) -> dict:
    """Pool the candidate values, keeping each reading's own order.

    Order is the prior: a figure the first engine read confidently leads, and
    the referee only departs from it when the arithmetic says otherwise.
    """
    merged: dict[str, list[float]] = {}
    for reading in readings:
        for name, values in reading.candidates.items():
            bucket = merged.setdefault(name, [])
            for value in values:
                if value not in bucket:
                    bucket.append(value)
    return merged


def _merge_items(readings: list[Reading]) -> dict:
    """Every reading's item rows, kept apart by layout and by reading.

    The temptation is to keep whichever reading found the most rows, but row
    count is not the same as row *correctness*: a noisier rendering can split
    one printed line into two and out-count a clean reading that got every
    row right. So nothing is merged or picked here - every candidate row-set
    survives, and validate.referee() is the one place that judges them, the
    same way it already judges candidate totals: by which one actually sums
    to the bill's own figures.
    """
    out: dict[str, list[list[dict]]] = {}
    for reading in readings:
        for layout, rows in reading.items_by_layout.items():
            if rows:
                out.setdefault(layout, []).append(rows)
    return out


def parse_page(page: Page, method: str) -> tuple[Parse, float]:
    """Run one method over an already-prepared page."""
    specs = METHODS[method]
    readings = [read(page, engine, variant) for engine, variant in specs]
    readings = [r for r in readings if r.doc.words]
    if not readings:
        parse = Parse(method=method, warnings=["no text could be read from this photo"])
        return parse, sum(r.seconds for r in readings)

    best_text = max(readings, key=lambda r: len(r.doc.text))
    lines = best_text.doc.line_texts
    whole = "\n".join(r.doc.text for r in readings)

    parse = referee(_merge(readings), _merge_items(readings), anchor=_printed_anchor(readings))
    parse.method = method
    parse.rotation = page.rotation
    parse.raw_text = best_text.doc.text
    parse.merchant = F.find_merchant(lines)
    parse.date = F.find_date(lines)
    parse.time = F.find_time(best_text.doc.text)
    parse.gstin = F.find_gstin(whole)
    parse.invoice_no = F.find_invoice_no(lines)
    parse.payment_hint = F.find_payment_hint(whole)
    parse.is_cart = F.looks_like_cart(whole)
    if parse.total is not None and not any(w.startswith("no line was labelled") for w in parse.warnings):
        parse.printed_total = parse.total
    parse.confidence = score_confidence(parse, max(r.confidence for r in readings))
    add_warnings(parse)
    return parse, sum(r.seconds for r in readings)


def _num(value):
    return value if isinstance(value, (int, float)) and not isinstance(value, bool) else None


def _llm_candidates(data: dict) -> tuple[dict, dict]:
    """The model's JSON reply, in the same shapes referee() already judges:
    a list of candidate values per field, and item rows keyed by a layout
    name. There is only ever one candidate per field here — the model gave
    one answer — but going through the same referee still earns the LLM
    reading the same arithmetic scoring and the same scale-error guard every
    other method gets, rather than a separate, uncomparable code path.

    Both the v2 keys (`item_total`, `charges`, `tax_total`) and the old ones
    (`subtotal`, `fees`) are read. EVERY tax slab counts (their CGST/SGST/IGST/
    cess are summed per kind), `tax_total` is a lump tax, and the slabs are
    passed on with the model's own `rate`.
    """
    def one(value):
        return [value] if isinstance(value, (int, float)) and not isinstance(value, bool) else []

    charges = data.get("charges") if data.get("charges") is not None else data.get("fees")
    candidates = {"total": one(data.get("total")),
                  "subtotal": one(data.get("item_total")) or one(data.get("subtotal")),
                  "discount": one(data.get("discount")), "round_off": one(data.get("round_off")),
                  "tax_total": one(data.get("tax_total")),
                  "fees": [f for f in (charges or []) if isinstance(f, dict)]}
    taxes = [t for t in (data.get("taxes") or []) if isinstance(t, dict)]
    for key in ("cgst", "sgst", "igst", "cess"):
        amounts = [_num(t.get(key)) for t in taxes]
        total = round(sum(a for a in amounts if a), 2)
        if total:
            candidates[key] = [total]
    if taxes:
        candidates["tax_slabs"] = taxes
        taxable = round(sum(_num(t.get("taxable")) or 0 for t in taxes), 2)
        if not candidates["subtotal"] and taxable:
            candidates["subtotal"] = [taxable]

    def num(value):
        return value if isinstance(value, (int, float)) else None

    def split_qty(item):
        """(qty, unit): a model that still sends "2 pc" or "1.444kg" as the
        quantity gets it split rather than thrown away; any other text in
        the quantity ("qty", "Nos") is not a number and is dropped."""
        qty, unit = item.get("qty"), text(item.get("unit"))
        if isinstance(qty, str):
            m = re.match(r"^\s*(\d+(?:\.\d+)?)\s*([A-Za-z]*)\s*$", qty)
            qty = float(m.group(1)) if m else None
            if m and m.group(2) and not unit:
                unit = m.group(2)
        return (qty if isinstance(qty, (int, float)) else None), unit

    def text(value):
        return str(value).strip() or None if isinstance(value, str) else None

    rows = [{"description": str(item.get("description") or "").strip() or "(item)",
            "amount_candidates": one(item.get("amount")),
            "qty": split_qty(item)[0], "unit": split_qty(item)[1],
            "rate": num(item.get("rate")), "hsn": text(item.get("hsn")),
            "gst_rate": num(item.get("gst_rate")), "original": _original_of_line(item, data.get("platform"))}
           for item in (data.get("items") or []) if isinstance(item, dict)]
    rows = [r for r in rows if r["amount_candidates"]]
    return candidates, ({"llm": [rows]} if rows else {})


def _drop_totals(data: dict) -> dict:
    """The printed total line is not an item, also when the model lists it as
    one. Goes first, so every later step (and each item's line number) sees the
    real items only. A bill with nothing but a total keeps it."""
    items = data.get("items") or []
    keep = [i for i in items if not (isinstance(i, dict) and F.is_summary_line(i.get("description")))]
    return {**data, "items": keep} if keep and len(keep) < len(items) else data


def _discount_in_items(data: dict) -> dict:
    """An online order often shows each item at its price after the discount (a struck MRP
    beside it, a free gift at 0) while its summary still prints the item total BEFORE the
    discount and the discount itself. A supermarket bill does the same with its MRP savings. Read as is, the discount would count twice. When the
    items add up to item_total - discount (and not to item_total), the discount is already in
    the items: item_total becomes their sum and the discount 0, so each item's own saving
    (original - amount) shows instead."""
    items = [i for i in (data.get("items") or []) if isinstance(i, dict)]
    amounts = [_num(i.get("amount")) for i in items]
    item_total, discount = _num(data.get("item_total")), _num(data.get("discount"))
    if amounts and None not in amounts and not item_total:
        item_total = round(sum(amounts), 2)
        data = {**data, "item_total": item_total} if discount else data
    if not items or None in amounts or not item_total or not discount:
        return data
    s = sum(amounts)
    if abs(s - item_total) > 1 and abs(s - (item_total - abs(discount))) <= 1:
        return {**data, "item_total": round(s, 2), "discount": 0, "saved": data.get("saved") or abs(discount)}
    # The items reach the total without the discount: the "discount" is what the prices already save.
    total = _num(data.get("total"))
    if total and abs(s - item_total) <= 1 and discount:
        without = _dict_gap({**data, "discount": 0})
        if without is not None and without <= TOLERANCE_PAISE:
            return {**data, "discount": 0, "saved": data.get("saved") or abs(discount)}
    return data


def _original_of_line(item: dict, platform) -> float | None:
    """The struck price for the whole line. A shop's MRP column prints it for one
    piece; an app order prints it for the line."""
    original, amount, qty, rate = (_num(item.get(k)) for k in ("original", "amount", "qty", "rate"))
    if not original or amount is None or not qty or qty <= 1 or qty != int(qty):
        return original
    column = not platform and rate and abs(rate * qty - amount) < 0.01
    return round(original * qty, 2) if original <= amount or column else original


def _combine(app: dict | None, data: dict) -> dict:
    """The model's reply with the deterministic app-order read laid over it.

    The parser's numbers win when they satisfy the arithmetic (parts reach the
    printed total). When they do not, whichever side is closer to the printed
    total keeps the numbers. Either way the model supplies everything the
    parser did not find (merchant, items, platform, payment method, category)."""
    merged = dict(data or {})
    if "item_total" not in merged and merged.get("subtotal") is not None:
        merged["item_total"] = merged["subtotal"]
    if "charges" not in merged and merged.get("fees") is not None:
        merged["charges"] = merged["fees"]
    if not app:
        return merged
    for key in ("merchant", "platform"):                  # the model's reading wins
        if app.get(key) and not merged.get(key):
            merged[key] = app[key]
    for key in ("order_id", "payment_method", "saved"):   # the parser's reading wins
        if app.get(key) is not None:
            merged[key] = app[key]
    if app.get("total") is not None and not merged.get("total"):
        merged["total"] = app["total"]

    def model_gap():
        return _dict_gap(merged)

    app_numbers = {"item_total": app["item_total"], "charges": app["charges"],
                   "discount": app["discount"], "tax_total": app["tax_total"], "taxes": [],
                   "round_off": app["round_off"], "total": app["total"]}
    use_app = app["ok"]
    if not use_app and app["item_total"] is not None:
        mine = model_gap()
        use_app = mine is None or (app["gap_paise"] is not None and app["gap_paise"] <= mine)
    if use_app:
        for key, value in app_numbers.items():
            if value is not None or key in ("charges", "taxes"):
                merged[key] = value
        merged.pop("subtotal", None)
        merged.pop("fees", None)
    elif app.get("total") is not None:
        merged["total"] = app["total"]
    return merged


def _dict_gap(merged: dict) -> int | None:
    candidates, _ = _llm_candidates(merged)
    probe = referee(candidates, {}, anchor=None, tax_mode=merged.get("tax_mode"))
    found = parts_gap(probe)
    return None if found is None else found[0]


def _payment_hint(data: dict) -> str | None:
    hint = data.get("payment_hint")
    if hint:
        return hint
    method = str(data.get("payment_method") or "").upper()
    return method if method in ("UPI", "CARD", "CASH") else None


def _build_llm_parse(page: Page, kind: str, model: str, quick_text: str, data: dict,
                     app: dict | None) -> Parse:
    merged = _discount_in_items(_drop_totals(_combine(app, data)))
    candidates, items_by_layout = _llm_candidates(merged)
    anchor = app["total"] if app and app["ok"] and app.get("total") else _anchor_in_text(quick_text)
    parse = referee(candidates, items_by_layout, anchor=anchor, tax_mode=merged.get("tax_mode"),
                    printed=_printed_amounts(quick_text))
    parse.method = f"{kind}-llm:{model}"
    parse.rotation = page.rotation
    parse.raw_text = quick_text
    parse.merchant = (merged.get("merchant") or "").strip().upper() or None
    # The model reads only what the bill PRINTS; the bill's own date and time come from
    # the photo's metadata (parse_file). "date"/"time" are still accepted from an old-style reply.
    printed_date = merged.get("printed_date") or merged.get("date")
    printed_time = merged.get("printed_time") or merged.get("time")
    parse.date = F.parse_date(printed_date) if isinstance(printed_date, str) and printed_date else None
    parse.time = printed_time if isinstance(printed_time, str) and printed_time else None
    parse.gstin = merged.get("gstin")
    parse.invoice_no = merged.get("invoice_no")
    parse.payment_hint = _payment_hint(merged)
    parse.is_cart = bool(merged.get("is_cart"))
    text = lambda v: v.strip() or None if isinstance(v, str) else None   # noqa: E731
    parse.platform = text(merged.get("platform"))
    parse.order_id = text(str(merged["order_id"])) if merged.get("order_id") is not None else None
    parse.payment_method = text(merged.get("payment_method"))
    # the model's date if it read one, else the order screen's own words in the OCR text
    said = merged.get("delivery_date")
    parse.delivery_date = (F.parse_date(said) if isinstance(said, str) and said else None) \
        or F.delivery_date(quick_text, parse.date)
    parse.saved = _num(merged.get("saved"))
    parse.printed_total = parse.total if candidates.get("total") else None
    if isinstance(merged.get("category"), str) and merged["category"].strip():
        parse.category = {"category": merged["category"].strip(),
                          "subcategory": text(merged.get("subcategory")) or ""}
    parse.llm_json = getattr(data, "raw", None) or (json.dumps(dict(data), ensure_ascii=False) if data else None)
    parse.confidence = score_confidence(parse, 1.0 if (data or app) else 0.0)
    return parse


def _ticket_sums(data: dict) -> None:
    """The short question of a ticket leaves out what follows from the rest."""
    data.setdefault("tax_mode", "additive")
    prices = [_num(i.get("amount")) for i in data.get("items") or [] if isinstance(i, dict)]
    if data.get("item_total") is None and prices and None not in prices:
        data["item_total"] = round(sum(prices), 2)
    if not data.get("order_id") and isinstance(data.get("ticket"), dict):
        data["order_id"] = data["ticket"].get("booking_id")


def parse_page_llm(page: Page, kind: str, model: str, quick_text: str = "",
                   on_chunk=None, photo_meta: dict | None = None,
                   source: str = "this bill", question: str = "") -> tuple[Parse, float]:
    """Run one LLM method over an already-prepared page.

    `quick_text` is a fast tesseract pass taken regardless of `kind`: a text
    method reconciles it, and a vision method still gets it as the anchor
    against a scale error and as a fallback if the model is unreachable.

    An app order screenshot is first read by the deterministic `apporder`
    parser; the model fills what the parser did not find. When the parts still
    do not reach the printed total, the model is asked ONCE more with the
    mismatch as feedback and the reading with the smaller gap is kept.

    `on_chunk`, when given, is called with each text fragment as the model
    streams its reply - a caller showing a person "the model is working"
    rather than a silent wait of a minute or more.

    No answer from the model (ollama down, or an empty / unparseable reply
    after the one retry in llm.generate_json) raises llm.ReadFailed, naming
    `source`. A reading made from the OCR text alone is never returned as if
    the model had read the bill: that is how bills were once saved as junk
    (no merchant, the largest printed number as the total).
    """
    started = time.monotonic()
    app = apporder.parse(quick_text)

    def ask(feedback: str | None = None) -> dict:
        extra = {"feedback": feedback} if feedback else {}
        if kind == "vision":
            return (llm.structure_from_image(page.color, model=model, on_chunk=on_chunk,
                                             photo_meta=photo_meta, question=question, **extra)
                    if page.color is not None else {})
        return llm.structure_from_text(quick_text, model=model, on_chunk=on_chunk,
                                       photo_meta=photo_meta, **extra)

    data = ask()
    if not data:
        raise llm.no_answer(model, source)
    if question:
        _ticket_sums(data)
    parse = _build_llm_parse(page, kind, model, quick_text, data, app)
    found = parts_gap(parse)
    # The feedback call costs as much as the first read. On a CPU where the
    # first read already used half the time limit it is left out (logged):
    # one bill must not take two full reads plus the classify call.
    slow = time.monotonic() - started > llm.READ_TIMEOUT / 2
    if data and found is not None and found[0] > TOLERANCE_PAISE and slow:
        llm.log(f"the parts do not reach the total, but the read took over {llm.READ_TIMEOUT // 2} s; "
                "no second read with feedback", on_chunk)
    elif data and found is not None and found[0] > TOLERANCE_PAISE:
        feedback = (f"the parts add to {found[1] / 100:.2f} but the bill says {parse.total:.2f}; "
                    "re-read the charge, discount and tax lines")
        retry_data = ask(feedback)
        if retry_data:
            if question:
                _ticket_sums(retry_data)
            retry = _build_llm_parse(page, kind, model, quick_text, retry_data, app)
            again = parts_gap(retry)
            if again is not None and again[0] < found[0]:
                parse, data = retry, retry_data
    seconds = time.monotonic() - started
    check_parts(parse)
    add_warnings(parse)
    return parse, seconds


def bill_clock(printed) -> str | None:
    """The printed bill time as HH:MM (24h), or None: "21:11", "21:11:05", "9:11 PM"."""
    t = " ".join(str(printed or "").split()).upper()
    m = re.match(r"^(\d{1,2}):(\d{2})(?::\d{2})?\s*(AM|PM)?$", t)
    if not m:
        return None
    hh, mm, ap = int(m.group(1)), int(m.group(2)), m.group(3)
    if ap == "PM" and hh < 12:
        hh += 12
    elif ap == "AM" and hh == 12:
        hh = 0
    return f"{hh:02d}:{mm:02d}" if hh < 24 and mm < 60 else None


def classify(parse: Parse, model: str, on_chunk=None, clock: str | None = None) -> None:
    """File a bill the model has read: one short text call to the same model
    (llm.classify_bill). Its pick replaces any category in the reading."""
    pick = llm.classify_bill(parse.merchant, parse.platform,
                             [i.get("description") or "" for i in parse.items],
                             model=model, on_chunk=on_chunk, clock=clock)
    if pick:
        parse.category = pick
    elif not llm.valid_category((parse.category or {}).get("category"),
                                (parse.category or {}).get("subcategory")):
        parse.warnings.append("no category: the model did not pick one from the list")
    # Each item: the model's own category for it (a soap on a grocery bill). Only
    # the items whose pick differs from the bill's are kept; the rest take the bill's.
    bill = parse.category or {}
    # A meal (Food Out > Breakfast / Brunch / Lunch / Dinner) is one category, not one per dish.
    if llm.is_meal(bill.get("category"), bill.get("subcategory")):
        parse.item_categories = []
        return
    picks = llm.classify_items(parse.merchant, [i.get("description") or "" for i in parse.items],
                               parse.category, model=model, on_chunk=on_chunk)
    parse.item_categories = [p for p in picks if (p["category"], p.get("subcategory") or "")
                             != (bill.get("category"), bill.get("subcategory") or "")]


def _minutes(clock: str) -> int:
    return int(clock[:2]) * 60 + int(clock[3:5])


POOR_TEXT = 40


def large_text(image) -> str:
    """The words of the photo made larger: small or soft print gives none at its own size."""
    import cv2

    h, w = image.shape[:2]
    scale = min(3.0, 3600 / max(h, w))
    if scale <= 1.2:
        return ""
    big = cv2.resize(image, None, fx=scale, fy=scale, interpolation=cv2.INTER_CUBIC)
    return text_from_words(run_engine("tess-psm6", cv2.cvtColor(big, cv2.COLOR_BGR2GRAY)))


def fuel_of(parse: Parse, text: str) -> Parse:
    """A pump's slip that the model read is one too: its litres and its card's surcharge count."""
    from . import kinds

    if parse.kind == kinds.BILL and kinds.is_pump_slip(text) and len(parse.items or []) == 1:
        parse.fuel = {}
    return parse


def read_photo(path: str | Path, method: str, on_chunk=None, meta: dict | None = None,
               kind: str | None = None):
    """A photo of any kind: (reading, seconds). A shop bill or movie ticket gives a
    Parse, every other kind the finished bill line (kinds.read). `kind`: the
    user said what it is, so it is not looked for."""
    from . import kinds

    path = Path(path)
    started = time.monotonic()
    _, model = LLM_METHODS[method]
    page = prepare(path)
    text = text_of(page, "tess-psm6", "gray")
    if len(re.sub(r"\W", "", text)) < POOR_TEXT and page.color is not None:
        text = max(text, large_text(page.color), key=len)
    asked = sure = kind in kinds.KINDS
    if not sure:
        with llm.timing(path.name):
            kind, sure = kinds.find(text, page.color, model, on_chunk)
    if kind == kinds.BILL and (slip := kinds.pump_line(text)):
        # Its words prove themselves: no model. The slip's own date is the payment's; a screenshot's is later.
        slip["kind_sure"] = True
        slip["date"] = slip["date"] or creation_date(meta or {})[0]
        return slip, time.monotonic() - started
    line = None
    if kind == kinds.PETROL and not asked:
        line = kinds.read(kind, page.color, text, model, path.name, on_chunk)
        if kinds.no_dashboard(line):
            # A pump's paper was taken for a dashboard: is it a bill? Only when its total is in the words too.
            parse, seconds = parse_file(path, method, on_chunk, meta, page=page, quick_text=text)
            if parse.total and (kinds.is_paper(text) or kinds.printed(text, parse.total)):
                parse.kind, parse.kind_sure = kinds.BILL, False
                return fuel_of(parse, text), seconds
            line["trip"]["paper"] = False  # looked at as a bill too: not once more
    if kind in kinds.AS_BILL:
        parse, seconds = parse_file(path, method, on_chunk, meta, page=page, quick_text=text,
                                    question=kinds.MOVIE_PROMPT if kind == kinds.MOVIE else "",
                                    category=kinds.movie_category() if kind == kinds.MOVIE else None)
        parse.kind, parse.kind_sure = kind, sure
        if kind == kinds.MOVIE:
            raw = llm.extract_json(parse.llm_json or "")
            parse.ticket = kinds.movie(raw["ticket"]) if isinstance(raw.get("ticket"), dict) else None
        # The user's own word for the photo is never changed.
        if asked or kind != kinds.BILL or not kinds.is_train_bill(parse.merchant):
            return fuel_of(parse, text), seconds
        kind = kinds.TRAIN
    out = line or kinds.read(kind, page.color, text, model, path.name, on_chunk)
    out["kind_sure"] = sure
    meta = meta or {}
    # A dashboard shows no date: the camera's own is the only one.
    if kind == kinds.PETROL:
        out["date"] = creation_date(meta)[0]
        # The camera's clock is right to the minute; the digits on a display are easy to misread.
        taken = creation_time(meta)
        if taken and out["time"] != taken:
            near = out["time"] and abs(_minutes(taken) - _minutes(out["time"])) <= 10
            if near or not out["time"]:
                out["time"] = out["trip"]["time"] = taken
    return out, time.monotonic() - started


def parse_file(path: str | Path, method: str = "E-consensus", on_chunk=None,
               meta: dict | None = None, page: Page | None = None, quick_text: str | None = None,
               question: str = "", category: dict | None = None) -> tuple[Parse, float]:
    """Photo in, one reading out. The receipt's date is the photo's creation date.

    `on_chunk` only has an effect for an LLM method; it is ignored by the
    deterministic OCR methods, which have no model reply to stream.

    An LLM method reads the bill, then files it in a category (classify), and
    raises llm.ReadFailed when the model gave no reading at all.
    """
    path = Path(path)
    started = time.monotonic()
    # `meta`: the metadata saved when the photo was first imported. A re-read from the compressed copy in
    # the database has lost the camera's EXIF, so the bill keeps the date and time it always had.
    meta = dict(meta) if meta is not None else photo_metadata(path)
    page = page or prepare(path)
    if method in LLM_METHODS:
        kind, model = LLM_METHODS[method]
        quick_text = quick_text if quick_text is not None else text_of(page, "tess-psm6", "gray")
        with llm.timing(path.name) as calls:
            parse, _ = parse_page_llm(page, kind, model, quick_text=quick_text, on_chunk=on_chunk,
                                      photo_meta=meta, source=path.name, question=question)
            # the time printed on the bill decides the meal; the photo's own time only when none is printed
            # (a photo or screenshot taken later gave a late bill's lunch as dinner)
            if category:
                parse.category = category  # a cinema ticket: no model is needed to know it
            else:
                classify(parse, model, on_chunk=on_chunk, clock=bill_clock(parse.time) or creation_time(meta))
        # Seconds and ollama's own timings of every successful call, kept with
        # the bill (ingest appends a re-read's list to the earlier ones).
        meta["model_timing"] = calls
        # "inclusive"/"additive"/None, same as the referee used (no DB column for
        # this; it rides in image_meta like printed_date/date_source above).
        if parse.tax_mode:
            meta["tax_mode"] = parse.tax_mode
    else:
        parse, _ = parse_page(page, method)
    # The receipt's date is ALWAYS the photo's creation date (the camera's date, else
    # the file's), never the printed one: a bill is photographed the day it is
    # paid, the camera never misreads a smudged digit or swaps day and month, and
    # the transaction it belongs to is found by that date. The date the bill
    # prints is kept in the photo info as `printed_date`, for the record.
    # The time follows the same rule, from the same stamp: HH:MM, or none when the stamp
    # is a bare date (00:00:00) or there is no stamp. The printed time is kept as
    # `printed_time`.
    chosen, source = creation_date(meta)
    clock = creation_time(meta)
    if parse.time:
        meta["printed_time"] = parse.time
    if chosen:
        meta["printed_date"] = parse.date
        meta["date_source"] = source
        parse.date = chosen
        # The bill HAS a date now: the "no date could be read" warning no longer applies.
        parse.warnings = [w for w in parse.warnings if not w.startswith("no date could be read")]
    else:
        # No stamp in the file at all (not even a modified time): the bill has NO date.
        # The printed date is never used; it stays in the photo info only.
        meta["printed_date"] = parse.date
        meta["date_source"] = "none"
        parse.date = None
        parse.warnings = [w for w in parse.warnings if not w.startswith("no date could be read")] + \
            ["no date: the photo file carries no date or time"]
    parse.time = clock
    if clock:
        meta["time"] = clock
    parse.meta = meta
    return parse, time.monotonic() - started


def text_of(page: Page, engine: str = "tess-psm6", variant: str = "gray") -> str:
    return text_from_words(run_engine(engine, next(
        (v.image for v in page.variants if v.name == variant), page.base)))
