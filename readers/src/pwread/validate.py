"""The arithmetic referee.

OCR hands up several readings of every figure; this module decides between
them by asking the bill to agree with itself. A real example from the ten:
one rendering read a discount as 492, another as 472, and only one of those
makes 472.93 - discount - 0.21 come to the printed 468.00. That is a fact
about the bill, not a preference, so it is the right way to choose.

The identities, in the order they carry weight:

    items sum            == item total
    item total - discount +/- round off + charges + tax == printed total
                          (an app order's parts against the amount paid)
    item total - discount +/- round off + fees == grand total
    taxable + CGST + SGST (+ IGST + cess) == grand total
    items sum            == grand total          (bills with no subtotal)

Everything is done in paise as integers: 0.1 + 0.2 in floats is not 0.3, and
a bill that balances must balance exactly.
"""
from __future__ import annotations

import itertools
from dataclasses import dataclass, field

TOLERANCE_PAISE = 100          # a rupee: bills round their own totals
NEAR_PAISE = 5                 # what counts as an exact hit
NO_TOTAL = "no grand total could be read"


def paise(value: float | None) -> int | None:
    return None if value is None else int(round(value * 100))


def rupees(value: int | None) -> float | None:
    return None if value is None else round(value / 100, 2)


@dataclass
class Parse:
    """One complete reading of a bill."""
    merchant: str | None = None
    date: str | None = None
    time: str | None = None
    gstin: str | None = None
    invoice_no: str | None = None
    total: float | None = None
    subtotal: float | None = None
    discount: float | None = None
    round_off: float | None = None
    tax_total: float | None = None
    cgst: float | None = None
    sgst: float | None = None
    igst: float | None = None
    cess: float | None = None
    items: list[dict] = field(default_factory=list)
    payment_hint: str | None = None
    is_cart: bool = False
    rotation: int = 0
    method: str = ""
    fees: list[dict] = field(default_factory=list)   # [{"label", "amount"[, "original", "waived"]}]: platform fee, delivery fee ...
    taxes: list[dict] = field(default_factory=list)  # GST slabs [{"rate", "taxable", "cgst", ...}]; [] for a lump tax
    platform: str | None = None
    order_id: str | None = None
    delivery_date: str | None = None     # "Arriving by ..." on an online order, YYYY-MM-DD
    payment_method: str | None = None
    printed_total: float | None = None   # the amount PAID, as printed (never computed)
    saved: float | None = None
    tax_mode: str | None = None          # "inclusive" or "additive", from the model; None if not said
    llm_json: str | None = None          # the model's raw JSON text
    category: dict | None = None         # {"category", "subcategory"} as the model chose it
    item_categories: list[dict] = field(default_factory=list)  # [{line, category, subcategory}], 1-based lines
    parts_ok: bool | None = None         # None: not checkable; False: parts do not add up to the printed total
    kind: str | None = None              # what the photo is (kinds.py)
    kind_sure: bool = True
    fuel: dict | None = None             # a petrol pump's slip: its pump, nozzle and card, if known
    ticket: dict | None = None           # a movie ticket's film, show and seats
    raw_text: str = ""
    meta: dict = field(default_factory=dict)      # what the photo file knows (src/meta.py)
    checks_passed: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    confidence: int = 0

    @property
    def needs_review(self) -> bool:
        return self.confidence < 70 or self.total is None or self.parts_ok is False


def _close(a: int | None, b: int | None, tolerance: int = TOLERANCE_PAISE) -> bool:
    return a is not None and b is not None and abs(a - b) <= tolerance


def _agreement(a: int | None, b: int | None, exact: int, approximate: int) -> int:
    """Points for two figures agreeing: full marks for landing on the paise,
    fewer for landing within a rupee. Without the distinction, a bill whose
    discount reads 4.92 'balances' as well as the true 4.72, since both come
    within the rounding tolerance - which is exactly the choice the referee
    is here to make."""
    if a is None or b is None:
        return 0
    gap = abs(a - b)
    if gap <= NEAR_PAISE:
        return exact
    return approximate if gap <= TOLERANCE_PAISE else 0


def choose_item_amounts(candidate_lists: list[list[float]], target: int | None) -> list[float]:
    """Pick one amount per item so they sum to `target` if any combination can.

    Walks the reachable sums rather than the combinations: fifteen items with
    three readings each is fourteen million combinations but only a few
    thousand distinct sums, and the first exact hit is the answer.
    """
    firsts = [c[0] if c else 0.0 for c in candidate_lists]
    if target is None or not candidate_lists:
        return firsts
    reachable: dict[int, list[float]] = {0: []}
    ceiling = target + 5000
    for candidates in candidate_lists:
        nxt: dict[int, list[float]] = {}
        for total, chosen in reachable.items():
            for value in (candidates or [0.0])[:4]:
                new = total + (paise(value) or 0)
                if new > ceiling or new in nxt:
                    continue
                nxt[new] = chosen + [value]
        if not nxt:
            return firsts
        reachable = nxt
        if len(reachable) > 60000:                      # keep the nearest half
            keep = sorted(reachable, key=lambda s: abs(s - target))[:30000]
            reachable = {s: reachable[s] for s in keep}
    for tolerance in (0, NEAR_PAISE, TOLERANCE_PAISE):
        for total in sorted(reachable, key=lambda s: abs(s - target)):
            if abs(total - target) <= tolerance:
                return reachable[total]
    return firsts


def valid_tax_mode(value) -> str | None:
    """"inclusive" or "additive" if the model said so; None otherwise (not
    said, or an invented third value - never trusted over the arithmetic)."""
    return value if value in ("inclusive", "additive") else None


def referee(candidates: dict, items_by_layout: dict[str, list[list[dict]]],
            anchor: float | None = None, tax_mode: str | None = None,
            printed: frozenset[int] = frozenset()) -> Parse:
    """Choose the reading of each figure that makes the bill add up.

    `candidates` holds lists of possible values per field, best-guess first;
    `items_by_layout` holds the item rows each table layout produced.
    `anchor` is the largest amount actually printed with a decimal point or a
    rupee mark anywhere on the bill.

    The anchor exists because a scale error is self-consistent: if every
    figure is read a hundred times too small, the items still sum to the
    subtotal and the tax still adds up, and a 2,480 rupee bill was filed as
    2.50. Nothing inside the arithmetic can catch that - only a figure the
    bill printed in full can.

    `printed` (paise) are the amounts the bill prints with their decimals. A
    total among them was not misread by a factor of ten, so the anchor has no
    say in it: a bill with a big discount prints its MRP too.

    `tax_mode` ("inclusive": item_total already includes GST, tax is never
    added; "additive": tax is a separate charge on top of item_total; None:
    not said) comes from the model's own reading. When it is one of the two,
    ONLY that identity is tried, so a tax figure is never added on top of an
    already-inclusive item_total (or the reverse) to force a balance. When it
    is missing or invalid, both identities are tried and the bill's own
    arithmetic picks between them, as before `tax_mode` existed.
    """
    tax_mode = valid_tax_mode(tax_mode)
    floor = (anchor * 0.5) if anchor else None
    best: tuple[int, Parse] | None = None
    totals = list(candidates.get("total") or [])
    unlabelled_total = False
    if not totals and anchor:
        # No line said "total", but the bill printed an amount in full. It is
        # very likely the total, and saying so with a warning beats throwing
        # the whole bill away - which is what used to happen, taking the
        # subtotal and tax down with it even though both had been read.
        totals = [anchor]
        unlabelled_total = True
    if not totals:
        totals = [None]
    subtotals = (candidates.get("subtotal") or []) + [None]
    discounts = (candidates.get("discount") or []) + [None]
    round_offs = (candidates.get("round_off") or []) + [None]

    candidates = _drop_implausible_tax(candidates, warnings=(dropped_tax := []))

    # Extra charges (platform fee, delivery fee ...) the reading listed: they
    # sit on top of the subtotal, so every identity below carries them.
    fees = _clean_fees(candidates.get("fees"))
    fee_paise = sum(paise(f["amount"]) or 0 for f in fees)

    for total, subtotal, discount, round_off in itertools.product(
            totals[:5], subtotals[:5], discounts[:4], round_offs[:4]):
        # A discount is always subtracted - unlike round_off, it never has a
        # choice of sign - but a bill prints it however it likes ("-25.00",
        # "(25.00)"), and money_candidates() preserves whatever sign the text
        # carried. Normalising here, once, means a bill that literally prints
        # a minus sign no longer fails every arithmetic check against its own
        # total, and the magnitude is what ends up in the stored Parse too.
        discount = abs(discount) if discount is not None else None
        t, s, d, r = (paise(total), paise(subtotal), paise(discount), paise(round_off))
        if t is None or t <= 0:
            continue
        if floor is not None and total < floor and t not in printed:
            continue        # the bill prints a larger figure than this total
        if s is not None and (s <= 0 or s > t * 12):
            continue
        if d is not None and s is not None and d > s:
            continue

        passed: list[str] = []
        score = 0

        tax = paise(_first(candidates.get("tax_total")))
        cgst = paise(_first(candidates.get("cgst")))
        sgst = paise(_first(candidates.get("sgst")))
        igst = paise(_first(candidates.get("igst")))
        cess = paise(_first(candidates.get("cess")))
        tax_sum = sum(v for v in (cgst, sgst, igst, cess) if v) or tax

        # item total - discount +/- round off + fees == grand total (tax never added:
        # true whenever tax_mode says "inclusive", tried too when it is not said).
        if s is not None and tax_mode != "additive":
            earned = max(_agreement(s - (d or 0) + sign * (r or 0) + fee_paise, t, 40, 22)
                         for sign in (1, -1))
            if earned:
                passed.append("subtotal-discount-roundoff=total")
                score += earned

        # subtotal (the amount BEFORE GST) - discount +/- round off + tax == grand total
        # (tax added on top: true whenever tax_mode says "additive", tried too when not said).
        if s is not None and tax_sum and tax_mode != "inclusive":
            earned = max(_agreement(s - (d or 0) + sign * (r or 0) + fee_paise + tax_sum, t, 30, 16)
                         for sign in (1, -1))
            if earned:
                passed.append("taxable+tax=total")
                passed.append("parts=printed-total")
                score += earned

        # The items themselves. Every candidate row-set from every reading
        # is tried, under every layout it was read as; the one whose rows
        # actually sum to the target wins, which is what stops a noisier
        # reading's extra (wrong) rows from crowding out a cleaner one that
        # had fewer rows but got them right.
        #
        # On a bill that charges GST the printed item prices often already
        # include it, so they add up to the subtotal PLUS the tax (and the
        # grand total before any discount), not to the subtotal: those
        # targets are tried too, but only when tax was actually read.
        base = s if s is not None else t
        targets = [(base, "subtotal" if s is not None else "total")]
        if s is not None and tax_sum and tax_mode != "inclusive":
            targets += [(s + tax_sum, "total"), (t - fee_paise, "total")]
        layout_best, layout_name, layout_delta, layout_rows, target_name = [], "", None, [], ""
        for target, label in targets:
            for name, row_sets in items_by_layout.items():
                for rows in row_sets:
                    chosen = choose_item_amounts([r["amount_candidates"] for r in rows], target)
                    delta = abs(sum(paise(v) or 0 for v in chosen) - (target or 0))
                    if layout_delta is None or delta < layout_delta:
                        layout_best, layout_name, layout_delta, layout_rows = chosen, name, delta, rows
                        target_name = label
        if layout_delta is not None and layout_delta <= TOLERANCE_PAISE:
            passed.append(f"items-sum={target_name}")
            score += 25 if layout_delta <= NEAR_PAISE else 15

        # A reading should explain what the bill actually prints. Without
        # this, "472.93 - 4.92 = 468.01" scored as well as the true
        # "472.93 - 4.72 - 0.21 = 468.00", because dropping the printed
        # round-off line happened to land within a paise. Using a figure the
        # bill went to the trouble of printing is evidence for the reading.
        if s is not None:
            score += 4
        if d is not None and candidates.get("discount"):
            score += 3
        if r is not None and candidates.get("round_off"):
            score += 3
        # What the engine actually read, before any decimal was reinstated,
        # is the reading to beat.
        if candidates.get("total") and total == candidates["total"][0]:
            score += 12
        if candidates.get("subtotal") and subtotal is not None and subtotal == candidates["subtotal"][0]:
            score += 5

        if best is None or score > best[0]:
            parse = Parse(total=total, subtotal=subtotal, discount=discount, round_off=round_off,
                          tax_total=rupees(tax_sum) if tax_sum else None,
                          taxes=[t for t in (candidates.get("tax_slabs") or []) if isinstance(t, dict)],
                          cgst=rupees(cgst), sgst=rupees(sgst), igst=rupees(igst), cess=rupees(cess),
                          checks_passed=passed, tax_mode=tax_mode)
            parse.items = [{"description": row["description"], "amount": amount,
                           **_extra_item_fields(row)}
                           for row, amount in zip(layout_rows, layout_best)]
            best = (score, parse)

    if best is None:
        # Nothing balanced, but whatever was read is still worth keeping.
        parse = Parse(
            total=_first(candidates.get("total")),
            subtotal=_first(candidates.get("subtotal")),
            discount=_magnitude(_first(candidates.get("discount"))),
            round_off=_first(candidates.get("round_off")),
            cgst=_first(candidates.get("cgst")), sgst=_first(candidates.get("sgst")),
            igst=_first(candidates.get("igst")), cess=_first(candidates.get("cess")),
            tax_total=_first(candidates.get("tax_total")),
            fees=fees, warnings=[_why_unsure(candidates, anchor)],
            taxes=[t for t in (candidates.get("tax_slabs") or []) if isinstance(t, dict)],
            tax_mode=tax_mode)
        all_row_sets = [rows for row_sets in items_by_layout.values() for rows in row_sets]
        rows = max(all_row_sets, key=len, default=[])
        parse.items = [{"description": r["description"],
                        "amount": (r["amount_candidates"] or [0.0])[0],
                        **_extra_item_fields(r)} for r in rows]
        if parse.cgst or parse.sgst:
            parse.tax_total = round(sum(v for v in (parse.cgst, parse.sgst, parse.igst,
                                                    parse.cess) if v), 2) or parse.tax_total
        _check_gst_breakdown(parse, candidates)
        parse.warnings.extend(dropped_tax)
        return parse
    parse = best[1]
    parse.warnings.extend(dropped_tax)
    parse.fees = fees
    if unlabelled_total and parse.total is not None:
        parse.warnings.append(
            f"no line was labelled a total; used the largest printed amount ({parse.total:.2f})")
    # A tax total nobody printed, but whose parts were read.
    if parse.tax_total is None:
        parts = [v for v in (parse.cgst, parse.sgst, parse.igst, parse.cess) if v]
        if parts:
            parse.tax_total = round(sum(parts), 2)
    _check_gst_breakdown(parse, candidates)
    check_parts(parse)
    return parse


def _why_unsure(candidates: dict, anchor: float | None) -> str:
    """The warning for a reading no combination could back up."""
    total = _first(candidates.get("total"))
    if total is None:
        return NO_TOTAL
    if anchor and total < anchor * 0.5:
        return f"the total was read as {total:.2f}, but the bill prints a much larger amount ({anchor:.2f})"
    return f"the total {total:.2f} could not be checked against the rest of the bill"


_TAX_KEYS = ("tax_total", "cgst", "sgst", "igst", "cess")


def _drop_implausible_tax(candidates: dict, warnings: list[str]) -> dict:
    """A tax figure that equals the discount, the item total or half the item
    total is a misplaced number, not a tax (a model once filed a 44.75 CGST and
    SGST on a bill with a 44 discount). Such figures are dropped, with a warning."""
    subs = [paise(v) for v in (candidates.get("subtotal") or [])]
    discs = [abs(paise(v)) for v in (candidates.get("discount") or [])]
    out = dict(candidates)
    for key in _TAX_KEYS:
        keep = []
        for value in candidates.get(key) or []:
            p = paise(value)
            bad = None
            if p:
                if any(d and abs(abs(p) - d) <= 1 for d in discs):
                    bad = "the discount"
                elif any(x and abs(abs(p) - x) <= 1 for x in subs):
                    bad = "the item total"
                elif any(x and abs(abs(p) * 2 - x) <= 2 for x in subs):
                    bad = "half the item total"
            if bad:
                warnings.append(f"ignored {key.upper()} {value:.2f}: it equals {bad}, so it is not a tax")
            else:
                keep.append(value)
        if key in candidates:
            out[key] = keep
    return out


def parts_gap(parse: Parse) -> tuple[int, int] | None:
    """(gap, computed) in paise: how far item total - discount +/- round off +
    charges (+ tax, when tax_mode allows it) is from the printed total, or
    None when it cannot be told.

    `parse.tax_mode` ("inclusive"/"additive"/None, same rule as referee())
    decides whether tax is added at all: "inclusive" never adds it (so a
    GST breakdown already inside the item prices cannot be double-counted),
    "additive" always adds it when there is one, and when not said both are
    tried and the closer one wins, as before `tax_mode` existed."""
    if parse.total is None or parse.subtotal is None:
        return None
    t, s = paise(parse.total), paise(parse.subtotal)
    d, r = abs(paise(parse.discount) or 0), paise(parse.round_off) or 0
    fee = sum(paise(f.get("amount")) or 0 for f in parse.fees)
    slabs = sum(paise(v) or 0 for v in (parse.cgst, parse.sgst, parse.igst, parse.cess))
    tax = slabs or paise(parse.tax_total) or 0
    with_tax = [s - d + sign * r + fee + tax for sign in (1, -1)]
    without_tax = [s - d + sign * r + fee for sign in (1, -1)]
    mode = valid_tax_mode(parse.tax_mode)
    if mode == "inclusive":
        pool = without_tax
    elif mode == "additive":
        pool = with_tax if tax else without_tax
    else:
        pool = with_tax + (without_tax if tax else [])
    best = min(pool, key=lambda v: abs(v - t))
    return abs(best - t), best


def check_parts(parse: Parse) -> None:
    """Set `parts_ok` and, when the parts do not reach the printed total,
    warn with the gap. The printed total is never replaced."""
    found = parts_gap(parse)
    if found is None:
        return
    gap, computed = found
    if gap <= TOLERANCE_PAISE:
        parse.parts_ok = True
        return
    parse.parts_ok = False
    if not any(w.startswith("parts add to") for w in parse.warnings):
        parse.warnings.append(
            f"parts add to {rupees(computed):.2f}, the bill says {rupees(paise(parse.total)):.2f} "
            f"({rupees(gap):.2f} not explained)")


def _clean_fees(raw) -> list[dict]:
    """[{"label", "amount"}] with a real label and a positive amount. A waived
    charge (struck through, FREE) is kept with amount 0 and its `original`."""
    out = []
    for f in raw or []:
        if not isinstance(f, dict):
            continue
        amount, original = f.get("amount"), f.get("original")
        number = isinstance(amount, (int, float)) and not isinstance(amount, bool)
        original = (round(abs(float(original)), 2)
                    if isinstance(original, (int, float)) and not isinstance(original, bool) else None)
        waived = bool(f.get("waived"))
        label = str(f.get("label") or "").strip() or "Fee"
        if waived:
            # a waived charge is worth 0 whatever the model put in "amount"
            if original is None and number and amount:
                original = round(abs(float(amount)), 2)
            out.append({"label": label, "amount": 0.0, "original": original, "waived": True})
        elif number and amount != 0:
            entry = {"label": label, "amount": round(abs(float(amount)), 2)}
            if original is not None:
                entry.update(original=original, waived=False)
            out.append(entry)
        elif number and original:
            out.append({"label": label, "amount": 0.0, "original": original, "waived": True})
    return out


def _first(values):
    return values[0] if values else None


def _magnitude(value: float | None) -> float | None:
    return None if value is None else abs(value)


def _extra_item_fields(row: dict) -> dict:
    """qty/unit/rate/hsn/gst_rate, when a reading (so far only the LLM path) gave
    them. Deterministic OCR rows carry none of these keys, so this is a
    no-op there."""
    return {k: row[k] for k in ("qty", "unit", "rate", "hsn", "gst_rate", "original") if row.get(k) is not None}


def _check_gst_breakdown(parse: Parse, candidates: dict) -> None:
    """Flag a tax split that disagrees with the bill's own total.

    Checked against the *raw* subtotal/total candidates, not whichever
    reading `referee` ended up choosing — a plausible-looking split (cgst
    5.00 + sgst 9.00 = 14.00) can fail every other check badly enough that
    `referee` drops the subtotal reading entirely rather than pick it, which
    would otherwise hide the exact contradiction this exists to name. Real
    case: gemma3n:e2b on the Cake House bill read total 160.24, subtotal
    153.14, cgst 5.00, sgst 9.00 — 14.00 of tax where the bill's own figures
    imply 7.10. Only checked when individual slabs were actually given: a
    bill with no CGST/SGST split at all must not be penalised for lacking
    one it never printed.

    Skipped outright when the bill's own tax_mode is "inclusive": there,
    total is expected to equal subtotal (minus discount/round-off) WITHOUT
    the tax added on top, so "total minus subtotal" is not the GST table's
    target and this check would warn on every genuinely inclusive bill
    (the GST table is only a breakdown of tax already inside the prices).
    """
    if parse.tax_mode == "inclusive":
        return
    slabs = [v for v in (parse.cgst, parse.sgst, parse.igst, parse.cess) if v]
    if not slabs:
        return
    subtotal = _first(candidates.get("subtotal"))
    total = _first(candidates.get("total")) if candidates.get("total") else parse.total
    if subtotal is None or total is None:
        return
    slab_sum = sum(paise(v) or 0 for v in slabs)
    implied = (paise(total) or 0) - (paise(subtotal) or 0)
    # The subtotal is before GST, so the split is also what is left of the
    # total once a discount and a round off are put back.
    discount = abs(paise(_first(candidates.get("discount"))) or 0)
    round_off = paise(_first(candidates.get("round_off"))) or 0
    if any(abs(slab_sum - (implied + dd + rr)) <= TOLERANCE_PAISE
           for dd in (0, discount) for rr in (0, round_off, -round_off)):
        return
    if abs(slab_sum - implied) > TOLERANCE_PAISE:
        parse.warnings.append(
            f"the GST breakdown ({rupees(slab_sum):.2f}) doesn't match the bill's own "
            f"total minus subtotal ({rupees(implied):.2f})")


def score_confidence(parse: Parse, ocr_confidence: float) -> int:
    """0-100. Arithmetic that holds is worth far more than an engine's own
    confidence, which is high on a cleanly misread digit."""
    if parse.total is None:
        return 0
    score = 35
    score += 25 if "subtotal-discount-roundoff=total" in parse.checks_passed else 0
    score += 20 if "taxable+tax=total" in parse.checks_passed else 0
    score += 15 if any(c.startswith("items-sum") for c in parse.checks_passed) else 0
    if parse.date:
        score += 5
    if parse.merchant:
        score += 5
    score = min(score, 100)
    return int(round(score * (0.75 + 0.25 * min(max(ocr_confidence, 0.0), 1.0))))


def add_warnings(parse: Parse) -> None:
    """Say plainly what did not add up, so a bill is never filed as certain
    when it is not."""
    if parse.total is None and NO_TOTAL not in parse.warnings:
        parse.warnings.append(NO_TOTAL)
    if parse.items and parse.total is not None:
        items_sum = sum(paise(i["amount"]) or 0 for i in parse.items)
        target = paise(parse.subtotal) if parse.subtotal is not None else paise(parse.total)
        if target and abs(items_sum - target) > TOLERANCE_PAISE:
            parse.warnings.append(
                f"items add up to {rupees(items_sum):.2f}, the bill says {rupees(target):.2f}")
    if parse.subtotal is not None and parse.total is not None and not parse.checks_passed \
            and not any(w.startswith("parts add to") for w in parse.warnings):
        parse.warnings.append("none of the bill's own totals agree with each other")
    if parse.date is None:
        parse.warnings.append("no date could be read; the photo's timestamp is used instead")
    if parse.is_cart:
        parse.warnings.append(
            "captured at the checkout screen; the amount paid may differ if a tip "
            "or coupon was added after this")
