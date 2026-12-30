"""The model server at home, when it is free. Else the caller uses the local model.

`answer()` gives None whenever the server cannot or should not take the call: not set up, not reachable,
busy with another job, the request too long, a photo for a model that cannot see, or a failure halfway.

- Set up with a folder (PW_LLM_DIR, or ~/.config/home-llm) that holds `url` and `key`.
- Only a private address of the home network is accepted, no proxy is used and no redirect is followed:
  bank text must not leave the house.
- The server has one slot or more. A call between two calls of another job would throw away what the server
  keeps of that job, so the slot must be idle for QUIET seconds first. A busy server is waited for
  (WAIT), because it is faster than this computer; after one wait for nothing, not again for a while.
"""
from __future__ import annotations

import http.client
import ipaddress
import json
import os
import time
import urllib.request
from pathlib import Path
from urllib.parse import urlsplit

# What a server that is away, or that dies halfway, can raise.
_GONE = (OSError, ValueError, KeyError, IndexError, TypeError, AttributeError, http.client.HTTPException)

HOME: dict | None = None  # {"url", "key"} from the request; None: the files of this computer
ON = True             # these five can be set (tune.py)
QUIET = 20.0          # seconds that the slot must stay idle, unless the last job on it was ours
LOOK_EVERY = 2.0
WAIT = 180.0          # the longest wait for a busy server; the local model needs minutes too
NOT_AGAIN = 900.0
READS_PHOTOS = "qwen3.5"  # Gemma E4B had 9 of 12 totals right, both Qwen3.5 all 12 (2026-12-25)
TIMEOUT = 600         # seconds without one word
CHARS_A_TOKEN = 3

_ours: set = set()    # the slots' job numbers after our last calls: nobody came in between
AT = 0                # the slot to look at first, so that two readers that start together take two slots
ON_TASK = None        # is told each such number, for the next reader (run.py)


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


_open = urllib.request.build_opener(urllib.request.ProxyHandler({}), _NoRedirect).open


why = ""              # why the last `answer` was None: away, busy, blind (its model sees no photo), long, failed
_gave_up = None       # when a wait was for nothing


def _setup() -> tuple[str, str] | None:
    folder = Path(os.environ.get("PW_LLM_DIR") or Path.home() / ".config" / "home-llm")
    try:
        if HOME is not None:
            url, key = str(HOME.get("url") or "").strip().rstrip("/"), str(HOME.get("key") or "").strip()
        else:
            url = (folder / "url").read_text().strip().rstrip("/")
            key = (folder / "key").read_text().strip()
        parts = urlsplit(url)
        if parts.scheme not in ("http", "https") or not ipaddress.ip_address(parts.hostname or "").is_private:
            return None
    except (OSError, ValueError):
        return None
    return url, key


def _get(setup: tuple[str, str], path: str):
    req = urllib.request.Request(setup[0] + path, headers={"Authorization": "Bearer " + setup[1]})
    with _open(req, timeout=4) as r:
        return json.loads(r.read())


def sees(props: dict) -> bool:
    """Its model takes photos, and is one that reads bills well."""
    name = Path(str(props.get("model_path") or "")).name.lower()
    return bool((props.get("modalities") or {}).get("vision")) and name.startswith(READS_PHOTOS)


def _slot(setup, n: int | None = None) -> dict:
    """Slot `n`; else the one to use now: a free one first."""
    slots = _get(setup, "/slots")
    if n is not None:
        return next(s for s in slots if s.get("id", 0) == n)
    slots = slots[AT % len(slots):] + slots[:AT % len(slots)]
    return next((s for s in slots if not s.get("is_processing")), slots[0])


def places() -> tuple[int, int]:
    """How many photos can be read at the same time (its slots, or 1 for this computer), and how many slots work now."""
    setup = _setup()
    try:
        if not (ON and setup and sees(_get(setup, "/props"))):
            return 1, 0
        slots = _get(setup, "/slots")
        return max(1, len(slots)), sum(bool(s.get("is_processing")) for s in slots)
    except _GONE:
        return 1, 0


def _free(setup) -> dict | None:
    """The slot, when no other job uses it now."""
    slot = _slot(setup)
    if slot.get("is_processing"):
        return None
    task = slot.get("id_task")
    if task is not None and task in _ours:
        return slot
    end = time.monotonic() + QUIET
    while time.monotonic() < end:
        time.sleep(LOOK_EVERY)
        slot = _slot(setup, slot.get("id", 0))
        if slot.get("is_processing") or slot.get("id_task") != task:
            return None
    return slot


def _wait_free(setup, on_wait, photo: bool = False) -> dict | None:
    global _gave_up
    now = time.monotonic()
    end = now + (0 if _gave_up is not None and now - _gave_up < NOT_AGAIN else WAIT)
    said = False
    # With a long wait, the server may get a model that sees photos meanwhile.
    while (slot := _free(setup) if not photo or sees(_get(setup, "/props")) else None) is None:
        if time.monotonic() >= end:
            _gave_up = time.monotonic()
            return None
        if on_wait and not said:
            on_wait()
            said = True
        time.sleep(LOOK_EVERY if WAIT < 600 else 20)
    _gave_up = None
    return slot


def up() -> bool:
    """It answers; it may still be busy with another job."""
    setup = _setup()
    try:
        return bool(ON and setup and _slot(setup))
    except _GONE:
        return False


def answer(prompt: str, images: list[str] | None = None, num_predict: int = 2000, think: bool = False,
           on_text=None, on_start=None, on_wait=None, on_look=None) -> dict | None:
    """{"text", "model", "stats", "capped"} (stats named as Ollama names them), or None. `images`: base64 JPEG.
    `think` is off: the 9B model was as good without it as the local one with it (6 of 8 on made-up
    payments, 2026-12-25), and it writes only about 6 words a second.
    `on_wait()`: another job uses it, and we wait. `on_start(model)`: the server took the question.
    `on_look(done, of)`: how many tokens of the question, with its photo, it has looked at.
    `on_text(kind, piece)`: each piece as it comes, kind "thinking" or "answer"."""
    global why
    why = "away"
    setup = _setup()
    if not setup or not ON:
        return None
    try:
        props = _get(setup, "/props")
        if images and not sees(props) and WAIT < 600:
            why = "blind"
            return None
        slot = _wait_free(setup, on_wait, bool(images))
        if slot is None:
            why = "busy"
            return None
        props = _get(setup, "/props")
        if len(prompt) // CHARS_A_TOKEN + num_predict + 1500 * len(images or []) > int(slot.get("n_ctx") or 0):
            why = "long"
            return None
        why = "failed"
        content = prompt if not images else [{"type": "text", "text": prompt}] + [
            {"type": "image_url", "image_url": {"url": "data:image/jpeg;base64," + b}} for b in images]
        body = {"messages": [{"role": "user", "content": content}], "temperature": 0, "max_tokens": num_predict,
                "stream": True, "return_progress": True, "id_slot": slot.get("id", 0), "response_format": {"type": "json_object"},
                "chat_template_kwargs": {"enable_thinking": bool(think)}}
        req = urllib.request.Request(setup[0] + "/v1/chat/completions", data=json.dumps(body).encode(), headers={
            "Authorization": "Bearer " + setup[1], "Content-Type": "application/json"})
        if on_start:
            on_start(Path(str(props.get("model_path") or "model")).name.removesuffix(".gguf"))
        text, reason, times = [], "", {}
        with _open(req, timeout=TIMEOUT) as r:
            for raw in r:
                if not raw.startswith(b"data:") or raw[5:].strip() == b"[DONE]":
                    continue
                m = json.loads(raw[5:])
                if m.get("error"):
                    return None
                times = m.get("timings") or times
                p = m.get("prompt_progress")
                if on_look and isinstance(p, dict) and p.get("total"):
                    on_look(int(p.get("processed") or 0), int(p["total"]))
                for c in m.get("choices") or []:
                    reason = c.get("finish_reason") or reason
                    d = c.get("delta") or {}
                    for kind, piece in (("thinking", d.get("reasoning_content")), ("answer", d.get("content"))):
                        if piece:
                            if kind == "answer":
                                text.append(piece)
                            if on_text:
                                on_text(kind, piece)
        if not reason:
            return None  # cut off in the middle
        model = Path(str(props.get("model_path") or "model")).name.removesuffix(".gguf")
        ns = lambda k: int(times[k] * 1e6) if isinstance(times.get(k), (int, float)) else None  # noqa: E731
        stats = {"prompt_eval_count": times.get("prompt_n"), "prompt_eval_duration": ns("prompt_ms"),
                 "eval_count": times.get("predicted_n"), "eval_duration": ns("predicted_ms")}
    except _GONE:
        return None
    try:
        task = _slot(setup, slot.get("id", 0)).get("id_task")
        _ours.add(task)
        if ON_TASK and task is not None:
            ON_TASK(task)
    except (*_GONE, StopIteration):
        pass
    why = ""
    return {"text": "".join(text), "model": model + " (home server)", "stats": stats, "capped": reason == "length"}
