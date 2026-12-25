"""Two photos of one bill: which lines of the second are on the bill already.

Only lines of the same amount with names that are partly alike come here
(crates/core/src/bill_join.rs decides the others). Names and amounts in, line
numbers out; no photo.
"""

from __future__ import annotations

import json
import re
import sys

from . import llm

PROMPT = """Two photos show parts of one shop bill. The text was read by a machine, so a name can have
wrong letters, missing words or extra words.

Lines on the bill:
{bill}

Lines on the second photo:
{photo}

Compare each line of the second photo with the bill's line it is most like. Two names are the SAME thing when
the only differences are wrong letters, missing letters, another word order, or words left out.
They are DIFFERENT things when one word is replaced by another word that means something else: a colour, a
flavour, a kind, a size.
Examples: "chcolate biscut" and "chocolate biscuit family pack" are the same. "mango juice" and "orange juice"
are different. "shampoo black" and "shampoo pink" are different. "rice (raw" and "raw rice" are the same.
Reply with only JSON: {{"lines": [{{"line": 1, "other_word": the word that is replaced, or null, "same": true or false}}]}},
one entry for each line of the second photo."""


def _list(rows: list[dict]) -> str:
    return "\n".join(f"{n}. {str(r.get('name') or '')[:120]} | {r.get('amount')}" for n, r in enumerate(rows, 1))


def ask(bill: list[dict], photo: list[dict], model: str) -> list[int]:
    """Places (from 0) in `photo` of the lines the bill has already."""
    # Only the lines it can be: the same amounts.
    prices = {r.get("amount") for r in photo}
    near = [r for r in bill if r.get("amount") in prices]
    reply = llm.generate_json(model, PROMPT.format(bill=_list(near), photo=_list(photo)), num_predict=1500, kind="same", think=True)
    sizes = lambda r: set(re.findall(r"\d+", str(r.get("name") or "")))  # noqa: E731
    out = []
    for x in reply.get("lines") if isinstance(reply.get("lines"), list) else []:
        if isinstance(x, dict) and x.get("same") is True and isinstance(x.get("line"), int) and 1 <= x["line"] <= len(photo):
            mine = sizes(photo[x["line"] - 1])
            # Another number on every line it can be: another size.
            if mine and all(sizes(r) and sizes(r) != mine for r in near):
                continue
            out.append(x["line"] - 1)
    return sorted(set(out))


def run(req: dict) -> int:
    rows = lambda k: [r for r in req.get(k) or [] if isinstance(r, dict)][:100]  # noqa: E731
    if not llm.any_model():
        print(json.dumps({"t": "error", "msg": "the local model is not running"}), file=sys.stdout, flush=True)
        return 1
    print(json.dumps({"t": "same", "same": ask(rows("bill"), rows("photo"), llm.DEFAULT_VISION_MODEL)}), flush=True)
    return 0
