"""Shared test helpers. Every page here is synthetic HTML: no test ever
opens a real bank site (the browser fixture refuses every network request
a test did not route to its own fake page)."""
from __future__ import annotations

import importlib.util
import struct
import zlib
from pathlib import Path

import pytest

FIXTURES = Path(__file__).parent / "fixtures"


def make_png(seed: int, size: int = 8) -> bytes:
    """A tiny valid greyscale PNG that differs for each seed (a stand-in for
    a bank's QR image)."""
    raw = b"".join(b"\x00" + bytes(((x * 7 + y * 13 + seed * 31) % 256) for x in range(size)) for y in range(size))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 0, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def pytest_collection_modifyitems(items):
    """This test needs the Axis card reader (banks/axis/card.py). It runs by itself once that file is here."""
    if importlib.util.find_spec("pwfetch.banks.axis.card"):
        return
    for item in items:
        if item.name == "test_savings_failing_still_lists_the_card":
            item.add_marker(pytest.mark.skip(reason="the Axis card reader is not in this version"))


@pytest.fixture(scope="session")
def _browser():
    sync_playwright = pytest.importorskip("playwright.sync_api").sync_playwright
    with sync_playwright() as p:
        try:
            b = p.chromium.launch(headless=True)
        except Exception as exc:  # no browser build on this machine
            pytest.skip(f"no Chromium for Playwright: {type(exc).__name__}")
        yield b
        b.close()


@pytest.fixture
def page(_browser):
    """A fresh page whose network is closed: a request no test routed is aborted."""
    context = _browser.new_context(viewport={"width": 1366, "height": 900})
    context.route("**/*", lambda route: route.abort())
    pg = context.new_page()
    yield pg
    context.close()


def fixture_html(bank: str, name: str) -> str:
    return (FIXTURES / bank / name).read_text(encoding="utf-8")
