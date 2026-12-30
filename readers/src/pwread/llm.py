"""A local LLM, as one more candidate method — never a requirement.

This is methods C4/C5 of the plan's Stage C bake-off: a text model cleaning
up the OCR output, and a vision model reading the photo directly. Both are
measured in the same `bench` table as the deterministic methods, on the same
ten bills, and neither becomes the default unless it actually wins there.

The one hard rule, non-negotiable: **nothing leaves the house.** A call goes
to the user's own model server on the home network when that is free (the
user's decision of 2026-12-25; see home_llm.py, which accepts only a private
address), else to Ollama on this machine. `OLLAMA_URL` is a literal loopback address, not read from an
environment variable, so a stray `OLLAMA_HOST` in the shell can never point
this at a network endpoint. The single network action anywhere in this
feature is the one-off `ollama pull` of the model weights — a download, not
an upload — and that happens from the command line, never from this module.

The calls here never raise: `generate_json` gives {} when there is no
usable answer, so a bench run still produces a table for the methods that
don't need an LLM. The PARSE layer is what refuses to go on: a bill whose
model call gave nothing raises `ReadFailed` (see parse.parse_page_llm), so
a reading made without the model is never saved as if it were one.
"""
from __future__ import annotations

import base64
import json
import math
import os
import re
import sys
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path

import cv2
import numpy as np

from . import home_llm
from .meta import meal_period, prompt_context

# Deliberately not "localhost" (which can resolve over the network on a
# misconfigured system) and deliberately not read from the environment.
OLLAMA_URL = "http://127.0.0.1:11434"
LOCAL = True  # may this computer do the work (tune.py)
THINK = True
CONNECT_TIMEOUT = 5

TEXT_MODEL = "qwen2.5:3b"
VISION_MODEL = "granite3.2-vision:2b"
VISION_MODEL_ALT = "qwen2.5vl:3b"
# The default bill reader AND bill classifier (method "H-vision-llm-gemma";
# the method keeps its old name so the widget's Reparse button keeps
# working). It was gemma3n:e2b until that model was removed from this laptop
# on 2026-11-11; the user chose gemma4:e2b to replace it (smaller than
# gemma3n:e2b, reads images, runs on this CPU). It is a "thinking" model,
# and the user chose accuracy over speed: thinking stays ON (see thinks()).
# Ollama keeps the reasoning in its own "thinking" field and the final
# answer in "response" (_call only ever reads "response"), so thinking text
# never lands inside the JSON we parse - the earlier empty-reply bug was not
# the two getting mixed, it was NUM_PREDICT/CLASSIFY_NUM_PREDICT being too
# small: the reasoning alone used up the whole token budget and left
# nothing for the answer. The fix is a bigger budget and more time, not
# turning thinking off.
DEFAULT_VISION_MODEL = "gemma4:e2b"
VISION_MODEL_GEMMA = DEFAULT_VISION_MODEL      # old name, kept for callers

# How long Ollama keeps the model in memory after a call. Env RECEIPT_KEEP_ALIVE overrides.
KEEP_ALIVE = os.environ.get("RECEIPT_KEEP_ALIVE", "30m")

# One model call may take this long (seconds) before it counts as "no answer".
# CPU-only inference with thinking on: a gemma4:e2b read of a long,
# many-item bill can run many minutes. The user is fine with that in trade
# for accuracy, so the ceiling is generous rather than tight.
READ_TIMEOUT = 1800
# How many tokens the reading call may generate (see generate_json). With
# thinking on this has to cover the hidden reasoning AND the JSON answer,
# not just the answer - a 37-item bill's reasoning alone can run long.
NUM_PREDICT = 6000
# The classify call has no image and a short reply, but thinking through 24
# categories still costs real tokens; 64 (right for thinking-off) starved
# the answer every time. Enough for a few paragraphs of reasoning plus the
# one-line JSON pick.
CLASSIFY_NUM_PREDICT = 2200
# Context window per call: what the request needs, never more than this.
# Raised alongside NUM_PREDICT: a read now budgets for up to NUM_PREDICT
# generated tokens, which the old 8192 cap could not hold alongside a photo.
NUM_CTX_CAP = 16384
NUM_CTX_MIN = 2048
# The photo is scaled down to this width before it goes to a vision model.
# A setting, not a constant of nature: the benchmark compared 1200 and 896.
MAX_WIDTH = int(os.environ.get("RECEIPT_VISION_MAX_WIDTH") or 896)
# And to at most this many pixels (0 = no limit). A tall bill at 896 px wide is
# still ~2 megapixels, and Qwen2.5-VL spends one token per 28x28 patch of it.
MAX_PIXELS = int(os.environ.get("RECEIPT_VISION_MAX_PIXELS") or 0)


class ReadFailed(RuntimeError):
    """The model gave no usable reading of a bill. Nothing may be saved."""


def log(message: str, on_chunk=None) -> None:
    """A notice for whoever watches the run: the live output box when there
    is one (on_chunk), else stderr."""
    if on_chunk is not None:
        on_chunk(f"\n[{message}]\n")
    else:
        print(f"[llm] {message}", file=sys.stderr, flush=True)

# Pennywise 2.0: the category list comes from the server in the read request
# (pwread.run sets CATEGORY_KINDS and CATEGORIES); no file is read.
CASHEW_CATEGORIES_FILE = Path("/nonexistent/pennywise-categories.json")


def load_category_kinds(path: Path | None = None) -> dict[str, tuple[str, list[str]]]:
    """{category: (type, [subcategories])} for EVERY Cashew category, in file
    order; type is "expense", "income" or "balance". {} if unreadable."""
    try:
        raw = json.loads(Path(path or CASHEW_CATEGORIES_FILE).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    out: dict[str, tuple[str, list[str]]] = {}
    for c in raw if isinstance(raw, list) else []:
        if not isinstance(c, dict) or not c.get("name"):
            continue
        out[c["name"]] = (str(c.get("type") or ""), [str(x) for x in c.get("subcategories") or []])
    return out


def load_categories(path: Path | None = None) -> dict[str, list[str]]:
    """{category: [subcategories]} a bill may be filed under: every category,
    expense, balance (Balance Correction, Uncategorized) and income (a refund
    or cashback bill). {} if unreadable."""
    return {name: subs for name, (_kind, subs) in load_category_kinds(path).items()}


CATEGORY_KINDS: dict[str, tuple[str, list[str]]] = load_category_kinds()
CATEGORIES: dict[str, list[str]] = {n: s for n, (_k, s) in CATEGORY_KINDS.items()}


def category_lines(categories: dict[str, list[str]] | None = None,
                   kinds: dict[str, tuple[str, list[str]]] | None = None) -> str:
    """One "Category: sub, sub" line each. Grouped as expense first, then
    the balance ones, then income (marked: refunds and cashback only)."""
    cats = CATEGORIES if categories is None else categories
    kind_of = {n: k for n, (k, _s) in (CATEGORY_KINDS if kinds is None else kinds).items()}

    def line(name):
        subs = cats[name]
        return f"{name}: {', '.join(subs)}" if subs else f"{name}:"
    expense = [n for n in cats if kind_of.get(n, "expense") == "expense"]
    balance = [n for n in cats if kind_of.get(n) == "balance"]
    income = [n for n in cats if kind_of.get(n) == "income"]
    out = [line(n) for n in expense + balance]
    if income:
        out.append("Income (only for a refund, cashback or money received):")
        out += [line(n) for n in income]
    return "\n".join(out)


def valid_category(category, subcategory, categories: dict[str, list[str]] | None = None) -> dict | None:
    """The model's pick if it names a real category; None otherwise.

    A subcategory that does not belong to the category is dropped, but the
    category stays (subcategory ""). A model that gives a subcategory's name
    as the category ("Delivery") gets the one category that owns it."""
    cats = CATEGORIES if categories is None else categories
    if not isinstance(category, str) or not category.strip():
        return None
    wanted = category.strip().lower()
    name = next((c for c in cats if c.lower() == wanted), None)
    if name is None:
        owners = [c for c, subs in cats.items() if any(s.lower() == wanted for s in subs)]
        if len(owners) != 1:
            return None
        name, subcategory = owners[0], category
    sub = ""
    if isinstance(subcategory, str):
        sub = next((s for s in cats[name] if s.lower() == subcategory.strip().lower()), "")
    return {"category": name, "subcategory": sub}


_SCHEMA_BASE = """Reply with nothing but a single JSON object, no markdown fences, no commentary,
with exactly these keys and no others (null for anything you cannot read; never guess):

{
  "merchant": string or null,
  "platform": "Swiggy","Amazon",... if this is an app order screen, else null,
  "order_id": string or null,
  "delivery_date": "YYYY-MM-DD" after "Arriving/Delivery by" or null,
  "printed_date": "YYYY-MM-DD" or null,
  "printed_time": "HH:MM" (24 hour) or null,
  "items": [{"description": string, "qty": number or null, "unit": string or null,
             "rate": number or null, "gst_rate": number or null, "amount": number,
             "original": number or null}],
  "item_total": number or null,
  "charges": [{"label": string, "amount": number, "original": number or null, "waived": true or false}],
  "discount": number or null,
  "tax_total": number or null,
  "taxes": [{"rate": number, "taxable": number, "cgst": number, "sgst": number, "igst": number, "cess": number}],
  "round_off": number or null,
  "total": number or null,
  "payment_method": "UPI","Card","Cash","Bank","Wallet" or null,
  "saved": number or null,
  "tax_mode": "inclusive" or "additive",
  "is_cart": true or false
}

Rules.
- "total" is COPIED from whichever line is clearly the final amount ("Paid Via ...", "Grand
  Total", "Total Amount", "Net Amt", "Amount Payable", "To Pay", "Total Bill"), never added up
  and never computed from item_total + charges + tax. That printed total line is never also
  listed as one of the "charges".
- Never read a GSTIN, invoice/order/booking/transaction id, phone number or card number as an
  amount: a real money figure sits beside a currency mark (₹/Rs/INR) or a Total/Payable/Paid
  label, an id does not.
- "item_total" is the sum of the items BEFORE charges: "Item Total" / "Sub Total" / "Taxable".
  Item amounts are copied as printed; do not change numbers to make them agree.
- "items" holds only things that were bought. A line that adds them up ("Item Total Amount",
  "Sub Total", "Net Amount", "Total Qty") is never an item, even on a bill with one item.
- "charges" lists every extra amount added on top of the items that is neither tax nor
  discount (packaging, platform fee, delivery, handling, convenience, service charge, tip,
  cover charge). One entry each, "label" as printed, "amount" what was actually charged. They
  are NOT items, not taxes, not the discount, not the total line. A charge shown struck through
  with FREE (or with 0 charged) has "amount" 0, "waived" true and "original" the struck-through
  amount. Otherwise "original" is null and "waived" false. [] when there are none.
- "discount" is positive, even when printed as "-44" or "(44)".
- A single "Taxes" / "GST" / "Taxes and charges" line goes in "tax_total" and "taxes" stays [].
  Do NOT invent CGST/SGST from it. Use "taxes" only when the bill prints a GST table: "rate"
  is the combined percentage of the slab (CGST 2.5 + SGST 2.5 is 5), "taxable" the amount
  before GST, "cgst"/"sgst"/"igst"/"cess" the printed rupee amounts.
- "tax_mode" is "inclusive" when the item prices already include GST (ordinary Indian retail
  and supermarket bills: MRP, "inclusive of tax", or item_total alone, minus only discount and
  round_off, already equals total). It is "additive" when tax is a separate charge printed on
  top of item_total (most restaurant bills and app orders). Decide from the bill itself; never
  guess "additive" by default.
- Arithmetic: "additive" means item_total - discount + charges + tax +/- round_off = total.
  "inclusive" means item_total - discount +/- round_off (+ charges) = total; tax_total/taxes
  are then informational only and must NEVER be added on top to compute total.
- "saved" is a "You saved" banner, information only.
- "printed_date"/"printed_time" are the date and time PRINTED on the bill, as printed (null if
  none). They are NOT the bill's date and time: the app takes those from the photo's metadata.
- "qty" and "rate" are the quantity and unit price of an itemised line ("2 x 45.00"), else null;
  "qty" is only a JSON number, a unit such as kg or pc goes in "unit"; "gst_rate" is a Tax%
  column printed on that line, else null.
- Money is a plain number of rupees (642.35), never a string, never with a rupee sign.
- An item with a struck-through price: "original" is the struck price, "amount" the price
  shown after it (0 for FREE). A bill with an MRP column and a lower price: "original" is the
  MRP of one piece. Otherwise "original" is null.
- A line such as "Total savings on MRP" goes in "saved", never in "discount", when the item
  amounts already are the lower prices.
- "is_cart" is true only for an unpaid checkout screen ("Place Order" / "Pay" button).
- A movie/cinema ticket: "merchant" is the THEATRE (hall + location, e.g. "Cinepolis: MOT,
  Trivandrum"), never the film title and never the booking app if it differs. The film goes in
  the one item's description instead (e.g. "Scene (UA16+) - 2 tickets"), never thrown away.
"""

# Two short examples at most, one per tax_mode: the full v2 prompt (a category
# list and two examples, ~5.8k characters) did not fit a 4096-token context
# next to a photo, so the category was moved out (classify_bill files the
# bill in a separate small text call once it has been read) to make room for
# the second example here instead.
_EXAMPLE = """
Example (additive: tax is added on top of item_total):
SREE STORES / Rice 2kg 120.00 / Soap 40.00 / Sub Total 160.00 / CGST 2.5% 4.00 / SGST 2.5% 4.00 / Grand Total 168.00 / UPI
{"merchant":"SREE STORES","platform":null,"order_id":null,"delivery_date":null,"printed_date":null,"printed_time":null,"items":[{"description":"Rice","qty":2,"unit":"kg","rate":60,"gst_rate":null,"amount":120},{"description":"Soap","qty":null,"unit":null,"rate":null,"gst_rate":null,"amount":40}],"item_total":160,"charges":[],"discount":null,"tax_total":8,"taxes":[{"rate":5,"taxable":160,"cgst":4,"sgst":4,"igst":0,"cess":0}],"round_off":null,"total":168,"payment_method":"UPI","saved":null,"tax_mode":"additive","is_cart":false}

Example (inclusive: item prices already include GST; the GST table is only a breakdown):
MINI MART / Item Total 432.68 / Bill Discount 7.05 / Round off 0.07 / Grand Total 425.70 / GST breakup 18%: taxable 360.71 CGST 32.46 SGST 32.46 / UPI
{"merchant":"MINI MART","platform":null,"order_id":null,"delivery_date":null,"printed_date":null,"printed_time":null,"items":[{"description":"Item","qty":null,"unit":null,"rate":null,"gst_rate":null,"amount":432.68}],"item_total":432.68,"charges":[],"discount":7.05,"tax_total":64.92,"taxes":[{"rate":18,"taxable":360.71,"cgst":32.46,"sgst":32.46,"igst":0,"cess":0}],"round_off":0.07,"total":425.7,"payment_method":"UPI","saved":null,"tax_mode":"inclusive","is_cart":false}"""


def build_schema_hint(examples: int = 2) -> str:
    """The reading schema and rules, with `examples` of the two (0, 1 or 2)."""
    if examples >= 2:
        return _SCHEMA_BASE + _EXAMPLE
    if examples == 1:
        return _SCHEMA_BASE + _EXAMPLE[: _EXAMPLE.index("\nExample (inclusive")]
    return _SCHEMA_BASE


SCHEMA_HINT = build_schema_hint()

# Built with a plain placeholder and .replace(), not str.format(): the
# schema above is full of its own { } braces, which .format() would try to
# read as substitutions and fail on immediately.
TEXT_PROMPT = """The text below was OCR'd from a photographed Indian shop bill or an app order screen.
OCR drops decimal points ("36.45" becomes "3645") and reads the rupee sign as %, 3, 2 or a
symbol, so use the bill's own arithmetic to decide between readings rather than taking any
single number as certainly correct.

<<<PHOTO_META>>>OCR TEXT:
---
<<<OCR_TEXT>>>
---
<<<FEEDBACK>>>
""" + SCHEMA_HINT

VISION_PROMPT = """This is a photo of an Indian shop bill (a GST retail bill, a restaurant
invoice, a liquor-shop bill, or a phone screenshot of an order/checkout screen).
Read it directly from the image.

<<<PHOTO_META>>><<<FEEDBACK>>>""" + SCHEMA_HINT


def available() -> bool:
    if not LOCAL:
        return False
    try:
        urllib.request.urlopen(f"{OLLAMA_URL}/api/tags", timeout=CONNECT_TIMEOUT)
        return True
    except (urllib.error.URLError, OSError, TimeoutError):
        return False


def any_model() -> bool:
    return home_llm.up() or available()


# How long to wait for ollama to come back. When memory runs out, the system
# stops it in the middle of a call and starts it again a few seconds later.
RESTART_WAIT = 30


def came_back() -> bool:
    """True when ollama is down now and answers again within RESTART_WAIT."""
    if RESTART_WAIT <= 0 or available():
        return False
    deadline = time.monotonic() + RESTART_WAIT
    while time.monotonic() < deadline:
        time.sleep(2)
        if available():
            return True
    return False


def has_model(name: str) -> bool:
    try:
        with urllib.request.urlopen(f"{OLLAMA_URL}/api/tags", timeout=CONNECT_TIMEOUT) as r:
            tags = {m["name"] for m in json.loads(r.read())["models"]}
    except (urllib.error.URLError, OSError, TimeoutError, KeyError, ValueError):
        return False
    return name in tags or any(t.split(":")[0] == name.split(":")[0] for t in tags)


_THINKS: dict[str, bool] = {}


def thinks(model: str) -> bool:
    """Whether the model "thinks" before it answers (ollama capability
    "thinking"). gemma4:e2b has it; the user wants it ON for the better
    answers it gives, and accepts the extra time. generate_json asks for it
    explicitly ("think": true) rather than relying on ollama's own default,
    and sizes num_predict/num_ctx so the reasoning has room to finish and
    still leave tokens for the JSON answer.
    Asked once per model (POST /api/show); False when it cannot be asked."""
    if model not in _THINKS:
        request = urllib.request.Request(
            f"{OLLAMA_URL}/api/show", data=json.dumps({"model": model}).encode("utf-8"),
            headers={"Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(request, timeout=CONNECT_TIMEOUT) as r:
                info = json.loads(r.read())
            _THINKS[model] = "thinking" in (info.get("capabilities") or [])
        except (urllib.error.URLError, OSError, TimeoutError, ValueError, TypeError, AttributeError):
            return False
    return _THINKS[model]


class _Reply:
    """One call's outcome: the text, ollama's counters, and why it failed."""

    def __init__(self, text: str = "", stats: dict | None = None, error: str = "",
                 needed_ctx: int | None = None):
        self.text, self.stats, self.error, self.needed_ctx = text, stats or {}, error, needed_ctx


_CTX_REFUSED = re.compile(r"request \((\d+) tokens\) exceeds the available context size")
_STATS = ("total_duration", "load_duration", "prompt_eval_count", "prompt_eval_duration",
          "eval_count", "eval_duration")

# Every successful model call is timed (record_timing): one JSON line per call
# here, and the list of a bill's calls in its image_meta["model_timing"].
TIMINGS_LOG = Path(__file__).resolve().parent.parent / "output" / "model-timings.jsonl"
CURRENT_RECEIPT: str | None = None            # set by ingest while it reads a stored bill
ON_TIMING = None                              # called with the time of every model call (run.py)
ON_STATE = None                               # called with what the model does now (run.py)
_TIMING: dict | None = None                   # the bill being read: {"file", "calls"}


class timing:
    """`with llm.timing("bill.jpg") as calls:` collects the timing of every
    successful model call made inside it into `calls` (and the JSONL log)."""

    def __init__(self, file: str):
        self.state = {"file": file, "calls": []}

    def __enter__(self) -> list[dict]:
        global _TIMING
        self.outer, _TIMING = _TIMING, self.state
        return self.state["calls"]

    def __exit__(self, *exc) -> None:
        global _TIMING
        _TIMING = self.outer


def _seconds(ns) -> float | None:
    return round(ns / 1e9, 2) if isinstance(ns, (int, float)) else None


def tell_timing(job: str, model: str, seconds: float, stats: dict, ok: bool = True, wait: float | None = None,
                why: str = "", said: str = "") -> None:
    """One model call for the user's own list, kept in the vault: its times, how long it waited for the
    server at home, why that server did not answer, and what the model said."""
    if ON_TIMING is None:
        return
    ON_TIMING({"job": job, "model": model, "seconds": round(seconds, 2), "ok": ok,
               "load_s": _seconds(stats.get("load_duration")), "prompt_s": _seconds(stats.get("prompt_eval_duration")),
               "answer_s": _seconds(stats.get("eval_duration")), "prompt_tokens": stats.get("prompt_eval_count"),
               "answer_tokens": stats.get("eval_count"), "wait_s": round(wait, 2) if wait and wait >= 1 else None,
               "why": why or None, "said": said[:20_000] or None})


def tell_state(step: str, **more) -> None:
    """What the model does now, for whoever waits: load, prompt (it reads the question and the
    photo), think (with `said`, its own words). The answer itself comes through on_chunk."""
    if ON_STATE is not None:
        ON_STATE({"step": step, **more})


TURN = None  # run.py: waits until the model is ours. The photo is prepared while another one is read.


def take_turn() -> None:
    """Before the first question of this reader."""
    global TURN
    wait, TURN = TURN, None
    if wait:
        wait()


def loaded(model: str) -> bool:
    """The model is in memory (Ollama's list of running models)."""
    try:
        with urllib.request.urlopen(f"{OLLAMA_URL}/api/ps", timeout=CONNECT_TIMEOUT) as r:
            return any(model in (m.get("name"), m.get("model")) for m in json.loads(r.read()).get("models") or [])
    except (OSError, ValueError, AttributeError):
        return False


class watch_load:
    """While a call runs: says when the model is in memory. Ollama itself says nothing before the first word."""

    def __init__(self, model: str, **more):
        self.model, self.more, self.done = model, more, threading.Event()

    def __enter__(self):
        if ON_STATE is not None:
            ready = loaded(self.model)
            tell_state("prompt" if ready else "load", model=self.model, home=False, why=home_llm.why, **self.more)
            if not ready:
                threading.Thread(target=self._wait, daemon=True).start()
        return self

    def _wait(self) -> None:
        while not self.done.wait(2):
            if loaded(self.model):
                if not self.done.is_set():
                    tell_state("prompt", model=self.model, home=False, why=home_llm.why, **self.more)
                return

    def __exit__(self, *exc) -> None:
        self.done.set()


def record_timing(model: str, kind: str, seconds: float, stats: dict,
                  image_size: tuple[int, int] | None = None, num_ctx: int | None = None) -> dict | None:
    """Keep the timing of one successful call; only while a bill is being
    read (inside `timing`). Ollama's durations are nanoseconds; stored in
    seconds. A log file that cannot be written never fails the read."""
    if _TIMING is None:
        return None
    from datetime import datetime
    entry = {
        "at": datetime.now().isoformat(timespec="seconds"),
        "receipt_id": CURRENT_RECEIPT, "file": _TIMING["file"], "model": model, "kind": kind,
        "seconds": round(seconds, 2),
        "total_duration": _seconds(stats.get("total_duration")),
        "load_duration": _seconds(stats.get("load_duration")),
        "prompt_eval_count": stats.get("prompt_eval_count"),
        "prompt_eval_duration": _seconds(stats.get("prompt_eval_duration")),
        "eval_count": stats.get("eval_count"),
        "eval_duration": _seconds(stats.get("eval_duration")),
        "num_ctx": num_ctx,
        "max_width": MAX_WIDTH if image_size else None,
        "image_size": list(image_size) if image_size else None,
    }
    _TIMING["calls"].append(entry)
    # Pennywise 2.0 keeps no timing file: a bill's details stay in the vault.
    return entry


def _refused(error: urllib.error.HTTPError) -> _Reply:
    try:
        body = error.read().decode("utf-8", "replace")
    except Exception:  # noqa: BLE001
        body = ""
    found = _CTX_REFUSED.search(body)
    return _Reply(error=f"ollama refused the request ({error.code}): {body[:200]}",
                  needed_ctx=int(found.group(1)) if found else None)


def _unreachable(error: Exception) -> bool:
    reason = getattr(error, "reason", error)
    return isinstance(reason, ConnectionRefusedError)


def _call(payload: dict, timeout: int, on_chunk) -> _Reply:
    """One request to /api/generate, plain or streamed."""
    if on_chunk is not None:
        return _stream(payload, timeout, on_chunk)
    body = json.dumps(payload).encode("utf-8")
    request = urllib.request.Request(
        f"{OLLAMA_URL}/api/generate", data=body, headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            result = json.loads(response.read())
    except urllib.error.HTTPError as error:
        return _refused(error)
    except (urllib.error.URLError, OSError, TimeoutError) as error:
        return _Reply(error="unreachable" if _unreachable(error) else f"no reply ({error})")
    except ValueError:
        return _Reply(error="the reply was not JSON")
    if not isinstance(result, dict):
        return _Reply(error="the reply was not JSON")
    return _Reply(text=result.get("response", "") or "", stats={k: result.get(k) for k in _STATS})


IMAGE_TOKENS_DEFAULT = 1600


def image_tokens(model: str, width: int, height: int) -> int:
    """About how many context tokens one image costs this model.

    Measured on this laptop on 2026-11-11 (prompt_eval_count of a one-word
    prompt with a bill photo):
    - qwen2.5vl: one token per 28x28 patch, no cap (896x2334 gave 2678);
    - gemma4: grows with the pixels, about one token per 2200 (896x2334 gave
      950, 896x1517 gave 627); estimated here at one per 2000;
    - granite3.2-vision: 729 tokens per image tile, 11 tiles (8068 tokens)
      for one 896x2334 bill: a tall bill alone fills the whole 8192 window.
    Anything else gets IMAGE_TOKENS_DEFAULT."""
    family = model.split(":")[0]
    if family.startswith("qwen2.5vl"):
        return math.ceil(width / 28) * math.ceil(height / 28) + 16
    if family.startswith("gemma4"):
        return width * height // 2000 + 64
    return IMAGE_TOKENS_MEASURED.get(family, IMAGE_TOKENS_DEFAULT)


# Measured image cost (tokens) per model family, with margin.
IMAGE_TOKENS_MEASURED: dict[str, int] = {"granite3.2-vision": 8100}


def estimate_ctx(prompt: str, images: list[tuple[int, int]], model: str, num_predict: int) -> int:
    """The context window this request needs: prompt (~3 characters a
    token, generous for English and JSON), the images, the reply budget and
    a margin. Rounded up to a 1024 step, so calls of a similar size share one
    loaded model instead of reloading it for each new size."""
    need = len(prompt) // 3 + sum(image_tokens(model, w, h) for w, h in images) + num_predict + 128
    return max(NUM_CTX_MIN, min(NUM_CTX_CAP, math.ceil(need / 1024) * 1024))


# The context window the model was last loaded with, per model. A later
# smaller call (the classify call) reuses it: a different num_ctx makes
# ollama reload the model, which costs more than the bigger window does.
_LAST_CTX: dict[str, int] = {}


_JSON_OBJECT = re.compile(r"\{.*\}", re.S)


def extract_json(text: str) -> dict:
    """The JSON object inside a model's reply.

    Instruction-following is imperfect even with `format: "json"`: a model
    still sometimes wraps the object in a markdown fence or a sentence of
    preamble. The outermost {...} is taken and parsed; a failure falls
    through to `_repair_truncated_object` before giving up, since a reply
    that hit the token budget mid-item is not "unreadable" - it is a
    merchant, a total, and seven good item rows away from one. Returns {}
    only when nothing at all can be salvaged, never raises.
    """
    if not text:
        return {}
    stripped = text.strip()
    for candidate in (stripped, *(m.group(0) for m in [_JSON_OBJECT.search(stripped)] if m)):
        try:
            value = json.loads(candidate)
            if isinstance(value, dict):
                return value
        except (ValueError, TypeError):
            continue
    return _repair_truncated_object(stripped) or {}


def _repair_truncated_object(text: str) -> dict | None:
    """Recover a JSON object cut off mid-generation (hit num_predict, or a
    connection dropped mid-stream) rather than discarding every field it
    did finish.

    A real case this exists for: an 8-item bill's reply ran out of budget
    one character into the "taxes" key - merchant, total, subtotal, and
    all 8 items had already printed cleanly, but json.loads rejects the
    whole thing over one dangling `"`. This walks the text once tracking
    bracket depth and whether a string is open; if it never finds a clean
    top-level close, it trims back the one dangling token (an unterminated
    string, a trailing comma, a bare trailing key) and closes whatever
    brackets were still open, then gives json.loads one more try. Only
    ever returns a dict or None.
    """
    start = text.find("{")
    if start < 0:
        return None
    body = text[start:]
    stack: list[str] = []
    in_string = False
    escape = False
    for ch in body:
        if in_string:
            if escape:
                escape = False
            elif ch == "\\":
                escape = True
            elif ch == '"':
                in_string = False
            continue
        if ch == '"':
            in_string = True
        elif ch in "{[":
            stack.append(ch)
        elif ch in "}]":
            if stack:
                stack.pop()
    if not stack and not in_string:
        return None  # it already closed cleanly; a plain parse would have worked
    if in_string:
        last_quote = body.rfind('"')
        body = body[:last_quote]
    body = body.rstrip()
    body = re.sub(r",\s*$", "", body)
    body = re.sub(r":\s*$", ": null", body)
    closers = {"{": "}", "[": "]"}
    body += "".join(closers[b] for b in reversed(stack))
    try:
        value = json.loads(body)
        return value if isinstance(value, dict) else None
    except (ValueError, TypeError):
        return None


class JsonDict(dict):
    """A parsed reply that remembers the raw text the model produced, and
    ollama's counters for the call (prompt_eval_count, num_ctx, ...)."""
    raw: str = ""
    stats: dict | None = None


def generate_json(model: str, prompt: str, images: list[bytes] | None = None,
                  timeout: int = READ_TIMEOUT, on_chunk=None, num_predict: int = NUM_PREDICT,
                  image_sizes: list[tuple[int, int]] | None = None, retries: int = 1,
                  kind: str = "read", think: bool = True) -> dict:
    """One call, JSON out. {} on any failure: no model, no connection, no
    parseable reply.

    An empty or unparseable reply is asked for once more (`retries`), and
    the retry is logged. A refused connection is not retried: ollama is
    not running, and asking again changes nothing.

    `options.num_ctx` is set per call to what the request needs
    (estimate_ctx, capped at NUM_CTX_CAP). Should ollama still refuse the
    request as too long for the context, it is sent once more with the size
    ollama reported.

    A successful call is timed (record_timing; `kind` is "read",
    "classify" or "retry"); a streamed reply's timings come from its
    final `done: true` line.

    `on_chunk`, when given, switches to ollama's streaming reply (one NDJSON
    line per token/fragment) and is called with each text fragment as it
    arrives - the only way to show a caller anything while a vision model
    is still thinking, since the plain path otherwise blocks silently for
    however long the model takes. The final parsed JSON is the same either
    way: streaming changes nothing but when the text becomes visible.
    """
    if image_sizes is None:
        image_sizes = [(1000, 1000)] * len(images or [])
    num_ctx = max(estimate_ctx(prompt, image_sizes, model, num_predict), _LAST_CTX.get(model, 0))
    payload = {"model": model, "prompt": prompt, "format": "json", "stream": on_chunk is not None,
              # num_predict bounds how many tokens the model can generate.
              # Without any bound, a reply measured in minutes on this CPU
              # ran long enough to blow through a 380s timeout with nothing
              # returned. But too low a bound is its own bug, caught live:
              # an 8-item bill's reply, under Stage B's richer per-item
              # schema (qty/unit/rate/hsn, not just description/amount),
              # ran out at 700 one character into the "taxes" key - a
              # perfectly good merchant/total/subtotal/8-items reply
              # thrown away whole because json.loads saw one dangling
              # quote. 2200 covers a generously-itemised bill with real
              # margin; _repair_truncated_object in extract_json is the
              # backstop for whatever still runs over.
              "options": {"temperature": 0, "num_predict": num_predict, "num_ctx": num_ctx},
              # Keep the model loaded between calls and between scans. Ollama's
              # default (5 minutes) unloads it, so the next scan pays a full load.
              "keep_alive": KEEP_ALIVE}
    if thinks(model):
        payload["think"] = think and THINK
    if images:
        payload["images"] = [base64.b64encode(b).decode("ascii") for b in images]
    started = time.monotonic()
    asked = {"job": kind, "tokens_in": len(prompt) // 4 + sum(image_tokens(model, w, h) for w, h in image_sizes)}

    def heard(what: str, piece: str) -> None:
        if what == "thinking":
            tell_state("think", said=piece)
        elif on_chunk:
            on_chunk(piece)

    take_turn()
    started = time.monotonic()
    waited_s = [0.0]

    def begins(m: str) -> None:
        waited_s[0] = time.monotonic() - started
        tell_state("prompt", model=m, home=True, **asked)

    home = home_llm.answer(prompt, payload.get("images"), num_predict, on_text=heard, on_look=lambda done, of: tell_state("look", done=done, of=of), on_wait=lambda: tell_state("home"), on_start=begins)
    if home is not None:
        out = _wrap(home["text"])
        tell_timing(kind, home["model"], time.monotonic() - started - waited_s[0], home["stats"], bool(out), waited_s[0], said=home["text"])
        if out:
            out.stats = dict(home["stats"], num_ctx=None, attempts=1)
            record_timing(home["model"], kind, time.monotonic() - started, home["stats"],
                          image_sizes[0] if image_sizes else None)
            return out
        home_llm.why = "unusable"
        log(f"{home['model']} gave no usable answer; asking {model}", on_chunk)
    if not LOCAL:
        return {}
    waited_s[0] = time.monotonic() - started
    attempts = 1 + max(retries, 0)
    resized = False
    waited = False
    attempt = 0
    while attempt < attempts:
        attempt += 1
        started = time.monotonic()
        with watch_load(model, **dict(asked, job="retry" if attempt > 1 else kind)) as watch:
            def first(piece: str) -> None:
                watch.done.set()  # it writes, so it is loaded
                on_chunk(piece)

            reply = _call(payload, timeout, on_chunk and first)
        out = _wrap(reply.text)
        tell_timing("retry" if attempt > 1 else kind, model, time.monotonic() - started, reply.stats or {}, bool(out),
                    waited_s[0] if attempt == 1 else None, home_llm.why, reply.text or "")
        if out:
            _LAST_CTX[model] = payload["options"]["num_ctx"]
            out.stats = dict(reply.stats, num_ctx=payload["options"]["num_ctx"], attempts=attempt)
            # "kind": read / classify, or retry when this is the second
            # attempt (or the feedback read, which callers pass as "retry").
            record_timing(model, "retry" if attempt > 1 else kind, time.monotonic() - started,
                          reply.stats, image_sizes[0] if image_sizes else None,
                          payload["options"]["num_ctx"])
            return out
        if reply.error and not waited:
            waited = True
            if came_back():
                log(f"{model}: ollama was stopped and runs again; asking once more", on_chunk)
                attempt -= 1                       # a call that was cut off is not the retry
                continue
        if reply.error == "unreachable":
            break
        if reply.needed_ctx and not resized and reply.needed_ctx + num_predict > payload["options"]["num_ctx"]:
            bigger = min(NUM_CTX_CAP, math.ceil((reply.needed_ctx + num_predict + 128) / 1024) * 1024)
            if bigger > payload["options"]["num_ctx"]:
                log(f"{model}: the request needs {reply.needed_ctx} tokens; "
                    f"sending it again with num_ctx {bigger}", on_chunk)
                payload["options"]["num_ctx"] = bigger
                resized = True
                attempt -= 1                       # a resize is not the retry
                continue
        if attempt < attempts:
            why = reply.error or ("an empty reply" if not reply.text.strip() else "a reply that is not JSON")
            log(f"{model} gave {why}; asking once more", on_chunk)
    return JsonDict()


def _wrap(text: str) -> "JsonDict":
    out = JsonDict(extract_json(text))
    out.raw = text if out else ""
    return out


def _stream(payload: dict, timeout: int, on_chunk) -> _Reply:
    """The streaming twin of the plain call: reads NDJSON lines as ollama
    sends them instead of waiting for one complete body, calling `on_chunk`
    with each text fragment. `timeout` bounds the whole reply, not only the
    wait for each line. Degrades to an empty reply on any failure, same as
    the non-streaming path."""
    body = json.dumps(payload).encode("utf-8")
    request = urllib.request.Request(
        f"{OLLAMA_URL}/api/generate", data=body, headers={"Content-Type": "application/json"})
    pieces: list[str] = []
    stats: dict = {}
    deadline = time.monotonic() + timeout
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            for raw_line in response:
                line = raw_line.decode("utf-8", "replace").strip()
                if not line:
                    continue
                try:
                    obj = json.loads(line)
                except ValueError:
                    continue
                if obj.get("thinking"):
                    tell_state("think", said=str(obj["thinking"]))
                piece = obj.get("response", "")
                if piece:
                    pieces.append(piece)
                    on_chunk(piece)
                if obj.get("done"):
                    stats = {k: obj.get(k) for k in _STATS}
                    break
                if time.monotonic() > deadline:
                    return _Reply(error=f"no complete reply within {timeout} s")
    except urllib.error.HTTPError as error:
        return _refused(error)
    except (urllib.error.URLError, OSError, TimeoutError) as error:
        return _Reply(error="unreachable" if _unreachable(error) else f"no reply ({error})")
    return _Reply(text="".join(pieces), stats=stats)


def _encode(image: np.ndarray, max_width: int | None = None,
            max_pixels: int | None = None) -> tuple[bytes, tuple[int, int]]:
    """The page as JPEG bytes, scaled down to `max_width` (MAX_WIDTH) and to
    `max_pixels` (MAX_PIXELS, 0 = no limit), and the size it was sent at."""
    max_width = max_width or MAX_WIDTH
    max_pixels = MAX_PIXELS if max_pixels is None else max_pixels
    h, w = image.shape[:2]
    scale = min(1.0, max_width / w)
    if max_pixels and (w * scale) * (h * scale) > max_pixels:
        scale = math.sqrt(max_pixels / (w * h))
    if scale < 1.0:
        image = cv2.resize(image, (max(int(w * scale), 1), max(int(h * scale), 1)),
                           interpolation=cv2.INTER_AREA)
    ok, buf = cv2.imencode(".jpg", image, [cv2.IMWRITE_JPEG_QUALITY, 90])
    if not ok:
        raise RuntimeError("could not encode the page for the vision model")
    return buf.tobytes(), (image.shape[1], image.shape[0])


def _feedback(text: str | None) -> str:
    return f"\nCHECK: {text}\n\n" if text else ""


def structure_from_text(raw_text: str, model: str = TEXT_MODEL, timeout: int = READ_TIMEOUT,
                        on_chunk=None, photo_meta: dict | None = None,
                        feedback: str | None = None) -> dict:
    """Hand already-OCR'd text to a text model and ask it to structure and
    reconcile the figures. Cheaper than vision, but only as good as the OCR
    underneath it."""
    prompt = (TEXT_PROMPT.replace("<<<PHOTO_META>>>", prompt_context(photo_meta))
              .replace("<<<OCR_TEXT>>>", raw_text[:6000])
              .replace("<<<FEEDBACK>>>", _feedback(feedback)))
    return generate_json(model, prompt, timeout=timeout, on_chunk=on_chunk,
                         retries=0 if feedback else 1, kind="retry" if feedback else "read")


def structure_from_image(color_image: np.ndarray, model: str = DEFAULT_VISION_MODEL,
                         timeout: int = READ_TIMEOUT, on_chunk=None, photo_meta: dict | None = None,
                         feedback: str | None = None, max_width: int | None = None, question: str = "") -> dict:
    """Hand the photo itself to a vision model. Slower, and not bounded by
    whatever OCR already got wrong. The photo goes at `max_width` (MAX_WIDTH)."""
    prompt = ((question or VISION_PROMPT).replace("<<<PHOTO_META>>>", prompt_context(photo_meta))
              .replace("<<<FEEDBACK>>>", _feedback(feedback)))
    image, size = _encode(color_image, max_width)
    # The feedback call is a second chance already: it gets no retry of its own.
    return generate_json(model, prompt, images=[image], image_sizes=[size], timeout=timeout,
                         on_chunk=on_chunk, retries=0 if feedback else 1,
                         kind="retry" if feedback else "read")


CLASSIFY_PROMPT = """You file one bill under ONE category of a budget app.

Merchant: <<<MERCHANT>>>
Platform: <<<PLATFORM>>>
Items: <<<ITEMS>>>

Categories ("Category: its subcategories"). Copy both names exactly as written here:
<<<CATEGORIES>>>

You MUST pick one category and one of ITS OWN subcategories for what was bought.
A restaurant, cafe, bakery or food-delivery order is Food Out; a supermarket or provision store is Groceries.
Use "Uncategorized" with "Unknown" only if nothing fits.
<<<MEAL>>>Reply with only JSON: {"category": "...", "subcategory": "..."}"""

CLASSIFY_ITEMS = 25


def classify_prompt(merchant: str | None, platform: str | None, items: list[str],
                    clock: str | None = None) -> str:
    names = [" ".join(str(i).split()) for i in items if str(i or "").strip()][:CLASSIFY_ITEMS]
    meal = meal_period(clock)
    # The photo's own time of day (its metadata, not the printed one) says which
    # meal a restaurant or food bill was: Breakfast, Brunch, Lunch or Dinner.
    meal_line = (f"The bill was made at {clock} ({meal} time). For a Food Out bill that is a meal at a "
                 "restaurant, cafe or canteen, pick the subcategory that matches that time of day "
                 "(Breakfast, Brunch, Lunch, Dinner); use Delivery only for an app delivery order "
                 "and Others for a snack or drink.\n") if meal else ""
    return (CLASSIFY_PROMPT.replace("<<<MERCHANT>>>", (merchant or "").strip() or "unknown")
            .replace("<<<MEAL>>>", meal_line)
            .replace("<<<PLATFORM>>>", (platform or "").strip() or "none")
            .replace("<<<ITEMS>>>", "; ".join(names) or "none read")
            .replace("<<<CATEGORIES>>>", category_lines()))


def classify_bill(merchant: str | None, platform: str | None, items: list[str],
                  model: str = DEFAULT_VISION_MODEL, timeout: int = READ_TIMEOUT,
                  on_chunk=None, clock: str | None = None) -> dict | None:
    """The bill's {"category", "subcategory"}, from one short TEXT call (no
    image) to the same model that read it, so no second model has to load.

    The reply is checked with valid_category. An empty reply or a category
    that is not on the list is asked for once more (logged); None when the
    second answer is no better."""
    if not CATEGORIES:
        return None
    prompt = classify_prompt(merchant, platform, items, clock)
    for attempt in (1, 2):
        reply = generate_json(model, prompt, timeout=timeout, num_predict=CLASSIFY_NUM_PREDICT, retries=0,
                              kind="classify" if attempt == 1 else "retry")
        pick = valid_category(reply.get("category"), reply.get("subcategory"))
        if pick:
            return pick
        if attempt == 1:
            why = "no answer" if not reply else f"a category not on the list ({reply.get('category')!r})"
            log(f"{model} gave {why} when filing the bill; asking once more", on_chunk)
    return None


CLASSIFY_ITEMS_PROMPT = """You file each item of one bill under a category of a budget app.

Merchant: <<<MERCHANT>>>
The whole bill is filed under: <<<BILL>>>
Items (number. name):
<<<ITEMS>>>

Categories ("Category: its subcategories"). Copy both names exactly as written here:
<<<CATEGORIES>>>

For EVERY item pick one category and one of ITS OWN subcategories for what that item is.
Most items of a bill share the bill's category; give another one only when the item clearly is
something else (soap or shampoo on a grocery bill is Personal Care, a phone charger is Electronics).
Reply with only JSON: {"items": [{"n": 1, "category": "...", "subcategory": "..."}, ...]}"""


MEALS = {"breakfast", "brunch", "lunch", "dinner"}


def is_meal(category, subcategory) -> bool:
    """A Food Out bill for a meal: filed as one category, never split by item."""
    return str(category or "").strip().lower() == "food out" and str(subcategory or "").strip().lower() in MEALS


def classify_items(merchant: str | None, items: list[str], bill: dict | None,
                   model: str = DEFAULT_VISION_MODEL, timeout: int = READ_TIMEOUT,
                   on_chunk=None) -> list[dict]:
    """A category for each item, from one short TEXT call: [{line, category,
    subcategory}] with 1-based lines, only the picks that are on the list.
    Empty for a bill with fewer than two items (the bill's category says it)."""
    names = [" ".join(str(i or "").split()) for i in items]
    if not CATEGORIES or sum(1 for n in names if n) < 2:
        return []
    listed = [(n, name) for n, name in enumerate(names, start=1) if name][:CLASSIFY_ITEMS * 2]
    bill_text = f"{bill['category']} / {bill.get('subcategory') or ''}" if bill else "not filed yet"
    prompt = (CLASSIFY_ITEMS_PROMPT.replace("<<<MERCHANT>>>", (merchant or "").strip() or "unknown")
              .replace("<<<BILL>>>", bill_text)
              .replace("<<<ITEMS>>>", "\n".join(f"{n}. {name}" for n, name in listed))
              .replace("<<<CATEGORIES>>>", category_lines()))
    reply = generate_json(model, prompt, timeout=timeout, num_predict=CLASSIFY_NUM_PREDICT * 2, retries=0,
                          kind="classify")
    out = []
    lines = {n for n, _ in listed}
    for pick in (reply.get("items") if isinstance(reply, dict) else None) or []:
        if not isinstance(pick, dict):
            continue
        try:
            n = int(pick.get("n"))
        except (TypeError, ValueError):
            continue
        ok = valid_category(pick.get("category"), pick.get("subcategory"))
        if n in lines and ok:
            out.append({"line": n, **ok})
            lines.discard(n)
    if not out:
        log(f"{model} gave no item categories; every item takes the bill's", on_chunk)
    return out


def no_answer(model: str, what: str) -> ReadFailed:
    """The error for a bill the model did not read: says whether ollama is
    down or the model simply gave nothing."""
    if not available():
        return ReadFailed(f"Ollama is not running ({OLLAMA_URL}); {what} was not read and nothing was saved")
    return ReadFailed(f"the model gave no answer for {what} ({model}, after one retry); nothing was saved")
