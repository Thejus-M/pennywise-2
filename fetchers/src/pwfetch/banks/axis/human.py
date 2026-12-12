"""Human-paced input: random pauses, a mouse that travels to the field, and
typing one key at a time with uneven gaps. Playwright's fill() sets a whole
value in one instant and click() jumps the mouse; a bank page can see both.
AXIS_FAST=1 turns the delays off (tests)."""
import os
import random
import time

from playwright.sync_api import Locator, Page

FAST = os.environ.get("AXIS_FAST") == "1"


def pause(low: float = 0.4, high: float = 1.4, page: Page | None = None) -> None:
    if FAST:
        return
    seconds = random.uniform(low, high)
    page.wait_for_timeout(seconds * 1000) if page is not None else time.sleep(seconds)


def move_to(locator: Locator) -> tuple[float, float] | None:
    """Move the mouse to a random point inside the element, in steps."""
    box = locator.bounding_box()
    if not box:
        return None
    x = box["x"] + box["width"] * random.uniform(0.25, 0.75)
    y = box["y"] + box["height"] * random.uniform(0.3, 0.7)
    locator.page.mouse.move(x, y, steps=1 if FAST else random.randint(12, 28))
    return x, y


def click(locator: Locator) -> None:
    locator.scroll_into_view_if_needed()
    point = move_to(locator)
    pause(0.15, 0.5)
    if point:
        locator.page.mouse.click(*point, delay=0 if FAST else random.randint(40, 130))
    else:
        locator.click()


def type_text(locator: Locator, text: str, clear: bool = True) -> None:
    """Click the field, then type `text` key by key. Longer gaps now and then,
    like a person looking at the keyboard."""
    click(locator)
    if clear:
        locator.fill("")
    for i, char in enumerate(text):
        locator.press_sequentially(char, delay=0)
        if FAST:
            continue
        time.sleep(random.uniform(0.07, 0.22) + (random.uniform(0.25, 0.7) if random.random() < 0.08 else 0))
    pause(0.3, 0.9)
