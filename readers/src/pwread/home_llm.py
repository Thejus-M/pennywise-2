"""The model server at home, when it is free. Else the caller uses the local model.

`answer()` gives None whenever the server cannot or should not take the call: not set up, not reachable,
busy with another job, the request too long, a photo for a model that cannot see, or a failure halfway.

- Set up with a folder (PW_LLM_DIR, or ~/.config/home-llm) that holds `url` and `key`.
- Only a private address of the home network is accepted, no proxy is used and no redirect is followed:
  bank text must not leave the house.
- The server has one slot. A call between two calls of another job would throw away what the server
  keeps of that job, so the slot must be idle for QUIET seconds first.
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

QUIET = 20.0          # seconds that the slot must stay idle, unless the last job on it was ours
LOOK_EVERY = 2.0
TIMEOUT = 600         # seconds without one word
CHARS_A_TOKEN = 3

_last_task = None     # the slot's job number after our last call: nobody came in between


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


_open = urllib.request.build_opener(urllib.request.ProxyHandler({}), _NoRedirect).open


def _setup() -> tuple[str, str] | None:
    folder = Path(os.environ.get("PW_LLM_DIR") or Path.home() / ".config" / "home-llm")
    try:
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


def _slot(setup) -> dict:
    return _get(setup, "/slots")[0]


def _free(setup) -> dict | None:
    """The slot, when no other job uses it now."""
    slot = _slot(setup)
    if slot.get("is_processing"):
        return None
    task = slot.get("id_task")
    if _last_task is not None and task == _last_task:
        return slot
    end = time.monotonic() + QUIET
    while time.monotonic() < end:
        time.sleep(LOOK_EVERY)
        slot = _slot(setup)
        if slot.get("is_processing") or slot.get("id_task") != task:
            return None
    return slot


def up() -> bool:
    """It answers; it may still be busy with another job."""
    setup = _setup()
    try:
        return bool(setup and _slot(setup))
    except _GONE:
        return False


def answer(prompt: str, images: list[str] | None = None, num_predict: int = 2000, think: bool = False,
           on_text=None, on_start=None) -> dict | None:
    """{"text", "model", "stats", "capped"} (stats named as Ollama names them), or None. `images`: base64 JPEG.
    `think` is off: the 9B model was as good without it as the local one with it (6 of 8 on made-up
    payments, 2026-12-25), and it writes only about 6 words a second.
    `on_start(model)`: the server took the question.
    `on_text(kind, piece)`: each piece as it comes, kind "thinking" or "answer"."""
    global _last_task
    setup = _setup()
    if not setup:
        return None
    try:
        props = _get(setup, "/props")
        if images and not (props.get("modalities") or {}).get("vision"):
            return None
        slot = _free(setup)
        if slot is None:
            return None
        if len(prompt) // CHARS_A_TOKEN + num_predict + 1500 * len(images or []) > int(slot.get("n_ctx") or 0):
            return None
        content = prompt if not images else [{"type": "text", "text": prompt}] + [
            {"type": "image_url", "image_url": {"url": "data:image/jpeg;base64," + b}} for b in images]
        body = {"messages": [{"role": "user", "content": content}], "temperature": 0, "max_tokens": num_predict,
                "stream": True, "response_format": {"type": "json_object"},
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
        _last_task = _slot(setup).get("id_task")
    except _GONE:
        _last_task = None
    return {"text": "".join(text), "model": model + " (home server)", "stats": stats, "capped": reason == "length"}
