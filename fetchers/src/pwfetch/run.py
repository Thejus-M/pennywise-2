"""Entry point the server runs: `uv run --project fetchers python -m pwfetch.run`.

Reads `hello` on stdin (credentials, the read window), logs in to the bank,
and writes what it reads as protocol lines (docs/PROTOCOL.md). It never opens
a database and never decides what is new: the server's matcher does that.

Banks (`hello.connector`):
- `sbi`: user id and password, a CAPTCHA, one OTP (savings and card);
- `hdfc`: a QR code scanned with the bank's app (`qr` messages), or a saved login and an OTP;
- `icici`: a saved login (user id and password), else a QR code (`qr` messages);
- `axis`: customer id and password, one OTP (savings and cards);
- `indmoney`: a one-time sign-in on INDmoney's own page (`need_input` kind
  `oauth`), then a token kept in `session_state` (the portfolio as balances).
"""
from __future__ import annotations
from . import screen, steps

import base64
import shutil
import signal
import sys
import tempfile
import traceback
from contextlib import suppress
from pathlib import Path

from .network import card_network
from .protocol import PROTOCOL, Cancelled, Channel, minor

VERSION = "0.2.0"

BANK_NAMES = {"sbi": "SBI", "hdfc": "HDFC", "icici": "ICICI", "axis": "Axis", "indmoney": "INDmoney"}


def _ask(ch: Channel, workdir: Path, bank: str = "SBI"):
    """The guard's prompt hook: an OTP, a CAPTCHA or a typed answer goes out
    as a protocol message and the answer comes back on stdin."""
    def ask(kind: str, prompt: str, digits: int, timeout: float) -> str | None:
        screen.asked()
        if kind == "otp":
            ch.send("need_otp", digits=digits or 6, channel="sms", hint=f"Type the OTP {bank} sent to your phone.")
            value = ch.wait_for("otp", timeout)
            return value
        if kind == "captcha":
            png = workdir / "captcha_raw.png"
            data = base64.b64encode(png.read_bytes()).decode() if png.exists() else ""
            ch.send("need_input", kind="captcha", png_b64=data)
            return ch.wait_for("input", timeout)
        # A question the bank asks (never a secret itself): shown as the label.
        ch.send("need_input", kind="text", png_b64="", prompt=" ".join(prompt.split())[:300])
        return ch.wait_for("input", timeout)

    return ask


def _savings(ch: Channel, page, window_from: str | None) -> int:
    from .banks.sbi import transactions

    ch.send("progress", stage="savings", msg="Reading the SBI savings account…")
    transactions.open_transactions(page)
    last4 = transactions.account_last4(page)
    transactions.wait_for_rows(page, expect_rows=bool(window_from))
    transactions.show_max_rows(page)
    transactions.wait_for_rows(page, expect_rows=bool(window_from))
    screen.keep(page, "Savings")
    rows = transactions.collect_all(page, stop_before=window_from,
                                   max_pages=500 if window_from else 2000)
    transactions.reconcile(rows)

    ref = f"sbi:savings:{last4}"
    ch.send("account", ext_ref=ref, kind="savings", last4=last4, name=f"SBI savings ••{last4}", currency="INR")
    # Rows come newest first; ordinal counts from the oldest, so it is stable
    # between reads that overlap.
    for i, t in enumerate(reversed(rows)):
        ch.send("line", ext_ref=ref, posted_on=transactions.iso(t.date), text=t.description,
                amount_minor=minor(t.amount), balance_minor=minor(t.balance),
                status_hint="settled", ordinal=i, raw=t.raw_amount)
    if rows:
        ch.send("balance", ext_ref=ref, as_of=transactions.iso(rows[0].date), amount_minor=minor(rows[0].balance))
    oldest = transactions.iso(rows[-1].date) if rows else window_from
    newest = transactions.iso(rows[0].date) if rows else window_from
    # complete: every line from `from` to `to` was read (the list was not cut off).
    ch.send("window", ext_ref=ref, **{"from": oldest, "to": newest}, complete=True)
    return len(rows)


def _card(ch: Channel, context, page, full: bool = False) -> int:
    from .banks.sbi import card, card_yono

    tile: dict = {}
    card_page = card_yono.open_card(context, page, lambda s, m: ch.send("progress", stage="card", msg=m), tile)
    try:
        # First fetch (or "read all history again"): every older statement too.
        read = card.read_card(card_page, lambda s, m: ch.send("progress", stage="card", msg=m), full=full)
        screen.keep(card_page, "Card")
        # The card page prints no limit; the tile of the home page does. Asked now, when the faces are drawn.
        if tile and not card_yono.one_card(card_page):
            tile = {}
        read.overview.update({k: v for k, v in tile.items() if not read.overview.get(k)})
        if read.last4 and not read.overview.get("credit_limit_total") and card_yono.one_card(card_page):
            more = card_yono.limit_of_services(card_page, lambda m: ch.send("progress", stage="card", msg=m))
            if more.get("credit_limit_total"):
                read.overview["credit_limit_total"] = more["credit_limit_total"]
    finally:
        if card_page is not page:
            with suppress(Exception):
                card_page.close()
    if not read.last4:
        raise RuntimeError("Couldn't read the card number; the card was skipped.")
    if not read.billed and not read.unbilled:
        raise RuntimeError("the card page showed no payments, so the card was skipped this time")
    ref = f"sbi:card:{read.last4}"
    ch.send("account", ext_ref=ref, kind="credit_card", last4=read.last4,
            name=f"SBI card ••{read.last4}", currency="INR", network=card_network(read.network))

    def fig(key: str) -> int | None:
        v = card.money_value(read.overview.get(key) or "")
        return minor(v) if v is not None else None

    ch.send("card_state", ext_ref=ref, as_of=None, outstanding=fig("total_outstanding"),
            unbilled=None, unsettled=None, credits=None, available=fig("available_limit"),
            limit=fig("credit_limit_total"), status_text=read.overview.get("payment_status", ""))
    closes, due = read.overview.get("billed_on"), card.parse_date(
        (read.overview.get("due_text") or "").removeprefix("Due on "))
    if closes or due:
        ch.send("card_cycle", ext_ref=ref, period_from=None, period_to=closes, due_on=due,
                statement_minor=fig("last_statement_amount"), min_due_minor=fig("minimum_due") or None)
    rows = sorted(read.billed + read.unbilled, key=lambda r: r.iso)
    for i, r in enumerate(rows):
        ch.send("line", ext_ref=ref, posted_on=r.iso, text=r.description, amount_minor=minor(r.amount),
                status_hint="settled", ordinal=i, raw=r.raw_amount)
    outstanding = fig("total_outstanding")
    if outstanding is not None and rows:
        # What you owe is a negative balance on a card account.
        ch.send("balance", ext_ref=ref, as_of=rows[-1].iso, amount_minor=-outstanding)
    if rows:
        ch.send("window", ext_ref=ref, **{"from": rows[0].iso, "to": rows[-1].iso}, complete=True)
    return len(rows)


def sbi(ch: Channel, hello: dict, workdir: Path) -> dict:
    from playwright.sync_api import sync_playwright

    from . import profile
    from .banks import guard
    from .banks.sbi import browser, config, login

    creds = hello.get("credentials") or {}
    username, password = creds.get("username", ""), creds.get("password", "")
    if not username or not password:
        raise guard.ActionNeeded("The SBI user id or password is missing.")
    from .banks.sbi import secq
    secq.ANSWERS = {k: v for k, v in (creds.get("answers") or {}).items() if k in secq.QUESTIONS and isinstance(v, str)}
    config.configure(username, password, workdir, lambda s, m, **_: ch.send("progress", stage=s, msg=m))
    guard.ASK = _ask(ch, workdir)
    window_from = (hello.get("window") or {}).get("from")
    counts = {"savings": 0, "card": 0}
    warnings: list[str] = []

    profile_dir = workdir / "profile"
    reused = profile.unpack(hello.get("session_state"), profile_dir)
    if reused:
        ch.send("progress", stage="starting", msg="Using this device's saved SBI browser.")

    with sync_playwright() as p:
        context, page = browser.launch_persistent(p, profile_dir, config.status)
        screen.attach(page, ch.send)  # live view for the owner
        try:
            guard.install_page_guards(context, page)
            logged_in = False
            try:
                ch.send("progress", stage="login", msg="Logging in to SBI…")
                login.open_login_page(page)
                # Set first: a cancel during the login still tries the logout.
                logged_in = True
                login.login(page)
                page.locator(login.DASHBOARD_READY).wait_for(state="visible", timeout=45000)
                screen.logged_in(page, "SBI")
                counts["savings"] = _savings(ch, page, window_from)
                try:
                    counts["card"] = _card(ch, context, page, full=not window_from)
                except Exception as exc:  # the card failing never costs the savings lines
                    if _is_cancel(exc):
                        raise
                    detail = exc.message if isinstance(exc, guard.FetchError) else guard.first_line(exc, 120)
                    print(f"card: {detail}", file=sys.stderr)
                    warnings.append(f"Card: {detail}")
            finally:
                screen.last(page)
                if logged_in:
                    from .logout import log_out
                    log_out(page, ("button.logout",), lambda m: ch.send("progress", stage="logout", msg=m), "SBI")
        finally:
            with suppress(Exception):
                context.close()
    # Only after a whole fetch: a half-done login must not replace a good profile.
    state = profile.pack(profile_dir)
    if state:
        ch.send("session_state", b64=state)
    return {"counts": counts, "warnings": warnings}


def _runner(bank: str):
    """The fetch for one bank; imported only when used."""
    if bank == "sbi":
        return sbi
    if bank == "hdfc":
        from .banks import guard
        from .banks.hdfc.fetch import run as hdfc_run

        def run_hdfc(ch, hello, workdir):
            # The SMS OTP of a saved login goes out as `need_otp`.
            guard.ASK = _ask(ch, workdir, "HDFC")
            return hdfc_run(ch, hello, workdir)

        return run_hdfc
    elif bank == "icici":
        from .banks.icici.fetch import run
    elif bank == "axis":
        from .banks.axis.fetch import run

        return lambda ch, hello, workdir: run(ch, hello, workdir, _ask(ch, workdir, "Axis"))
    else:
        from .banks.indmoney.fetch import run
    return run


def _is_cancel(exc: BaseException) -> bool:
    # Ours, the SBI code's own (a BaseException), or Ctrl+C.
    return isinstance(exc, (Cancelled, KeyboardInterrupt)) or type(exc).__name__ == "Cancelled"


def _fail(ch: Channel, exc: BaseException) -> int:
    from .banks.guard import ActionNeeded, FetchError, first_line

    if _is_cancel(exc):
        ch.send("error", code="cancelled", msg="Fetch cancelled.")
        return 130
    if isinstance(exc, ActionNeeded):
        ch.send("error", code="action_needed", msg=exc.message)
    elif isinstance(exc, FetchError):
        ch.send("error", code="fetch", msg=exc.message)
    else:
        traceback.print_exc(file=sys.stderr)
        ch.send("error", code="internal", msg=first_line(exc, 160))
    return 1


def main() -> int:
    ch = Channel.open()
    workdir = Path(tempfile.mkdtemp(prefix="pwfetch-"))
    workdir.chmod(0o700)

    def on_term(signum, frame):
        raise Cancelled("cancelled")

    signal.signal(signal.SIGTERM, on_term)
    try:
        hello = ch.read(timeout=30)
        if not hello or hello.get("t") != "hello" or hello.get("protocol") != PROTOCOL:
            ch.send("error", code="protocol", msg="expected hello")
            return 2
        ch.send("hello", protocol=PROTOCOL, connector=hello.get("connector", ""), version=VERSION)
        bank = hello.get("connector")
        if bank not in BANK_NAMES:
            ch.send("error", code="unsupported", msg="Pennywise cannot fetch from this bank.")
            return 2
        fetch = _runner(bank)
        steps.tell(ch.send)
        from .banks import guard
        guard.LOGIN_SENT = lambda: ch.send("login_sent")
        result = fetch(ch, hello, workdir)
        ch.send("end", ok=True, **result)
        return 0
    except BaseException as exc:  # noqa: BLE001 - every failure ends as one error line
        return _fail(ch, exc)
    finally:
        shutil.rmtree(workdir, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
