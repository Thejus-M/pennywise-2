"""What a photo is, and the reader for each kind that is not a shop bill.

A shop bill (and a movie ticket, which is one with a few more fields) is read by
parse.py. A UPI screen, a salary slip, a train ticket and a petrol dashboard
each have their own short question here, so the model is asked only for what
such a photo can show.

The kind is found from the quick OCR text when its words are sure, which costs
no model time. Else the model gets one short question with a small picture. A
photo nobody is sure about is a shop bill.

Never asked for and never returned: PAN, UAN, employee numbers, bank account
numbers. Checks that need arithmetic are in crates/core/src/bill_kind.rs; here
only the shape of a value is judged.
"""
from __future__ import annotations

import re

from . import fields as F
from . import llm

from .signs import AS_BILL, BILL, KINDS, MOVIE, PETROL, SALARY, TRAIN, UPI, _points, detect, is_paper, is_pump_slip  # noqa: F401


KIND_PROMPT = """What is this photo? Choose one:
"petrol": the instrument panel of a scooter, motorcycle or car (speed, km, fuel bars, clock). Never a printed paper: the paper of a petrol pump is "bill"
"upi": a phone screen of one payment that was made (Google Pay, PhonePe, Paytm, BHIM, a bank app): an amount, who was paid, a UPI ID or a reference number, and no list of things bought
"salary": a salary slip (earnings, deductions, net pay)
"train": a train ticket (a printed slip that says INDIAN RAILWAYS or HAPPY JOURNEY, or an IRCTC ticket)
"movie": a cinema ticket or its booking (a film, a show time, a screen, seats)
"bill": a shop, restaurant, petrol pump or online order bill with things bought and prices, or anything else
Reply with only JSON: {"kind": "..."}"""


def ask_kind(image, model: str, on_chunk=None, text: str = "") -> tuple[str, bool]:
    """One short question with a small picture and the words the OCR found.
    (bill, False) when unanswered. Not sure when the words point to another kind:
    the app then asks the user."""
    if image is None:
        return BILL, False
    data, size = llm._encode(image, 512, 300_000)
    words = " ".join((text or "").split())[:600]
    ask = KIND_PROMPT + (f"\nWords found in the photo (some may be wrong): {words}" if words else "")
    reply = llm.generate_json(model, ask, images=[data], image_sizes=[size], num_predict=300,
                              retries=0, kind="kind", think=False)
    kind = str(reply.get("kind") or "").strip().lower()
    if kind not in KINDS:
        return BILL, False
    if kind == PETROL and is_paper(text):
        return BILL, True
    points, marks = _points(text)
    other = max((n for k, n in points.items() if k != kind), default=0)
    return kind, not (other >= 2 and other > points.get(kind, 0)) and not (kind != BILL and marks >= 2)


def is_train_bill(merchant: str | None) -> bool:
    """A faint ticket can pass for a shop bill until its seller is read."""
    return bool(re.search(r"\bindian\s+railways?\b", merchant or "", re.I))


def find(text: str, image, model: str, on_chunk=None) -> tuple[str, bool]:
    kind, sure = detect(text)
    if sure:
        return kind, True
    return ask_kind(image, model, on_chunk, text)


# ---------------------------------------------------------------- questions

_RULES = """Reply with nothing but one JSON object with exactly these keys. Copy what is printed.
Use null for anything you cannot read clearly; never guess. Money is a plain number of rupees.
"""

UPI_PROMPT = """This is a phone screen of ONE UPI payment. """ + _RULES + """
{"payee": who was paid, "upi_id": the UPI ID of who was paid, like name@bank,
 "ref": the 12 digit UPI transaction ID or UTR, as a string of digits,
 "amount": number, "date": "YYYY-MM-DD", "time": "HH:MM" (24 hour),
 "app": the app's name, "status": "success" or "failed" or "pending",
 "remark": the remark, note or message the payer typed,
 "remark_is": "item" if the remark names a thing that was bought ("1kg chicken"), else "note"}"""

SALARY_PROMPT = """This is a salary slip. """ + _RULES + """
{"employee": the person's name, "employer": the company,
 "month": "YYYY-MM" the slip is for, "pay_date": "YYYY-MM-DD" or null,
 "earnings": [{"label": string, "amount": number}],
 "deductions": [{"label": string, "amount": number}],
 "gross": total earnings, "total_deductions": number, "net": the net pay,
 "days_paid": number or null}
Take the month's own column, never the year-to-date column. A total is not one of the earnings or
deductions. Leave out PAN, UAN, employee number, PF number and bank account."""

TRAIN_PROMPT = """This is an Indian train ticket (reserved, or an unreserved UTS ticket; the print can be faint).
""" + _RULES + """
{"from": the station it starts at, "to": the station it goes to, "via": string or null,
 "journey_date": "YYYY-MM-DD", "departs": "HH:MM" or null, "booked_on": "YYYY-MM-DD" or null,
 "class": string, "train_no": string or null, "train_name": string or null,
 "pnr": the 10 digit PNR or null, "uts_no": the UTS number of an unreserved ticket or null,
 "coach": string or null, "seats": string or null,
 "adults": number or null, "children": number or null, "km": number or null,
 "fare": the total paid, a number}"""

PETROL_PROMPT = """This is the instrument panel of a scooter, motorcycle or car.
""" + _RULES + """
{"time": the clock on the panel as "HH:MM" or null,
 "trip": the digits of the TRIP reading exactly as shown, as a string, with the decimal point only if you see one,
 "trip_point": true if you clearly see a decimal point in it, else false,
 "odometer": the total km (ODO) as a string of digits, or null,
 "fuel_bars": how many blocks of the fuel gauge are lit, or null,
 "fuel_max": how many blocks the gauge has, lit and unlit, or null}
The fuel gauge is a row of small blocks beside a pump sign or between E and F, often low on the right side."""

_PROMPTS = {UPI: UPI_PROMPT, SALARY: SALARY_PROMPT, TRAIN: TRAIN_PROMPT, PETROL: PETROL_PROMPT}

# A ticket has a question of its own: the shop bill's one has some 20 keys, and a ticket fills six of them.
MOVIE_PROMPT = """This is a photo of an Indian cinema ticket or of its booking on a phone. Read it directly from the image.

<<<PHOTO_META>>><<<FEEDBACK>>>Reply with only one JSON object on one line, no commentary. Leave out every key that the photo does not show; never guess.
{"ticket": {"film": the film's name without its rating, "rating": such as "UA16+", "date": "YYYY-MM-DD" of the show, "time": "HH:MM" (24 hour) of the show,
  "screen": string, "seats": string, "tickets": number, "format": "2D", "3D" or "IMAX", "language": string, "booking_id": string},
 "merchant": the THEATRE with its place (never the film, never the booking app), "platform": the booking app,
 "items": [{"description": "<film> - <n> tickets", "qty": number, "rate": number, "amount": number}],
 "charges": [{"label": string, "amount": number}] (a convenience or booking fee), "discount": number, "tax_total": number,
 "total": number (the final amount, copied), "payment_method": "UPI", "Card", "Cash", "Bank" or "Wallet"}
"items" and the money keys only when the photo prints the money. Money is a plain number of rupees."""


def movie_category() -> dict | None:
    return _category(r"movie|cinema|film", r"entertain|leisure|fun")


# ---------------------------------------------------------------- answers

def _text(v, most: int = 120) -> str | None:
    v = " ".join(str(v).split()) if isinstance(v, (str, int)) and not isinstance(v, bool) else ""
    return v[:most] if v and v.lower() not in ("null", "none", "n/a", "-") else None


def _paise(v) -> int | None:
    if isinstance(v, str):
        v = F.money_value(v)
    if not isinstance(v, (int, float)) or isinstance(v, bool) or not 0 <= v < 1e8:
        return None
    return round(v * 100)


def _count(v, most: int) -> int | None:
    if isinstance(v, str) and v.strip().isdigit():
        v = int(v)
    return int(v) if isinstance(v, (int, float)) and not isinstance(v, bool) and 0 <= v <= most else None


def _digits(v, n: int) -> str | None:
    d = re.sub(r"\D", "", str(v or ""))
    return d if len(d) == n else None


def _date(v) -> str | None:
    return F.parse_date(v) if isinstance(v, str) and v else None


def _clock(v) -> str | None:
    from .parse import bill_clock
    return bill_clock(v)


def _near(text: str, value: str | None) -> bool:
    """The digits of `value` are in the OCR text too: two readings agree."""
    return bool(value) and value in re.sub(r"\D", "", text or "")


def printed(text: str, rupees: float) -> bool:
    """This amount stands in the words of the photo, with or without its paise."""
    whole, paise = f"{rupees:.2f}".split(".")
    return bool(re.search(rf"(?<![\d.]){whole}(?:\.{paise}){'?' if paise == '00' else ''}(?![\d.])", (text or "").replace(",", "")))


def upi(d: dict, text: str) -> dict:
    vpa = _text(d.get("upi_id"), 80)
    ref = _digits(d.get("ref"), 12)
    if not _near(text, ref):
        # The OCR's own 12 digits, when they are the only ones, beat the model's.
        found = {m for m in re.findall(r"(?<!\d)\d{12}(?!\d)", text or "")}
        ref = found.pop() if len(found) == 1 else ref
    remark = _text(d.get("remark"), 200)
    return {"payee": _text(d.get("payee")), "vpa": vpa if vpa and "@" in vpa else None, "ref": ref,
            "amount": _paise(d.get("amount")), "date": _date(d.get("date")), "time": _clock(d.get("time")),
            "app": _text(d.get("app"), 40), "status": _text(d.get("status"), 20), "remark": remark,
            "remark_is": ("item" if d.get("remark_is") == "item" else "note") if remark else None}


# Words that would put a number we never keep on a line of the slip.
_PRIVATE = re.compile(r"\b(?:pan|uan|account|a/c|acc|pf\s*no|esi\s*no|emp(?:loyee)?\s*(?:id|no|code))\b", re.I)
_TOTAL = re.compile(r"^(?:total|gross|net)\b", re.I)


def _lines(rows) -> list[dict]:
    out = []
    for r in rows if isinstance(rows, list) else []:
        if not isinstance(r, dict):
            continue
        label, amount = _text(r.get("label"), 60), _paise(r.get("amount"))
        if label and amount and not _TOTAL.match(label) and not _PRIVATE.search(label):
            out.append({"label": label, "amount": amount})
    return out[:40]


def salary(d: dict, text: str) -> dict:
    month = re.match(r"^(20\d\d)-(0[1-9]|1[0-2])", str(d.get("month") or ""))
    deductions = _lines(d.get("deductions"))
    gross, net, off = _paise(d.get("gross")), _paise(d.get("net")), _paise(d.get("total_deductions"))
    # The model likes to add this one up itself. When its lines explain gross
    # less net to the paisa, their sum is what the slip prints.
    taken = sum(x["amount"] for x in deductions)
    if gross and net and taken and gross - taken == net:
        off = taken
    return {"employee": _text(d.get("employee")), "employer": _text(d.get("employer")),
            "month": month.group(0) if month else None, "pay_date": _date(d.get("pay_date")),
            "earnings": _lines(d.get("earnings")), "deductions": deductions,
            "gross": gross, "total_deductions": off, "net": net, "days_paid": _count(d.get("days_paid"), 31)}


def train(d: dict, text: str) -> dict:
    return {"type": "train", "from": _text(d.get("from"), 60), "to": _text(d.get("to"), 60), "via": _text(d.get("via"), 60),
            "date": _date(d.get("journey_date")), "time": _clock(d.get("departs")), "booked_on": _date(d.get("booked_on")),
            "class": _text(d.get("class"), 40), "train_no": _digits(d.get("train_no"), 5), "train_name": _text(d.get("train_name"), 60),
            "pnr": _digits(d.get("pnr"), 10), "uts_no": _text(d.get("uts_no"), 20),
            "coach": _text(d.get("coach"), 10), "seats": _text(d.get("seats"), 40),
            "adults": _count(d.get("adults"), 20), "children": _count(d.get("children"), 20),
            "km": _count(d.get("km"), 5000), "fare": _paise(d.get("fare"))}


def _after(text: str, label: str, value: str) -> str | None:
    """What a slip prints after a label, on the same line."""
    m = re.search(rf"\b(?:{label})[^\S\n]*(?:\((?:rs|inr|₹|ltrs?|l)\.?\))?[^\S\n]*[:.\-]*[^\S\n]*(?:rs\.?|₹)?[^\S\n]*({value})", text, re.I)
    return m.group(1).strip() if m else None


_PUMP_NAME = re.compile(r"\b(?:fuels?|petrol\w*|filling|service\s*station|agenc(?:y|ies)|automobiles?|motors|traders|enterprises|energy)\b", re.I)


def pump_slip(text: str) -> dict | None:
    """A petrol pump's slip, from its words alone. Only when the litres times the
    price of one reach the total: three numbers that agree were read right. None
    sends the photo to the model, as any other bill."""
    if not is_pump_slip(text):
        return None
    number = r"\d[\d,]*\.?\d*"
    litres = _after(text, r"quantity|volume|qty|litres|liters", r"\d{1,3}\.\d{1,3}")
    rate = _after(text, r"unit\s*price|rate(?:\s*/\s*l(?:tr|itre)?)?|price", r"\d{2,3}\.\d{1,2}")
    total = next((v for v in (_after(text, p, number) for p in (r"net\s*amount", r"total\s*sale", r"sale\s*amount", r"total\s*amount", r"amount")) if v), None)
    if not (litres and rate and total):
        return None
    qty, each, paise = float(litres), float(rate), _paise(total)
    if not paise or abs(qty * each * 100 - paise) > 100:
        return None
    lines = [" ".join(x.split()) for x in text.splitlines()]
    # The head of the slip ends at its date. A stray ":" in the logo above the name does not end it.
    top = next((i for i, x in enumerate(lines) if re.search(r"\b(?:date|time|[mt]id|batch)\b", x, re.I)), len(lines))
    name = next((x.strip(" .,:;|-_'\"~") for x in lines[:top] if _PUMP_NAME.search(x) and not re.search(r"\d|\w\s*:\s*\w", x)), None)
    product = _after(text, "product|fuel(?:\\s*type)?", r"[A-Za-z][A-Za-z ]{2,20}")
    if not product:
        product = "Diesel" if re.search(r"\bdiesel\b", text, re.I) else "Petrol"
    how = _after(text, r"txn\s*type|payment\s*mode|paid\s*by", r"card|upi|cash|wallet")
    printed = _after(text, "date", r"\d{1,2}[-/.]\w{2,3}[-/.]\d{2,4}")
    # "CARD: ************1234 CHIP": the four digits after the stars, never a whole number.
    card = re.search(r"\bcard[^\S\n]*(?:no\.?)?[^\S\n]*[:;.][^\S\n]*(?=\S*[*x#]{4})[^\s\d]{4,}?(\d{4})(?!\d)", text, re.I)
    return {"merchant": _text(name), "date": _date(printed), "time": _clock(_after(text, "time", r"\d{1,2}:\d{2}(?::\d{2})?(?:\s*[AP]M)?")),
            "invoice_no": _after(text, r"(?:invoice|bill|receipt)\s*(?:no|number)", r"\w{3,20}"), "total": paise / 100,
            "payment_method": {"upi": "UPI"}.get((how or "").lower(), (how or "").capitalize()) or None,
            "items": [{"description": product.strip().capitalize(), "qty": qty, "unit": "L", "rate": each, "amount": paise / 100}],
            "fuel": {"pump": _after(text, r"pump\s*(?:no|id)?", r"\d{1,3}\b"), "nozzle": _after(text, r"nozzle\s*(?:no|id)?", r"\d{1,3}\b"),
                     **({"card": card.group(1)} if card else {})}}


def pump_line(text: str) -> dict | None:
    """The slip as the finished bill line, or None when the words do not prove it."""
    slip = pump_slip(text)
    if not slip:
        return None
    cat = _category(r"petrol|fuel", r"travel|transport")
    for i in slip["items"]:
        if cat:
            i["category"] = {**cat, "from": "bill"}
    return {**slip, "printed_total": slip["total"], "kind": BILL, "warnings": [], "confidence": 95, "method": "pump-slip", "category": cat}


def movie(d: dict) -> dict:
    return {"type": "movie", "film": _text(d.get("film")), "rating": _text(d.get("rating"), 10), "date": _date(d.get("date")),
            "time": _clock(d.get("time")), "screen": _text(d.get("screen"), 40), "seats": _text(d.get("seats"), 80),
            "tickets": _count(d.get("tickets"), 50), "format": _text(d.get("format"), 20),
            "language": _text(d.get("language"), 30), "booking_id": _text(d.get("booking_id"), 40)}


def petrol(d: dict, text: str) -> dict:
    """The trip in tenths of a km. A trip meter shows one decimal, and its point
    is easy to miss: without it the value is kept as read, marked not sure."""
    raw = re.sub(r"[^\d.]", "", str(d.get("trip") or ""))
    tenths, sure = None, False
    if re.fullmatch(r"\d{1,4}\.\d", raw):
        tenths, sure = int(raw.replace(".", "")), d.get("trip_point") is True
    elif re.fullmatch(r"\d{1,5}", raw):
        tenths = int(raw)
    bars, most = _count(d.get("fuel_bars"), 20), _count(d.get("fuel_max"), 20)
    if bars is not None and most is not None and bars > most:
        bars = most = None
    odo = re.sub(r"\D", "", str(d.get("odometer") or ""))
    return {"time": _clock(d.get("time")), "trip_tenths": tenths, "trip_sure": sure,
            "odometer_km": int(odo) if 0 < len(odo) <= 6 else None, "fuel_bars": bars, "fuel_max": most}


NO_DASHBOARD = "no dashboard was found in this photo"

# Four named sides: of a bare list of four, one model gives y first and another x first.
DISPLAY_PROMPT = """Find the small LCD screen of the instrument panel: the lit display with the digits and the fuel
gauge. Reply with only JSON: {"left": x, "top": y, "right": x, "bottom": y}, its four sides as whole numbers
from 0 to 1000, where 0 is the left or top side of the photo and 1000 its right or bottom side."""


def no_dashboard(line: dict) -> bool:
    """Nothing of a dashboard was read. The time alone says nothing: it can be the camera's."""
    t = line.get("trip") or {}
    return all(t.get(k) is None for k in ("trip_tenths", "odometer_km", "fuel_bars"))


def display(image, model: str, on_chunk=None) -> list:
    """The display cut out of the photo and enlarged, in two sizes, or []. It is a small part of
    the photo: in the whole one the clock and the fuel blocks are too small to read."""
    data, size = llm._encode(image, 768, 500_000)
    said = llm.generate_json(model, DISPLAY_PROMPT, images=[data], image_sizes=[size], num_predict=200, retries=0,
                            kind="display", think=False, on_chunk=on_chunk)
    box = [said.get(k) for k in ("top", "left", "bottom", "right")]
    if not (all(isinstance(v, (int, float)) and 0 <= v <= 1000 for v in box)):
        return []
    y1, x1, y2, x2 = box
    if not (30 <= y2 - y1 <= 900 and 30 <= x2 - x1 <= 900):
        return []
    import cv2

    h, w = image.shape[:2]
    out = []
    for room in (80, 110):  # the box is rough
        cut = image[int(max(0, y1 - room) * h / 1000):int(min(1000, y2 + room) * h / 1000),
                    int(max(0, x1 - room) * w / 1000):int(min(1000, x2 + room) * w / 1000)]
        scale = 900 / cut.shape[1]
        out.append(cv2.resize(cut, None, fx=scale, fy=scale, interpolation=cv2.INTER_CUBIC) if scale > 1 else cut)
    return out


def agreed(looks: list[dict]) -> dict:
    """What every look at the display says the same. Worn digits read differently at
    another size, and an empty field is better than a wrong one. The trip is kept
    from the first look, marked not sure."""
    first = looks[0]
    out = {k: v if all(x.get(k) == v for x in looks) else None for k, v in first.items()}
    if out.get("trip") is None and first.get("trip"):
        out.update(trip=first["trip"], trip_point=False)
    return out


def read(kind: str, image, text: str, model: str, source: str, on_chunk=None) -> dict:
    """One photo of `kind`, as the bill line the server stores."""
    if image is None:
        raise llm.no_answer(model, source)
    reply = {}
    if kind == PETROL:
        looks = []
        for close in display(image, model, on_chunk):
            data, size = llm._encode(close)
            looks.append(llm.generate_json(model, _PROMPTS[kind], images=[data], image_sizes=[size], num_predict=400,
                                           retries=0, on_chunk=on_chunk, think=False))
        reply = agreed(looks) if looks and all(looks) else {}
    if not reply or (kind == PETROL and not reply.get("trip")):
        data, size = llm._encode(image)
        reply = llm.generate_json(model, _PROMPTS[kind], images=[data], image_sizes=[size], on_chunk=on_chunk)
    if not reply:
        raise llm.no_answer(model, source)
    out: dict = {"kind": kind, "items": [], "warnings": [], "confidence": 80, "method": "kind-" + kind}
    rupees = lambda p: None if p is None else p / 100                      # noqa: E731
    if kind == UPI:
        u = upi(reply, text)
        out.update(upi=u, merchant=u["payee"] or u["vpa"], date=u["date"], time=u["time"], total=rupees(u["amount"]),
                   payment_method="UPI")
        if u["remark_is"] == "item" and u["amount"]:
            out["items"] = [{"description": u["remark"], "amount": rupees(u["amount"])}]
        if not u["ref"]:
            out["warnings"].append("the UPI transaction ID could not be read")
        if u["amount"] is None:
            out["warnings"].append("no grand total could be read")
        if u["status"] and u["status"].lower().startswith("fail"):
            out["warnings"].append("this payment failed")
    elif kind == SALARY:
        s = salary(reply, text)
        out.update(salary=s, merchant=s["employer"], date=s["pay_date"])
        if s["net"] is None:
            out["warnings"].append("the net pay could not be read")
    elif kind == TRAIN:
        t = train(reply, text)
        # An unreserved ticket is bought on the day; a reserved one weeks before.
        paid = t["booked_on"] or (t["date"] if not t["pnr"] else None)
        out.update(ticket=t, merchant="Indian Railways", date=paid, total=rupees(t["fare"]), category=_train_category())
        if t["fare"] is None:
            out["warnings"].append("no grand total could be read")
    else:
        p = petrol(reply, text)
        out.update(trip=p, merchant=None, time=p["time"])
        if no_dashboard(out):
            out["warnings"].append(NO_DASHBOARD)
        elif p["trip_tenths"] is None:
            out["warnings"].append("the trip distance could not be read")
        elif not p["trip_sure"]:
            out["warnings"].append("the decimal point of the trip distance is not clear")
    out["warnings"].extend(_missing(kind, out))
    return out


def _category(sub_words: str, name_words: str) -> dict | None:
    """The user's own category whose subcategory (else name) has one of these words."""
    for name, subs in llm.CATEGORIES.items():
        for sub in subs:
            if re.search(rf"\b(?:{sub_words})", sub, re.I):
                return {"category": name, "subcategory": sub}
    return next(({"category": n, "subcategory": ""} for n in llm.CATEGORIES if re.search(name_words, n, re.I)), None)


def _train_category() -> dict | None:
    return _category("train|rail", "travel|transport")


def _missing(kind: str, out: dict) -> list[str]:
    if kind == TRAIN and not (out["ticket"]["from"] and out["ticket"]["to"]):
        return ["the stations could not be read"]
    return []
