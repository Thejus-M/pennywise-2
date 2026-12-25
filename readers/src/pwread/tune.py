"""The server's model settings (crates/server/src/tune.rs), for this one job; and what models there are.
Applied before parse.py and guess.py are imported: those take the model's name when they load."""
from __future__ import annotations

import json
import urllib.request
from pathlib import Path

from . import home_llm, llm


def use(s) -> None:
    if not isinstance(s, dict):
        return
    home_llm.ON = s.get("ai_home") is not False
    home_llm.WAIT = 60.0 * float(s.get("ai_wait", 3))
    home_llm.QUIET = float(s.get("ai_quiet", 20))
    home_llm.READS_PHOTOS = str(s.get("ai_photo_models") or "").strip().lower()
    if "home" in s:  # not this computer's own: the one of the bill's owner, or none
        home_llm.HOME = s["home"] or {}
    llm.LOCAL = s.get("ai_local") is not False
    llm.DEFAULT_VISION_MODEL = llm.VISION_MODEL_GEMMA = str(s.get("ai_model") or llm.DEFAULT_VISION_MODEL).strip()
    llm.THINK = s.get("ai_think") is not False
    llm.KEEP_ALIVE = f"{int(s.get('ai_keep', 30))}m"
    llm.MAX_WIDTH = int(s.get("ai_width", 896))


def models() -> dict:
    """{"home": {"model", "photos", "busy"} or None, "here": [names]}"""
    home, here = None, []
    setup = home_llm._setup()
    try:
        if setup:
            props = home_llm._get(setup, "/props")
            home = {"model": Path(str(props.get("model_path") or "")).name.removesuffix(".gguf"), "photos": home_llm.sees(props),
                    "busy": bool(home_llm._slot(setup).get("is_processing"))}
    except home_llm._GONE:
        home = None
    try:
        with urllib.request.urlopen(f"{llm.OLLAMA_URL}/api/tags", timeout=4) as r:
            here = sorted(str(m["name"]) for m in json.loads(r.read())["models"])
    except (OSError, ValueError, KeyError, TypeError):
        pass
    return {"home": home, "here": here}
