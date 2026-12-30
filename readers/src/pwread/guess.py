"""Guess a category for payments that have none, with the local model.

Ported from the Omarchy widget's txdb/cashew_guess.py (read-only source), which
learned these the hard way: gemma4:e2b (qwen2.5:3b echoed the prompt's own
section labels back), thinking ON, 8 rows a batch, a 3000-token budget, and a
reply cut off while thinking is split in two rather than asked again.

Changed for Pennywise 2.0:
- the request comes on stdin from the server ({"t": "guess", ...}) and one line
  goes out per finished batch, so the server saves each batch as it finishes;
- the category list is the vault's own (money out / money in), and the examples
  are the owner's own past choices;
- only the home network: the user's own model server when it is free (home_llm.py), else
  llm.OLLAMA_URL, a literal 127.0.0.1 address;
- nothing is logged: no prompt, no reply, no row text.

The server checks every answer again against the real category ids; this module
only drops what can never be right (an unknown name, the wrong sign)."""
from __future__ import annotations

import datetime
import json
import re
import sys
import time
import urllib.error
import urllib.request

from . import home_llm, llm
from .meta import meal_period

MODEL = llm.DEFAULT_VISION_MODEL
BATCH = 8
TIMEOUT = 300
NUM_PREDICT = 3000
CAPPED_NUM_PREDICT = 6000
FIELD_MAX = 200
TAUGHT_MAX = 40
MAX_ROWS = 200
REASON_MAX = 120
HISTORY_MAX = 8

# The icons the app can draw (web/src/lib/p2/catIconNodes.json; a test keeps them the same).
ICONS = frozenset(
    (
        "alarm-clock-check anchor app-window apple armchair arrow-down-left arrow-left-right "
        "arrow-up-right award baby badge-check badge-indian-rupee badge-percent banknote "
        "banknote-arrow-down banknote-arrow-up bed-double beef bell biceps-flexed bird blocks book-open "
        "bookmark bot briefcase briefcase-business brush-cleaning building building-complex bus "
        "calculator calendar-check calendar-clock calendar-days calendar-sync camera car car-front "
        "car-taxi-front cat chart-candlestick chart-line chart-no-axes-combined chef-hat circle-check "
        "circle-dollar-sign circle-ellipsis circle-plus circle-question-mark clapperboard "
        "clock-exclamation-point cloud coffee cog coins compass cookie cooking-pot credit-card croissant "
        "cross dog droplets dumbbell egg-fried face-slightly-smiling feather file-check file-spreadsheet "
        "file-text film fish flag flame flame-kindling flask-conical flower-2 footprints fuel gamepad-2 "
        "gauge gavel gem gift glasses globe graduation-cap hammer hand-coins hand-heart hand-helping "
        "handshake headphones heart heart-handshake heart-pulse hospital hourglass house house-plug "
        "ice-cream-cone key key-round lamp landmark laptop laptop-minimal layers layout-grid leaf "
        "library lightbulb lock lock-keyhole luggage magnet map map-pin medal message-circle-heart "
        "microscope milestone milk moon mountain newspaper package paintbrush palette party-popper "
        "percent person-cycling piggy-bank pill pizza plane play plug puzzle qr-code radio "
        "receipt-indian-rupee receipt-text repeat repeat-2 ribbon rocket rotate-ccw rotate-ccw-clock "
        "route sandwich satellite-dish scale school scissors scroll shield shield-check "
        "shield-exclamation-point shield-plus ship shirt shopping-bag shopping-basket shopping-cart "
        "shovel shower-head smartphone smartphone-nfc snowflake sofa soup sparkles split spray-can "
        "square-letter-p stamp star stethoscope store sun syringe tag tent ticket tickets-plane "
        "train-front tree-pine trending-up trophy truck umbrella umbrella-off undo-2 users utensils "
        "vault volleyball wallet wallet-cards watch wheat wifi wrench zap zap-off "
    ).split()
)

SYSTEM = (
    "You label Indian bank payments (UPI, cards, net banking). For each numbered row choose ONE "
    "category and, if it fits, one subcategory, from THESE lists only. A money-out row must use a "
    "category from the \"Money out\" list; a money-in row one from the \"Money in\" list. "
    "\"Money out\" and \"Money in\" are only section labels, never answers. "
    "A UPI payment to or from a person (a personal name, no shop) is about what the UPI remark or "
    "my note says. With neither, look at \"earlier\" (other payments with the same payee, and the "
    "category I gave them), then at the amount, the day and the time: when they fit one category "
    "well, give it; when they do not, answer \"\". Use the bank text, the payee, the UPI remark, "
    "my note (written by the owner: trust it) and the bill (the itemised receipt for this very "
    "payment: the strongest clue). For a meal, use the time on the bill. "
    "When my note or the remark says what was bought, that decides, even when the shop name says otherwise. "
    "Never give a category listed after \"not\". "
    "For each answer add \"why\": one short sentence (12 words or fewer) that names the clue you used. "
    "If you are not sure, answer \"\" for the category. Never invent a category in \"category\" or \"subcategory\". "
    "When no listed subcategory fits well, you may add \"new\": a better place for this kind of payment, "
    "{\"category\": a listed category to put it under, or a new top category when none is close, "
    "\"subcategory\": the new subcategory (always give one, also under a new top category), "
    "\"icon\": the subcategory's icon, \"category_icon\": the new top category's icon (only for a new one)}. "
    "Icons are words from the icon list only. Name it the way the lists name things: short, plain words, "
    "a capital first letter, no bank or shop names, no dates, no amounts. When a listed name is close, use it "
    "instead of a new one. Never suggest a name listed after \"not\". Give \"new\" only when it is clearly better. "
    "When no listed category truly fits, answer \"\" for the category and give \"new\": a wrong category is worse than none. "
    "Never pick a category only because one word of the note or the bank text is in its name. "
    "Money put into my own account (opening a savings account, a deposit, FD, RD, a wallet top-up) is "
    "savings or a transfer of mine, never a purchase or a course."
)

_OBJ = re.compile(r"\{.*\}", re.S)


class GuessError(Exception):
    """A batch failed in a way a second try can fix."""


class Capped(GuessError):
    """The model used the whole budget thinking and gave no answer."""


def out(**kw) -> None:
    sys.stdout.write(json.dumps(kw, ensure_ascii=False, separators=(",", ":")) + "\n")
    sys.stdout.flush()


def clip(v, n: int = FIELD_MAX) -> str:
    return " ".join(str(v or "").split())[:n]


def extract_json(text: str) -> dict:
    if not text:
        return {}
    m = _OBJ.search(text)
    for c in (text.strip(), m.group(0) if m else ""):
        if not c:
            continue
        try:
            v = json.loads(c)
        except (ValueError, TypeError):
            continue
        if isinstance(v, dict):
            return v
    return {}


def fits(kind: str, money_out: bool) -> bool:
    return (kind == "expense") == money_out


def category_lines(categories: list[dict], money_out: bool) -> str:
    lines = []
    for c in categories:
        if fits(c.get("type", "expense"), money_out):
            subs = ", ".join(c.get("subcategories") or [])
            lines.append(f"{c['name']}: {subs}" if subs else c["name"])
    return "\n".join(lines)


def bill_text(bill) -> str:
    if not isinstance(bill, dict):
        return ""
    bits = []
    if bill.get("merchant"):
        bits.append(f'shop "{clip(bill["merchant"])}"')
    if bill.get("time"):
        meal = meal_period(str(bill["time"])) or ""
        bits.append(f"at {clip(bill['time'], 8)}" + (f" ({meal} time)" if meal else ""))
    items = [clip(i, 60) for i in (bill.get("items") or [])[:12] if clip(i)]
    if items:
        bits.append("items: " + "; ".join(items))
    return ("bill: " + ", ".join(bits)) if bits else ""


def history_text(history) -> str:
    """The payee's other payments, newest first, with what the owner called them."""
    bits = []
    for h in (history or [])[:HISTORY_MAX]:
        if not isinstance(h, dict):
            continue
        amount = int(h.get("amount_minor") or 0)
        bit = f"{clip(h.get('on'), 10)} {'out' if amount < 0 else 'in'} Rs {abs(amount) / 100:.2f}"
        if h.get("category"):
            bit += f" = {clip(h['category'], 80)}"
        if h.get("note"):
            bit += f' ("{clip(h["note"], 60)}")'
        bits.append(bit)
    return ("earlier: " + "; ".join(bits)) if bits else ""


def when_text(row: dict) -> str:
    """ "Saturday 2026-12-05, 21:14 (dinner time)": the time only when a photo shows it."""
    try:
        day = datetime.date.fromisoformat(str(row.get("on") or "")[:10])
    except ValueError:
        return ""
    text = f"on {day:%A} {day.isoformat()}"
    if row.get("time"):
        meal = meal_period(str(row["time"])) or ""
        text += f", {clip(row['time'], 8)}" + (f" ({meal} time)" if meal else "")
    return text


def row_line(n: int, row: dict) -> str:
    amount = int(row.get("amount_minor") or 0)
    parts = [f"{n}. {'MONEY OUT' if amount < 0 else 'MONEY IN'} Rs {abs(amount) / 100:.2f}"]
    for key, label in (("note", "MY NOTE"), ("remark", "UPI remark"), ("text", "bank text"), ("payee", "payee"), ("upi", "UPI ID")):
        v = clip(row.get(key))
        if v:
            parts.append(f'{label}: "{v}"')
    b = bill_text(row.get("bill"))
    if b:
        parts.append(b)
    if row.get("account"):
        parts.append(f"from my {clip(str(row['account']).replace('_', ' '), 20)} account" if amount < 0 else f"into my {clip(str(row['account']).replace('_', ' '), 20)} account")
    if row.get("rail") and row["rail"] != "unknown":
        parts.append(f"paid by {clip(row['rail'], 20)}")
    for extra in (when_text(row), history_text(row.get("history"))):
        if extra:
            parts.append(extra)
    # The category it has now ("now") is left out: told of it, the model only repeats it.
    if row.get("not"):
        parts.append("not: " + "; ".join(clip(n, 80) for n in row["not"][-5:]))
    return " | ".join(parts)


def taught_lines(taught) -> str:
    out_ = []
    for t in (taught or [])[:TAUGHT_MAX]:
        if isinstance(t, dict) and t.get("text") and t.get("category"):
            sub = t.get("subcategory") or ""
            out_.append(f'"{clip(t["text"], 80)}" -> {t["category"]}' + (f" / {sub}" if sub else ""))
    return "\n".join(out_)


def build_prompt(rows: list[dict], categories: list[dict], taught=None) -> str:
    parts = [SYSTEM, "", "Money out (category: subcategories):", category_lines(categories, True),
             "", "Money in (category: subcategories):", category_lines(categories, False)]
    shots = taught_lines(taught)
    if shots:
        parts += ["", "Payments the owner already labelled:", shots]
    parts += ["", "Icon list (for \"new\"): " + " ".join(sorted(ICONS))]
    parts += ["", "Rows:"] + [row_line(i + 1, r) for i, r in enumerate(rows)]
    parts += ["", 'Reply with JSON only: {"results":[{"i":<row number>,"category":"...","subcategory":"...","why":"...","new":null}]}',
              "One result for each row."]
    return "\n".join(parts)


def validate(row: dict, category, subcategory, categories: list[dict]) -> tuple[str, str]:
    cat = clip(category, 80)
    sub = clip(subcategory, 80)
    by_name = {c["name"].lower(): c for c in categories}
    c = by_name.get(cat.lower())
    if not c or not fits(c.get("type", "expense"), int(row.get("amount_minor") or 0) < 0):
        return "", ""
    subs = {s.lower(): s for s in c.get("subcategories") or []}
    return c["name"], subs.get(sub.lower(), "")


_ICON = re.compile(r"^[a-z0-9-]{1,30}$")


def suggestion(it, categories: list[dict], money_out: bool) -> dict | None:
    """A new subcategory, under a listed category or under a new top category, with icon words. None when
    it only names one that is there already."""
    n = it.get("new") if isinstance(it, dict) else None
    if not isinstance(n, dict):
        return None
    cat, sub = clip(n.get("category"), 40), clip(n.get("subcategory"), 40)
    icon = clip(n.get("icon"), 30).lower().replace(" ", "-")
    top_icon = clip(n.get("category_icon"), 30).lower().replace(" ", "-")
    if not cat:
        return None
    by_name = {c["name"].lower(): c for c in categories}
    c = by_name.get(cat.lower())
    if c is not None:
        if not fits(c.get("type", "expense"), money_out) or not sub:
            return None
        if sub.lower() in {x.lower() for x in c.get("subcategories") or []}:
            return None
        cat = c["name"]
    elif sub.lower() == cat.lower():
        sub = ""
    out_ = {"category": cat, "subcategory": sub, "parent": c is not None, "icon": icon if icon in ICONS else ""}
    if c is None:
        out_["category_icon"] = top_icon if top_icon in ICONS else ""
    return out_


def reason(text) -> str:
    """The model's own words, one line, cut at a word."""
    t = clip(text if isinstance(text, str) else "", REASON_MAX + 1)
    return t if len(t) <= REASON_MAX else t[:REASON_MAX].rsplit(" ", 1)[0] + "…"


def parse_results(text: str, rows: list[dict], categories: list[dict]) -> list[dict]:
    data = extract_json(text)
    items = data.get("results")
    if not isinstance(items, list):
        raise GuessError("no results list")
    by_i = {}
    for it in items:
        if isinstance(it, dict):
            try:
                by_i[int(it.get("i"))] = it
            except (TypeError, ValueError):
                continue
    if not by_i:
        raise GuessError("no usable rows")
    res = []
    for n, row in enumerate(rows, 1):
        it = by_i.get(n) or {}
        cat, sub = validate(row, it.get("category"), it.get("subcategory"), categories)
        new = suggestion(it, categories, int(row.get("amount_minor") or 0) < 0)
        if not cat and not new and isinstance(it.get("category"), str) and it["category"].strip():
            # A name that is not in the list ("Savings"): the model means a new one.
            new = suggestion({"new": {"category": it.get("category"), "subcategory": it.get("subcategory"),
                                      "icon": it.get("icon")}}, categories, int(row.get("amount_minor") or 0) < 0)
        res.append({"id": row.get("id"), "category": cat, "subcategory": sub, "reason": reason(it.get("why")),
                    **({"suggest": new} if new else {})})
    return res


ON_TEXT = None  # is told each piece of the answer as the model writes it


def tell(piece: str) -> None:
    if ON_TEXT is not None:
        ON_TEXT(piece)


_answered_by = MODEL
NO_MODEL = "No model is free: not the server at home, and not Ollama on this computer."


def generate(prompt: str, num_predict: int = NUM_PREDICT) -> str:
    global _answered_by
    started = time.monotonic()
    wait = [0.0]

    def begins(m: str) -> None:
        wait[0] = time.monotonic() - started
        llm.tell_state("prompt", model=m, home=True)

    home = home_llm.answer(prompt, num_predict=num_predict, on_start=begins, on_text=lambda _k, piece: tell(piece))
    if home is not None:
        text = home["text"].strip()
        results = extract_json(text).get("results")
        ok = isinstance(results, list) and bool(results) and not home["capped"]
        llm.tell_timing("guess", home["model"], time.monotonic() - started - wait[0], home["stats"], ok=ok, wait=wait[0], said=text)
        if ok:  # else the local model answers: the same question gives the same bad answer
            _answered_by = home["model"]
            return text
    if not reachable():
        raise RuntimeError(NO_MODEL)
    if not llm.LOCAL:
        raise RuntimeError(NO_MODEL)
    _answered_by = MODEL
    payload = {"model": MODEL, "prompt": prompt, "format": "json", "stream": True,
               "options": {"temperature": 0, "num_predict": num_predict}}
    if llm.thinks(MODEL):
        payload["think"] = llm.THINK
    req = urllib.request.Request(f"{llm.OLLAMA_URL}/api/generate", data=json.dumps(payload).encode(),
                                 headers={"Content-Type": "application/json"})
    answer, reason, stats = [], "", {}
    wait[0] = time.monotonic() - started
    llm.tell_state("prompt", model=MODEL, home=False, why=home_llm.why)
    started = time.monotonic()
    try:
        with urllib.request.urlopen(req, timeout=TIMEOUT) as resp:
            for raw in resp:
                raw = raw.strip()
                if not raw:
                    continue
                chunk = json.loads(raw.decode("utf-8"))
                if chunk.get("response"):
                    answer.append(chunk["response"])
                    tell(chunk["response"])
                if chunk.get("done"):
                    reason = chunk.get("done_reason") or ""
                    stats = chunk
    except urllib.error.HTTPError as e:
        raise RuntimeError(f"the model {MODEL} is not installed" if e.code in (400, 404) else f"Ollama answered {e.code}")
    except (TimeoutError, OSError, ValueError) as e:
        llm.tell_timing("guess", MODEL, time.monotonic() - started, stats, ok=False)
        raise GuessError(type(e).__name__)
    text = "".join(answer)
    llm.tell_timing("guess", MODEL, time.monotonic() - started, stats, ok=bool(text.strip()), wait=wait[0], why=home_llm.why, said=text)
    if not text.strip() and reason == "length":
        raise Capped("thinking used the whole budget")
    return text


def reachable() -> bool:
    """Ollama on this computer answers."""
    try:
        with urllib.request.urlopen(f"{llm.OLLAMA_URL}/api/tags", timeout=5):
            return True
    except urllib.error.HTTPError:
        return True
    except (OSError, ValueError):
        return False


def guess_batch(rows, categories, taught, gen=generate) -> list[dict]:
    """The answers. A row the model failed on is not in them: the server asks about it
    again later, where an empty category says "looked at, no clue"."""
    prompt = build_prompt(rows, categories, taught)
    last = None
    for _ in range(2):
        try:
            return parse_results(gen(prompt), rows, categories)
        except Capped as e:
            last = e
            break
        except GuessError as e:
            last = e
    if isinstance(last, Capped) and len(rows) > 1:
        half = (len(rows) + 1) // 2
        res = []
        for part in (rows[:half], rows[half:]):
            try:
                res += parse_results(gen(build_prompt(part, categories, taught), CAPPED_NUM_PREDICT), part, categories)
            except GuessError:
                continue
        return res
    return []


def ready() -> bool:
    return home_llm.up() or reachable()


def run(req: dict, gen=generate, check=ready) -> int:
    rows = [r for r in (req.get("rows") or []) if isinstance(r, dict) and r.get("id")][:MAX_ROWS]
    categories = [c for c in (req.get("categories") or []) if isinstance(c, dict) and c.get("name")]
    taught = req.get("taught") or []
    if not rows:
        out(t="done", done=0, total=0, model=MODEL)
        return 0
    if not check():
        out(t="error", msg=NO_MODEL)
        return 1
    started = time.monotonic()
    done = failed = 0
    for i in range(0, len(rows), BATCH):
        batch = rows[i:i + BATCH]
        try:
            res = guess_batch(batch, categories, taught, gen)
        except RuntimeError as e:
            out(t="error", msg=str(e))
            return 1
        done += len(batch)
        failed += len(batch) - len(res)
        out(t="guess", results=res, done=done, total=len(rows), model=_answered_by)
    out(t="done", done=done, total=len(rows), failed=failed, model=_answered_by, seconds=round(time.monotonic() - started, 1))
    return 0
