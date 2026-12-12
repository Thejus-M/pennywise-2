"""A one-time look at a bank page's controls, to learn how to pick a date
range (build: full history on the first fetch).

Only when the server sets PW_PROBE_DIR (a folder bound writable into the
sandbox). It writes the page's controls: tag, role, label text, id, name,
class, placeholder and the option texts of a <select>. Every digit is masked
and texts are cut short. No table cell, amount, narration or name from the
statement is written: only buttons, links, tabs, inputs and selects, and
only the ones whose words are about dates, periods, filters or statements
(or all of them when there are few). Never fails a fetch.
"""
from __future__ import annotations

import json
import os
import re
from pathlib import Path
from typing import Any

_JS = r"""
() => {
  const mask = (s) => (s || '').replace(/\d/g, '#').replace(/\s+/g, ' ').trim().slice(0, 60);
  const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
  const sel = 'button, a, select, input, [role=tab], [role=button], [role=option], [role=combobox], [role=menuitem], mat-select, label';
  const out = [];
  for (const e of document.querySelectorAll(sel)) {
    if (e.closest('table, tbody, tr, td')) continue;   // never the statement itself
    const item = {
      tag: e.tagName.toLowerCase(), role: e.getAttribute('role') || '', visible: vis(e),
      text: mask(e.innerText || e.value || ''), aria: mask(e.getAttribute('aria-label')),
      id: mask(e.id), name: mask(e.getAttribute('name')), cls: mask(e.className && e.className.baseVal === undefined ? e.className : ''),
      type: e.getAttribute('type') || '', placeholder: mask(e.getAttribute('placeholder')),
      fcn: mask(e.getAttribute('formcontrolname')),
    };
    if (e.tagName === 'SELECT') item.options = [...e.options].map((o) => mask(o.text)).slice(0, 30);
    if (item.type === 'password') item.text = '';
    out.push(item);
  }
  return out;
}
"""
_WORDS = re.compile(r"date|period|range|from|to\b|filter|statement|month|year|day|custom|search|download|"
                    r"view|history|duration|select|apply|go\b|submit|calendar|older|more|next|prev", re.I)


def enabled() -> bool:
    return bool(os.environ.get("PW_PROBE_DIR"))


def snap(page: Any, bank: str, stage: str) -> None:
    folder = os.environ.get("PW_PROBE_DIR")
    if not folder:
        return
    try:
        items = page.evaluate(_JS)
        if len(items) > 120:
            items = [i for i in items if _WORDS.search(" ".join(str(v) for v in i.values()))]
        url = re.sub(r"\d", "#", page.url.split("?")[0])[:120]
        path = Path(folder) / f"{bank}-{stage}.json"
        path.write_text(json.dumps({"url": url, "controls": items}, indent=1), encoding="utf-8")
    except Exception:  # noqa: BLE001 - a probe never stops a fetch
        pass


def click_and_snap(page: Any, bank: str, stage: str, pattern: str) -> None:
    """Click the first visible control whose text matches `pattern` (a filter
    or date-range opener), then snap again. Escape closes it afterwards."""
    if not enabled():
        return
    try:
        loc = page.locator("button:visible, a:visible, [role=button]:visible, [role=tab]:visible").filter(
            has_text=re.compile(pattern, re.I)).first
        if loc.count():
            loc.click(timeout=5000)
            page.wait_for_timeout(1500)
            snap(page, bank, stage)
            page.keyboard.press("Escape")
            page.wait_for_timeout(500)
    except Exception:  # noqa: BLE001
        pass


_SHAPE_JS = r"""
() => {
  // Shape only: how often each tag.class appears. No text at all.
  const n = {};
  for (const e of document.querySelectorAll('main *, [role=main] *, body *')) {
    const c = (typeof e.className === 'string' ? e.className : '').split(/\s+/).filter((x) => x && !/\d/.test(x)).slice(0, 3).join('.');
    const k = e.tagName.toLowerCase() + (c ? '.' + c : '');
    n[k] = (n[k] || 0) + 1;
  }
  return Object.entries(n).filter(([, v]) => v >= 3).sort((a, b) => b[1] - a[1]).slice(0, 150);
}
"""
_CAL_JS = r"""
() => [...document.querySelectorAll('ngb-datepicker select, .ngb-dp-navigation-select select, [class*=datepicker] select, [class*=calendar] select')]
  .map((s) => ({ cls: (s.className || '').slice(0, 60), aria: s.getAttribute('aria-label') || '', options: [...s.options].map((o) => o.text.trim()).slice(0, 60) }))
"""


def shape(page: Any, bank: str, stage: str) -> None:
    folder = os.environ.get("PW_PROBE_DIR")
    if not folder:
        return
    try:
        data = {"url": re.sub(r"\d", "#", page.url.split("?")[0])[:120], "shape": page.evaluate(_SHAPE_JS)}
        try:
            data["calendar_selects"] = page.evaluate(_CAL_JS)  # years/months only
        except Exception:  # noqa: BLE001
            pass
        (Path(folder) / f"{bank}-{stage}.json").write_text(json.dumps(data, indent=1), encoding="utf-8")
    except Exception:  # noqa: BLE001
        pass


def _step(page: Any, fn) -> bool:
    try:
        fn()
        page.wait_for_timeout(2500)
        return True
    except Exception:  # noqa: BLE001
        return False


def hdfc_range(page: Any) -> None:
    """Walk HDFC's Download Statements page: Custom Date, its calendar, then a
    Previous Financial Year search; snap labels and shape after each step."""
    if not enabled():
        return
    link = page.locator("a:visible, button:visible, [role=button]:visible").filter(
        has_text=re.compile(r"download statement", re.I)).first
    if not _step(page, lambda: link.click(timeout=8000)):
        return
    sel = page.locator("select:has(option:text-is('Custom Date'))").first
    _step(page, lambda: sel.select_option(label="Custom Date"))
    snap(page, "hdfc", "range-custom")
    _step(page, lambda: page.locator("button[aria-label='Toggle Date popup']").first.click(timeout=5000))
    shape(page, "hdfc", "range-calendar")
    page.keyboard.press("Escape")
    _step(page, lambda: sel.select_option(label="Previous Financial Year"))
    btn = page.locator("button:visible").filter(has_text=re.compile(r"^\s*(view|search|go|submit|apply)\s*$", re.I)).first
    _step(page, lambda: btn.click(timeout=5000))
    snap(page, "hdfc", "range-result")
    shape(page, "hdfc", "range-result-shape")


def sbi_range(page: Any) -> None:
    """Open SBI's 'Select Duration' and its choices; snap labels after each."""
    if not enabled():
        return
    if not _step(page, lambda: page.locator("button.duration").first.click(timeout=8000)):
        return
    snap(page, "sbi", "duration-open")
    _panel(page, "sbi", "duration-panel")
    _step(page, lambda: page.locator("mat-select, [role=combobox]").first.click(timeout=5000))
    snap(page, "sbi", "duration-options")
    page.keyboard.press("Escape")
    page.keyboard.press("Escape")


_PANEL_JS = r"""
() => [...document.querySelectorAll('.cdk-overlay-container, [class*=duration], [class*=Duration], mat-dialog-container, [role=dialog]')]
  .filter((e) => e.getBoundingClientRect().height > 0 && !e.closest('table'))
  .map((e) => ({ cls: (typeof e.className === 'string' ? e.className : '').replace(/\d/g, '#').slice(0, 80),
                 text: (e.innerText || '').replace(/\d/g, '#').replace(/\s+/g, ' ').trim().slice(0, 600) }))
"""


def _panel(page: Any, bank: str, stage: str) -> None:
    """Visible text of an open choice panel (date choices), every digit masked."""
    folder = os.environ.get("PW_PROBE_DIR")
    if not folder:
        return
    try:
        (Path(folder) / f"{bank}-{stage}.json").write_text(json.dumps(page.evaluate(_PANEL_JS), indent=1), encoding="utf-8")
    except Exception:  # noqa: BLE001
        pass


def sbi_card(page: Any) -> None:
    """After the card was read: the card page's controls, then each control
    that may lead to older statements (labels and layout only)."""
    if not enabled():
        return
    snap(page, "sbi", "card-txns")
    shape(page, "sbi", "card-txns-shape")
    _panel(page, "sbi", "card-panels")
    for n, pat in enumerate([r"statement", r"previous|past|older|history", r"month|period|cycle|date"]):
        loc = page.locator("a:visible, button:visible, [role=tab]:visible, li:visible, select:visible, mat-select:visible").filter(
            has_text=re.compile(pat, re.I))
        try:
            if loc.count():
                loc.first.click(timeout=5000)
                page.wait_for_timeout(2500)
                snap(page, "sbi", f"card-try{n}")
                shape(page, "sbi", f"card-try{n}-shape")
                _panel(page, "sbi", f"card-try{n}-panels")
                page.keyboard.press("Escape")
        except Exception:  # noqa: BLE001
            pass


_AROUND_JS = r"""
sel => { const b = document.querySelector(sel); if (!b) return null;
  let e = b; for (let i = 0; i < 3 && e.parentElement; i++) e = e.parentElement;
  return { cls: (typeof e.className === 'string' ? e.className : '').replace(/\d/g, '#').slice(0, 120),
           text: (e.innerText || '').replace(/\d/g, '#').replace(/\s+/g, ' ').trim().slice(0, 400),
           disabled: b.disabled, rows: document.querySelectorAll('table tbody tr').length } }
"""


def around(page: Any, bank: str, stage: str, selector: str) -> None:
    """Masked text of the controls around `selector` (what a period button
    pages through), and the table row count."""
    folder = os.environ.get("PW_PROBE_DIR")
    if not folder:
        return
    try:
        (Path(folder) / f"{bank}-{stage}.json").write_text(json.dumps(page.evaluate(_AROUND_JS, selector), indent=1), encoding="utf-8")
    except Exception:  # noqa: BLE001
        pass
