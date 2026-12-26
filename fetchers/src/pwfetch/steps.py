"""What the fetch does on the bank's page, in words, for the fetch log: which button it clicks, which
page it opens, which field it fills (the owner's order of 2026-12-26).

The words come from the page: digits are covered, and what is typed is never said. A label of one or two
characters is a key of an on-screen keyboard, so it is not named. The server keeps these lines in the
owner's encrypted vault with the record of the fetch, and nowhere else (docs/PROTOCOL.md, `detail`).
"""
from __future__ import annotations

import re
from typing import Any, Callable

from .protocol import Cancelled

_SAY: Callable[[str], None] | None = None
# The words on the thing itself, else those of its picture; of a field, its name and never its value.
_LABEL = """e => {
  const near = (x) => x.getAttribute('aria-label') || x.getAttribute('alt') || x.getAttribute('title') || '';
  if (/^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName) && !/^(button|submit)$/.test(e.type))
    return near(e) || e.getAttribute('placeholder') || (e.labels && e.labels[0] && e.labels[0].innerText) || e.name || '';
  const own = (e.innerText || '').trim().split('\\n')[0];
  const pic = e.querySelector('[aria-label], [alt], [title]');
  return near(e) || own || (/^(button|submit)$/.test(e.type) && e.value) || (pic ? near(pic) : '') || '';
}"""
LABEL_MS = 400


def _name(locator: Any, what: str) -> str:
    try:
        label = " ".join(str(locator.evaluate(_LABEL, timeout=LABEL_MS) or "").split())
    except Cancelled:
        raise
    except Exception:  # noqa: BLE001 - not there yet, or more than one: the click says so itself
        return f"a {what}"
    label = re.sub(r"\d", "•", label)
    return f'"{label[:60]}"' if len(label) > 2 else f"a {what}"


def _say(text: str) -> None:
    if _SAY is not None:
        try:
            _SAY(text)
        except Cancelled:
            raise
        except Exception:  # noqa: BLE001 - a line of the log is never worth a fetch
            pass


def _told(kind: type, method: str, words: Callable[[Any, tuple], str]) -> None:
    do = getattr(kind, method)
    if getattr(do, "told", False):
        return

    def told(self: Any, *args: Any, **kw: Any) -> Any:
        text = words(self, args) if _SAY is not None else ""
        if text:
            _say(text)
        try:
            return do(self, *args, **kw)
        except Exception as exc:
            if text and not isinstance(exc, Cancelled):
                _say(f"That did not work ({type(exc).__name__}): {text}")
            raise

    told.told = True  # type: ignore[attr-defined]
    setattr(kind, method, told)


def _address(url: str) -> str:
    return re.sub(r"\d{3,}", "•", re.sub(r"[?#].*$", "", str(url)))[:120]


def tell(send: Callable[..., None]) -> None:
    """From now on each click, fill, choice and page of this fetch is a line of its log."""
    global _SAY
    from playwright import sync_api

    # Axis runs in Patchright, whose classes are its own.
    libraries = [sync_api]
    try:
        from patchright import sync_api as patched
        libraries.append(patched)
    except ImportError:
        pass
    _SAY = lambda text: send("progress", stage="detail", msg=text, detail=True)  # noqa: E731
    for lib in libraries:
        _told(lib.Locator, "click", lambda s, a: f"Click {_name(s, 'button')}")
        _told(lib.Locator, "check", lambda s, a: f"Tick {_name(s, 'box')}")
        _told(lib.Locator, "fill", lambda s, a: f"Fill in {_name(s, 'field')}" if a and a[0] else "")
        _told(lib.Locator, "select_option", lambda s, a: f"Choose in {_name(s, 'list')}")
        _told(lib.Page, "goto", lambda s, a: f"Open {_address(a[0])}" if a else "")
