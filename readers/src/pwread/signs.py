"""What kind of photo it is, from the words on it alone. Only `re` is needed: the import script of the old
Pennywise uses this file too.
"""
from __future__ import annotations

import re

BILL, MOVIE, UPI, TRAIN, SALARY, PETROL = "bill", "movie", "upi", "train", "salary", "petrol"
KINDS = (BILL, MOVIE, UPI, TRAIN, SALARY, PETROL)
# Read by the shop-bill reader.
AS_BILL = (BILL, MOVIE)

# (kind, pattern, points). Three points make a kind sure.
_SIGNS: tuple[tuple[str, str, int], ...] = (
    (SALARY, r"\b(?:pay\s*slip|salary\s*slip|payslip|wage\s*slip)\b", 3),
    (SALARY, r"\bnet\s*(?:pay|salary)\b", 2),
    (SALARY, r"\b(?:gross\s*(?:earnings|pay|salary)|total\s*deductions?)\b", 2),
    (SALARY, r"\b(?:provident\s*fund|professional\s*tax|basic\s*(?:pay|salary)|house\s*rent\s*allowance|hra|epf)\b", 1),
    (TRAIN, r"\bpnr\b", 2),
    (TRAIN, r"\b(?:indian\s*railways?|irctc|unreserved|uts)\b", 2),
    (TRAIN, r"\b(?:journey|second\s*class|superfast|mail\s*/?\s*exp|adult|coach|berth)\b", 1),
    (MOVIE, r"\b(?:cinemas?|cinepolis|multiplex|theatre|screen\s*\d|audi\s*\d|bookmyshow)\b", 2),
    (MOVIE, r"\b(?:seats?|show\s*time|movie|film|ua\s*1[36]\+?|2d|3d|imax)\b", 1),
    (UPI, r"\bupi\s*(?:transaction|ref(?:erence)?|txn|id|lite)\b", 2),
    (UPI, r"\b(?:google\s*pay|gpay|phonepe|bhim|paytm|transaction\s*id)\b", 1),
    (UPI, r"\b(?:utr|bank\s*ref(?:erence)?|rrn)\b[^\n]{0,16}\d{12}\b", 2),
    (UPI, r"[\w.\-]{2,}\s?@\s?(?:ok\w+|ybl|ibl|axl|upi|paytm|pt\w+|sbi|apl|icici|axisbank|hdfcbank|yes\w*)\b", 2),
    (UPI, r"\b(?:paid\s*to|payment\s*to|paid\s*successfully|payment\s*successful|transaction\s*successful|money\s*sent|debited\s*from)\b", 1),
    (PETROL, r"\bkm\s*/\s*h\b", 2),
    (PETROL, r"\b(?:trip|odo(?:meter)?)\b", 1),
)
# Words only a shop's own bill prints. A bill that shows how it was paid also
# prints a UPI number, so these beat the UPI signs.
_BILL_SIGNS = re.compile(
    r"\b(?:gstin|tax\s*invoice|cgst|sgst|fssai|hsn|qty|sub\s*total|item\s*total|bill\s*no|invoice\s*no|m\.?r\.?p)\b", re.I)


# Words only a petrol pump's slip prints together: the litres, the price of one, the pump.
_PUMP_SIGNS = (r"\b(?:petrol|diesel|motor\s*spirit|speed|xp\s*9\d)\b", r"\b(?:nozzle|pump)\s*(?:no|id|\d)",
               r"\b(?:unit\s*price|rate)\b", r"\d\s*(?:ltrs?|litres?|liters?|l)\b|\b(?:quantity|volume|qty)\b")


def is_pump_slip(text: str) -> bool:
    return sum(bool(re.search(p, text or "", re.I)) for p in _PUMP_SIGNS) >= 3


def is_paper(text: str) -> bool:
    """Words that only a printed bill has: a dashboard shows none of them."""
    return bool(_BILL_SIGNS.search(text or "")) or sum(bool(re.search(p, text or "", re.I)) for p in _PUMP_SIGNS) >= 2


def _points(text: str) -> tuple[dict[str, int], int]:
    """The points of each kind, and how many words only a shop's bill prints."""
    points: dict[str, int] = {}
    for kind, pattern, worth in _SIGNS:
        if re.search(pattern, text or "", re.I):
            points[kind] = points.get(kind, 0) + worth
    marks = len({m.group(0).lower() for m in _BILL_SIGNS.finditer(text or "")})
    if marks:
        points.pop(UPI, None)
    return points, marks


def detect(text: str) -> tuple[str, bool]:
    """(kind, sure) from the quick OCR text alone."""
    if is_pump_slip(text):
        return BILL, True
    points, marks = _points(text)
    ranked = sorted(points.items(), key=lambda p: -p[1])
    if ranked and ranked[0][1] >= 3 and (len(ranked) == 1 or ranked[0][1] > ranked[1][1]):
        kind = ranked[0][0]
        # The food bill of a cinema has a seat and a screen too, but a ticket never lists a quantity column.
        if kind == MOVIE and marks >= 2 and re.search(r"\bqty\b", text, re.I):
            return BILL, False
        if kind in (MOVIE, TRAIN) or not marks or ranked[0][1] >= 5:
            return kind, True
    if marks >= 2:
        return BILL, True
    return BILL, False
