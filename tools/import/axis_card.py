"""Axis credit card payments into Pennywise: the owner scrolls the card page in
their own browser, card_capture.py takes pictures of it, readers/ reads them
on this PC, and nothing is saved before the owner sees the list and says yes.

One "page" is one list of the card site: the unbilled payments, or one past
statement. A page counts only when as many payments were read as it shows."""
from __future__ import annotations

import calendar
import json
import re
import secrets
import shutil
import subprocess
from datetime import date, datetime, timedelta
from pathlib import Path

import card_capture
from card_capture import ROOT

MONTHS = [m.upper() for m in calendar.month_abbr[1:]]
# A bill covers about a month; a payment can post some days late.
LONGEST_BILL = timedelta(days=70)


class Unclear(Exception):
    """The page was not read whole; the message says what to do."""


def rupees(minor: int) -> str:
    """-123456789 as "-₹12,34,567.89"."""
    whole, paise = divmod(abs(minor), 100)
    s = str(whole)
    head, tail = s[:-3], s[-3:]
    while head:
        head, tail = head[:-2], head[-2:] + "," + tail
    return f"{'-' if minor < 0 else ''}₹{tail}.{paise:02d}"


def read_pictures(folder: Path) -> dict:
    r = subprocess.run(["uv", "run", "--quiet", "--project", str(ROOT / "readers"), "python", "-m", "pwread.axiscard",
                        str(folder)], capture_output=True, text=True, timeout=1800)
    if r.returncode:
        raise SystemExit(f"The pictures could not be read. They are kept in {folder}\n{r.stderr.strip()[-600:]}")
    return json.loads(r.stdout)


def on_or_before(day: int, month: int, end: date) -> date | None:
    """The latest such day that is not after `end`."""
    for year in range(end.year, end.year - 5, -1):  # 29 February
        try:
            d = date(year, month, day)
        except ValueError:
            continue
        if d <= end:
            return d
    return None


def parse_month(text: str) -> date | None:
    """"Nov 2026" or "11/2026": the last day of that month."""
    m = re.fullmatch(r"\s*([A-Za-z]{3,9}|\d{1,2})[\s/.-]+(20\d\d)\s*", text)
    if not m:
        return None
    word = m.group(1)
    month = int(word) if word.isdigit() else MONTHS.index(word[:3].upper()) + 1 if word[:3].upper() in MONTHS else 0
    if not 1 <= month <= 12:
        return None
    year = int(m.group(2))
    return date(year, month, calendar.monthrange(year, month)[1])


def last_day(dates: list) -> date | None:
    """The latest date the page prints (a month alone counts to its end)."""
    out = []
    for y, m, d in dates:
        end = calendar.monthrange(y, m)[1]
        if d <= end:
            out.append(date(y, m, d or end))
    return max(out, default=None)


def check(got: dict, ask=input) -> None:
    """Raises Unclear unless every payment the page shows was read."""
    if len(got.get("counts") or []) > 1:
        raise Unclear("These pictures show two different lists. Scroll one list only.")
    if got["unsure"]:
        raise Unclear(f"{len(got['unsure'])} payment(s) were read in two ways (REF# {', '.join(got['unsure'][:3])}).")
    n, want = len(got["rows"]), got["count"]
    if want is None and n:
        answer = ask(f"   {n} payments were read, and the page shows no number. How many do you see on it? ").strip()
        want = int(answer) if answer.isdigit() else None
        if want is None:
            raise Unclear("The number of payments is not known.")
    if want is None:
        raise Unclear("No payment was read.")
    if n != want:
        raise Unclear(f"{n} of {want} payments were read.")


def dated(got: dict, end: date) -> list[dict]:
    """The rows with their full day, oldest first. `end`: no row is after it."""
    out = []
    for r in got["rows"]:
        d = on_or_before(r["day"], r["month"], end)
        if d is None or end - d > LONGEST_BILL:
            raise Unclear(f"{r['day']} {MONTHS[r['month'] - 1]} does not fit a list that ends on {end:%d %b %Y}.")
        out.append({**r, "on": d.isoformat()})
    # The page lists newest first, and the reader keeps its order.
    return sorted(out[::-1], key=lambda r: r["on"])


def show(rows: list[dict]) -> None:
    for r in rows:
        note = "   IN PROCESS, not saved yet" if r["pending"] else ""
        print(f"   {r['on']}  {rupees(r['amount_minor']):>14}  {r['text']}{note}")


def month_gaps(pages: list[list[dict]]) -> list[str]:
    """Stretches of more than a month without one payment between two lists."""
    spans = sorted((p[0]["on"], p[-1]["on"]) for p in pages if p)
    out = []
    for (_, a), (b, _) in zip(spans, spans[1:]):
        if date.fromisoformat(b) - date.fromisoformat(a) > timedelta(days=31):
            out.append(f"{a} to {b}")
    return out


def unique(pages: list[list[dict]]) -> list[dict]:
    """All pages as one list. The same list scrolled twice counts once; equal
    payments inside one list stay apart."""
    out: list[dict] = []
    for page in pages:
        have = [key(r) for r in out]
        for r in page:
            if key(r) in have:
                have.remove(key(r))
            else:
                out.append(r)
    return sorted(out, key=lambda r: r["on"])


def key(r: dict) -> tuple:
    return (r["ref"] or r["text"], r["on"], r["amount_minor"])


def agrees(shown: str, owed: int) -> bool:
    """Axis shows ₹5.31K or ₹1.2L for the exact amount (paise) owed."""
    m = re.fullmatch(r"([\d,]+)(?:\.(\d+))?([KL]?)", shown)
    if not m:
        return False
    unit = {"": 100, "K": 100_000, "L": 10_000_000}[m.group(3)]
    step = unit // 10 ** len(m.group(2) or "")
    value = int(m.group(1).replace(",", "")) * unit + int(m.group(2) or 0) * step
    return abs(value - owed) <= step


def parse_rupees(text: str) -> int | None:
    m = re.fullmatch(r"\s*(-?)₹?\s*([\d,]+)(?:\.(\d{1,2}))?\s*", text)
    if not m or not m.group(2).strip(","):
        return None
    minor = int(m.group(2).replace(",", "")) * 100 + int((m.group(3) or "0").ljust(2, "0"))
    return -minor if m.group(1) else minor


def ask_owed(rows: list[dict], shown: str, ask=input) -> int:
    """What is owed now, for the first save of a card. Payments from before the
    oldest list are unknown, so Axis's own number decides."""
    total = -sum(r["amount_minor"] for r in rows)
    print(f"\nThe payments add up to {rupees(total)} owed.")
    if shown and agrees(shown, total):
        print(f"Axis shows about ₹{shown} as Total Outstanding: that agrees.")
        return total
    if shown:
        print(f"Axis shows about ₹{shown} as Total Outstanding: older payments or bills are missing here.")
    while True:
        answer = ask("Exact Total Outstanding on the card page (for example 5312.40; Enter if it is the sum above): ")
        if not answer.strip():
            if shown:
                print("It does not agree with the page. Type the exact amount.")
                continue
            return total
        value = parse_rupees(answer)
        if value is not None:
            return value
        print("Type an amount such as 5312.40.")


class Run:
    """One sitting at the card page."""

    def __init__(self, folder: Path, title: str = card_capture.TITLE, ask=input, today: date | None = None,
                 scroll=card_capture.scroll, read=read_pictures):
        self.folder, self.title, self.ask, self.today = folder, title, ask, today or date.today()
        self.scroll, self.read = scroll, read
        self.pages: list[list[dict]] = []
        self.last4: set[str] = set()
        self.outstanding = ""

    def page(self, name: str, past: bool, folder: Path | None = None) -> list[dict] | None:
        """Scroll and read one list until it is whole; None when given up.
        `folder`: pictures taken before, read without scrolling."""
        where = folder or self.folder / name
        where.mkdir(mode=0o700, parents=True, exist_ok=True)
        if folder is None:
            self.scroll(where, self.title)
        while True:
            print("   Reading the pictures…", flush=True)
            got = self.read(where)
            try:
                rows = self.finish(got, past)
                break
            except Unclear as e:
                print(f"   {e}")
                again = self.ask("   Enter: scroll the same list again (if it fails twice, zoom the page in one step first). "
                                 "skip: leave this list out. ").strip().lower()
                if again == "skip":
                    return None
                self.scroll(where, self.title)
        if got["last4"]:
            self.last4.add(got["last4"])
        self.outstanding = self.outstanding or got["outstanding"]
        show(rows)
        spent = sum(r["amount_minor"] for r in rows if not r["pending"])
        print(f"   {len(rows)} payments, {rupees(spent)}")
        self.pages.append(rows)
        return rows

    def finish(self, got: dict, past: bool) -> list[dict]:
        if not past and not got["rows"] and not got["boxes"] and got["count"] in (None, 0):
            if got["count"] == 0 or self.ask("   No payment was seen. Is the list empty? (yes/no) ").strip().lower() == "yes":
                return []
        check(got, self.ask)
        if not past:
            return dated(got, self.today)
        if got["unbilled"]:
            raise Unclear("This is the unbilled list again. Open a past statement.")
        end = last_day(got["dates"])
        while end is None:
            end = parse_month(self.ask("   The page shows no year. Month and year this bill closed (for example Nov 2026): "))
        return dated(got, end)

    def past(self, until: str | None) -> None:
        """Past statements, newest first. `until`: stop once a list reaches
        back to this saved day (None: the owner says when)."""
        n = 0
        while True:
            days = [r["on"] for p in self.pages for r in p]
            if until and days and min(days) <= until:
                return
            n += 1
            print(f"\nPast statement {n}: open the {'newest' if n == 1 else 'next older'} statement's payments in the browser.")
            if self.ask("   Enter when they are on the screen, or type done if there is no older one: ").strip().lower() == "done":
                return
            self.page(f"past-{n:02d}", past=True)


def pick_card(seen: set[str], cards: list[str], ask=input) -> str:
    if len(seen) > 1:
        raise SystemExit(f"The pictures show more than one card ({', '.join('••' + s for s in sorted(seen))}); nothing was saved.")
    one = next(iter(seen), None)
    if one and (one in cards or not cards):
        return one
    print(f"Card read: {'••' + one if one else 'not readable'}. Axis cards in Pennywise: {', '.join('••' + c for c in cards) or 'none'}.")
    while True:
        answer = ask("Last 4 digits of the card: ").strip()
        if re.fullmatch(r"\d{4}", answer):
            return answer


def saved_cards(bank: dict) -> dict[str, str | None]:
    """{last4: the last saved day, or None}"""
    return {a["ext_ref"].rsplit(":", 1)[1]: a.get("last_on") for a in bank.get("accounts") or []
            if str(a.get("ext_ref", "")).startswith("axis:card:")}


def save(api, bank: dict, run: Run, ask=input) -> bool:
    """Show everything, ask, save. True when saved."""
    cards = saved_cards(bank)
    rows = [r for r in unique(run.pages) if not r["pending"]]
    if not rows:
        print("Nothing to save: no finished payment was read.")
        return False
    last4 = pick_card(run.last4, list(cards), ask)
    for gap in month_gaps(run.pages):
        print(f"Note: no payment between {gap}. Check that no statement is missing.")
    owed = None
    if not cards.get(last4):
        owed = ask_owed(rows, run.outstanding, ask)
    print(f"\nCard ••{last4}: {len(rows)} payments, {rows[0]['on']} to {rows[-1]['on']}.")
    if ask("Compare the list above with the page. Save it in Pennywise? (yes/no) ").strip().lower() != "yes":
        print("Nothing was saved.")
        return False
    body = {"cmd_id": secrets.token_hex(12), "last4": last4,
            "lines": [{"posted_on": r["on"], "text": r["text"], "amount_minor": r["amount_minor"]} for r in rows]}
    if owed is not None:
        body["owed"] = {"minor": owed, "on": run.today.isoformat()}
    r = api.call("POST", f"/api/v1/banks/{bank['id']}/card-lines", body)
    print(f"Saved: {r.get('added', 0)} new, {r.get('matched', 0)} already there, {r.get('held', 0)} to check in Pennywise.")
    return True


def clean(folder: Path, keep: bool) -> None:
    """Forget the pictures of a saved run (only a run folder of ours)."""
    if not keep and folder.resolve().parent == card_capture.SAMPLES.resolve():
        shutil.rmtree(folder, ignore_errors=True)
        print("The pictures were deleted.")


def taken_on(folder: Path) -> date | None:
    """The day a run folder was made (its name)."""
    try:
        return datetime.strptime(folder.name[:8], "%Y%m%d").date()
    except ValueError:
        return None


def read_card(api, bank: dict, full: bool, title: str = card_capture.TITLE, keep: bool = False, past: bool = False,
              old: Path | None = None, opened: bool = False) -> None:
    """The whole sitting. `full`: every past statement; else back to the last
    saved payment. `old`: a folder of pictures taken before."""
    if full and not past:
        print("Past statements are left out (--past reads them too).")
    if old:
        run = Run(old, title, today=taken_on(old))
        if run.page(old.name, past=False, folder=old) is None:
            raise SystemExit(f"Nothing was saved. The pictures are kept in {old}")
    else:
        card_capture.need_tools()
        if not opened:
            card_capture.open_login()
        run = Run(card_capture.new_folder(), title)
        print("\nThe card page: log in to Axis in your browser and open the credit card.")
        print("Scroll its first page once too, so that Total Outstanding is seen. Then open Unbilled Transactions.")
        input("   Enter when the browser shows the card: ")
        unbilled = run.page("unbilled", past=False)
        if unbilled is None:
            raise SystemExit(f"Nothing was saved. The pictures are kept in {run.folder}")
        known = saved_cards(bank)
        seen = next(iter(run.last4), None)
        until = None if full else known.get(seen) if seen in known else max(filter(None, known.values()), default=None)
        # Nothing saved yet, or everything asked for: the owner says when to stop.
        if past:
            run.past(until)
    if save(api, bank, run):
        clean(run.folder, keep)
    else:
        print(f"The pictures are kept in {run.folder}")
