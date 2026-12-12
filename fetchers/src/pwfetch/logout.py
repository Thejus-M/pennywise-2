"""Log out of a bank at the end of a fetch, also after a failure or a
cancel. Tries the bank's own logout control, then any visible "Log out" /
"Logout" / "Sign out" control, then confirms a "Are you sure?" box. Never
raises: the fetch result does not depend on it. Returns True when a logout
control was clicked."""
from __future__ import annotations

import re
from typing import Any, Callable

_WORDS = re.compile(r"^\s*(log\s*out|logout|sign\s*out)\s*$", re.I)
_CONFIRM = re.compile(r"^\s*(yes|ok|confirm|log\s*out|logout|sign\s*out)\s*$", re.I)


def log_out(page: Any, selectors: tuple[str, ...] = (), say: Callable[[str], None] | None = None,
            bank: str = "the bank") -> bool:
    if say:
        say(f"Logging out of {bank}…")
    clicked = False
    try:
        for sel in selectors:
            loc = page.locator(sel).first
            if loc.count() and loc.is_visible():
                loc.click(timeout=5000)
                clicked = True
                break
        if not clicked:
            loc = page.locator("a:visible, button:visible, [role=button]:visible, [role=menuitem]:visible").filter(
                has_text=_WORDS).first
            if loc.count():
                loc.click(timeout=5000)
                clicked = True
        if clicked:
            page.wait_for_timeout(1500)
            box = page.locator("[role=dialog] button:visible, .modal button:visible, mat-dialog-container button:visible").filter(
                has_text=_CONFIRM).first
            if box.count():
                box.click(timeout=5000)
                page.wait_for_timeout(1500)
    except Exception:  # noqa: BLE001 - a logout never fails a fetch
        pass
    if say:
        say(f"Logged out of {bank}." if clicked else f"No logout button was found on {bank}'s page.")
    return clicked
