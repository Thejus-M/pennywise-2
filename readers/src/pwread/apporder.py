"""A deterministic reader for app order screenshots (Swiggy, Zomato ...).

An app screenshot is rendered text, so tesseract reads it well and a table of
`label ... amount` lines beats a 2-billion-parameter vision model. This module
finds the Bill details block and returns the same v2 dict the model is asked
for (item_total, charges, discount, tax_total, round_off, total, saved ...).

OCR damages the figures in three known ways, and every repair below is
accepted ONLY when it makes the bill's own arithmetic hit the printed total
within one rupee:

* the rupee sign is read as `%`, `£`, `¥`, `Rs` or a digit fused to the number
  ("%179", "3160" for 160);
* the decimal point is dropped ("1798" for 17.98, "675" for 6.75);
* a struck-through amount followed by FREE (a waived charge).

`parse(text)` returns None when the text is not an app order.
"""
from __future__ import annotations

import itertools
import re

TOLERANCE_PAISE = 100

_MARKS = "₹%£¥$€"
_FIG = re.compile(
    rf"(?P<neg>-\s*)?(?P<mark>[{_MARKS}]|Rs\.?\s?|INR\s?)?\s?(?P<num>\d[\d,]*(?:\.\d{{1,2}})?)")
_FREE = re.compile(r"\bfree\b", re.I)

# Words that say "this is an app's bill details, not a shop receipt".
_STRONG = (r"order\s*id", r"paid\s*via", r"bill\s*details", r"platform\s*fee", r"delivery\s*fee",
           r"you\s*saved", r"total\s*bill", r"order\s*from", r"delivery\s*partner")
_WEAK = (r"item\s*total", r"taxes", r"packaging", r"handling", r"convenience", r"discount\s*applied",
         r"to\s*pay", r"coupon")
PLATFORMS = ("Swiggy", "Zomato", "EatSure", "Magicpin", "Zepto", "Blinkit", "Instamart", "Dunzo",
             "BigBasket", "Rapido", "Uber Eats", "Domino's")

_CHARGE_WORDS = re.compile(
    r"packag|platform|delivery|handling|convenience|surge|tip\b|small cart|service|"
    r"fee\b|\bfees\b|rain|late night|long distance|cess|\bgst on\b|on (?:fee|delivery)", re.I)
_TAX_LABEL = re.compile(r"^(?:taxes?|gst|taxes?\s*(?:and|&)\s*charges?|gst\s*(?:and|&)\s*other\s*charges|"
                        r"taxes?\s*(?:and|&)\s*fees?)\b", re.I)
_DISCOUNT = re.compile(r"discount|coupon|promo|offer\s*applied|\bsavings?\b(?!.*order)|"
                       r"\bpro\b.*(?:saving|discount)|cashback applied", re.I)
_ITEM_TOTAL = re.compile(r"^i?tem\s*total|^items?\s*total|^sub\s*total|^cart\s*total|^order\s*total", re.I)
_ROUND = re.compile(r"round\s*(?:off|ing)|round\s*o[fl]+", re.I)
_PAID = re.compile(r"paid\s*(?:via|with|using|by|through)\s*(?P<how>[A-Za-z][\w ]*)?", re.I)
_TOTALS = (  # (priority, regex): lower number wins
    (1, _PAID),
    (2, re.compile(r"\bto\s*pay\b", re.I)),
    (3, re.compile(r"grand\s*total", re.I)),
    (4, re.compile(r"total\s*bill|bill\s*total|total\s*amount", re.I)),
)


def looks_like_app_order(text: str) -> bool:
    low = text.lower()
    strong = sum(1 for p in _STRONG if re.search(p, low))
    weak = sum(1 for p in _WEAK if re.search(p, low))
    return strong >= 2 or (strong >= 1 and weak >= 2)


def _figures(line: str) -> list[dict]:
    """Every figure on a line with its label text before the first one.
    Figures: {"raw", "mark", "value", "neg", "start", "end"}."""
    out = []
    for m in _FIG.finditer(line):
        raw = m.group("num")
        # "3.1 kms" and "x1" are not amounts
        after = line[m.end():m.end() + 4].lower()
        before = line[max(0, m.start() - 1):m.start()]
        if re.match(r"\s*(?:kms?|km\b|%|min|pc|piece)", after) and not m.group("mark"):
            continue
        if before.lower() == "x" and not m.group("mark"):
            continue
        if before.isalnum() and not m.group("mark"):
            continue
        out.append({"raw": raw, "mark": bool(m.group("mark")), "neg": bool(m.group("neg")),
                    "start": m.start(), "end": m.end()})
    return out


def _clean_label(label: str) -> str:
    label = re.sub(r"^[^A-Za-z]+", "", label)
    label = re.sub(r"[\s:|\-~>]+$", "", label)
    return re.sub(r"\s+", " ", label).strip()


def _candidates(raw: str, marked: bool) -> list[tuple[float, bool]]:
    """(value, repaired) readings of one figure, the literal one first."""
    digits = raw.replace(",", "")
    out: list[tuple[float, bool]] = []

    def add(v: float, repaired: bool) -> None:
        v = round(v, 2)
        if all(abs(v - o[0]) > 1e-9 for o in out):
            out.append((v, repaired))

    try:
        add(float(digits), False)
    except ValueError:
        return out
    if "." not in digits and len(digits) >= 3:
        add(int(digits) / 100, True)                      # dropped decimal point
    if not marked and "." not in digits and len(digits) >= 3:
        stripped = digits[1:]                              # rupee sign fused into the digits
        add(float(stripped), True)
        if len(stripped) >= 3:
            add(int(stripped) / 100, True)
    return out


def _lines(text: str) -> list[dict]:
    """Classified lines: {"kind", "label", "figs", "free"}."""
    rows = []
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        figs = _figures(line)
        free = bool(_FREE.search(line))
        label_end = figs[0]["start"] if figs else len(line)
        # a bare number inside the label ("Delivery Fee | 3.1 kms 25") is not the amount
        label = _clean_label(line[:label_end] if figs else _FREE.sub("", line))
        rows.append({"line": line, "figs": figs, "free": free, "label": label})
    return rows


def _amount_figs(row: dict) -> list[dict]:
    """The figures that are amounts: marked ones when any, else the trailing one."""
    marked = [f for f in row["figs"] if f["mark"]]
    if marked:
        return marked
    return row["figs"][-1:] if row["figs"] else []


def parse(text: str) -> dict | None:
    if not text or not looks_like_app_order(text):
        return None
    rows = _lines(text)

    order_id = None
    m = re.search(r"order\s*(?:id|no\.?|number|#)\s*[:#-]?\s*([A-Z0-9-]{6,})", text, re.I)
    if m:
        order_id = m.group(1)

    platform = next((p for p in PLATFORMS if re.search(re.escape(p), text, re.I)), None)

    merchant = None
    for i, r in enumerate(rows):
        if re.match(r"order\s*from", r["label"], re.I):
            for nxt in rows[i + 1:i + 4]:
                lab = nxt["label"]
                if len(lab) >= 3 and not re.match(r"call|direction|map|menu", lab, re.I):
                    merchant = lab
                    break
            break

    item_slot: dict | None = None
    charge_slots: list[dict] = []
    discount_slot: dict | None = None
    tax_slot: dict | None = None
    round_slot: dict | None = None
    total_slot: dict | None = None
    saved_slot: dict | None = None
    payment_method = None
    best_priority = 99

    for r in rows:
        label, figs = r["label"], _amount_figs(r)
        if not label:
            continue
        low = label.lower()
        if re.search(r"you\s*saved|total\s*savings|saved", low) and figs:
            saved_slot = {"fig": figs[0]}
            continue
        # printed total candidates
        hit = next(((prio, rx) for prio, rx in _TOTALS if rx.search(label)), None)
        if hit and figs:
            prio, rx = hit
            if prio == 1:
                pm = _PAID.search(label)
                how = (pm.group("how") or "").strip() if pm else ""
                if how:
                    word = how.split()[0]
                    payment_method = word if word.isupper() else word.title()
            if prio < best_priority:
                best_priority, total_slot = prio, {"fig": figs[-1]}
            continue
        if _ITEM_TOTAL.search(label) and figs:
            item_slot = {"fig": figs[-1]}
            continue
        if _ROUND.search(label) and figs:
            round_slot = {"fig": figs[-1], "neg": figs[-1]["neg"]}
            continue
        if _TAX_LABEL.search(label) and not re.search(r"\bon\b|fee|delivery|platform|packag", low) and figs:
            tax_slot = {"fig": figs[-1]}
            continue
        if _DISCOUNT.search(label) and (figs or r["free"]) and not _CHARGE_WORDS.search(label.replace("Discount", "")):
            if figs:
                discount_slot = {"fig": figs[-1]}
            continue
        if _CHARGE_WORDS.search(label) and (figs or r["free"]):
            slot = {"label": label, "waived": False, "original": None, "fig": None}
            if r["free"]:
                slot["waived"] = True
                slot["orig_fig"] = figs[0] if figs else None
            else:
                if len(figs) >= 2 and r["line"] and figs[0]["mark"] and figs[1]["mark"]:
                    slot["orig_fig"], slot["fig"] = figs[0], figs[1]       # struck original, then charged
                else:
                    slot["fig"] = figs[-1]
            charge_slots.append(slot)

    if item_slot is None and not charge_slots and total_slot is None:
        return None

    result = {
        "detected": True, "merchant": merchant, "platform": platform, "order_id": order_id,
        "payment_method": payment_method, "ok": False, "gap_paise": None, "repairs": [],
        "item_total": None, "charges": [], "discount": None, "tax_total": None, "taxes": [],
        "round_off": None, "total": None, "saved": None,
    }

    # figure options -------------------------------------------------------
    def opts(slot, default_zero=False):
        if slot is None or slot.get("fig") is None:
            return [(0.0, False)] if default_zero else [(None, False)]
        return _candidates(slot["fig"]["raw"], slot["fig"]["mark"])

    total_opts = opts(total_slot)
    # The printed total: a marked figure is taken literally; an unmarked one may carry
    # a fused rupee sign, but only the literal reading is trusted when "Paid Via" gave it.
    if total_slot and total_slot["fig"]["mark"]:
        total_opts = total_opts[:1]
    if total_slot is not None and best_priority == 1:
        total_opts = total_opts[:1] if total_slot["fig"]["mark"] else total_opts

    item_opts = opts(item_slot)
    disc_opts = opts(discount_slot)
    tax_opts = opts(tax_slot)
    round_opts = opts(round_slot)
    charge_opts = [opts(s) if not s["waived"] else [(0.0, False)] for s in charge_slots]
    sign_round = [1, -1] if round_slot else [1]

    best = None   # (gap, repairs, key, combo)
    for t in total_opts:
        for combo in itertools.product(item_opts, disc_opts, tax_opts, round_opts, *charge_opts):
            item, disc, tax, rnd, *chs = combo
            repairs = sum(1 for c in (t, *combo) if c[1])
            for sg in sign_round:
                parts = ((item[0] or 0) - (disc[0] or 0) + (tax[0] or 0) + sg * (rnd[0] or 0)
                         + sum(c[0] for c in chs))
                if t[0] is None:
                    gap = 0 if not repairs else 10 ** 9
                else:
                    gap = abs(round(parts * 100) - round(t[0] * 100))
                key = (gap > TOLERANCE_PAISE, repairs, gap)
                if best is None or key < best[0]:
                    best = (key, t, combo, sg)
    key, t, combo, sg = best
    item, disc, tax, rnd, *chs = combo
    result["ok"] = (t[0] is not None and item[0] is not None and key[0] is False)
    if t[0] is not None:
        result["gap_paise"] = key[2]
    # A failed match keeps the literal readings: a repair is never kept on a guess.
    if not result["ok"]:
        t, item, disc, tax, rnd = (o[0] for o in (total_opts, item_opts, disc_opts, tax_opts, round_opts))
        chs = [o[0] for o in charge_opts]
        if t[0] is not None:
            parts = ((item[0] or 0) - (disc[0] or 0) + (tax[0] or 0) + (rnd[0] or 0)
                     + sum(c[0] for c in chs))
            result["gap_paise"] = abs(round(parts * 100) - round(t[0] * 100))

    def note(name, c):
        if c[1]:
            result["repairs"].append(f"{name} read as {c[0]:.2f}")

    result["total"], result["item_total"] = t[0], item[0]
    result["discount"], result["tax_total"] = disc[0], tax[0]
    if rnd[0] is not None:
        result["round_off"] = -rnd[0] if round_slot["neg"] else rnd[0]
    for name, c in (("total", t), ("item total", item), ("discount", disc), ("taxes", tax)):
        note(name, c)
    for slot, c in zip(charge_slots, chs):
        orig = None
        if slot.get("orig_fig") is not None:
            oc = _candidates(slot["orig_fig"]["raw"], slot["orig_fig"]["mark"])
            orig = oc[0][0]
        amount = 0.0 if slot["waived"] else c[0]
        result["charges"].append({"label": slot["label"], "amount": amount, "original": orig,
                                  "waived": bool(slot["waived"])})
        note(slot["label"], c)
    if saved_slot is not None:
        sc = _candidates(saved_slot["fig"]["raw"], saved_slot["fig"]["mark"])
        result["saved"] = sc[0][0]
    return result
