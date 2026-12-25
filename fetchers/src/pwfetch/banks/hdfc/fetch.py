"""HDFC: QR login, then the savings account and every credit card, written
as protocol lines (docs/PROTOCOL.md). Ported from the old
hdfc-statement-fetcher. Login is the saved customer ID and password plus an
SMS OTP (`need_otp`); without a saved login it is the QR code.

Never `page.goto()` once logged in: HDFC logs out on any full page load
("refresh/back button is disabled on NetBanking"). Only in-app clicks.
"""
from __future__ import annotations
from ... import probe, screen

import re
from contextlib import suppress
from datetime import date, timedelta
from pathlib import Path

from playwright.sync_api import Error as PlaywrightError

from ...network import card_network
from ...protocol import Channel, minor
from ...qr import QrSender
from ..guard import ActionNeeded, FetchError
from . import history, savings_history, browser, config, fetch_creditcard, fetch_savings, login, navigate, password_login, popups
from .parse_rows import normalize_row, parse_balance, parse_date


# A card spend gets its line only when it settles, days later, under its own (older) day. So a card is read
# back this many days before the last saved day; the server drops the lines it has.
LATE_DAYS = 10


def _day(text: str) -> str | None:
    """"1st Sept 2026" -> "2026-09-01"; None when there is no date in it."""
    with suppress(ValueError):
        return parse_date(re.sub(r"(\d)(st|nd|rd|th)\b", r"\1", text or "").strip())
    return None


def _rows(raws: list[dict], account_type: str, last4: str) -> list[dict]:
    """Scraped rows (newest first) as {date, merchant, amount, balance},
    oldest first. A row whose date or amount cannot be read stops the fetch:
    dropping it would make the balance wrong without a word."""
    out = []
    for r in reversed(raws):
        try:
            row = normalize_row(
                **{f: r[f] for f in ("date_text", "description_text", "amount_text", "dr_cr_text",
                                     "closing_balance_text") if f in r},
                account_type=account_type, last4=last4)
        except ValueError:
            raise FetchError("HDFC showed a line whose date or amount could not be read. "
                             "Nothing was saved. Fetch again.") from None
        out.append({**row, "raw": r.get("amount_text", "")})
    return out


def _savings(ch: Channel, page, window_from: str | None) -> tuple[int, list[str]]:
    ch.send("progress", stage="savings", msg="Reading the HDFC savings account…")
    popups.ensure_logged_in_still(page, "login")
    navigate.goto_savings(page)
    popups.ensure_logged_in_still(page, "opening savings")
    last4 = fetch_savings.fetch_savings_last4(page)
    if not last4:
        raise FetchError("Couldn't read the HDFC savings account number.")
    # Read before the walk pages forward: only the first page's newest row
    # carries today's balance.
    balance = fetch_savings.fetch_savings_balance(page)
    raws = fetch_savings.fetch_savings_rows(page, last4=last4, cutoff_date=window_from)
    probe.snap(page, "hdfc", "savings-list")
    screen.keep(page, "Savings")
    rows = _rows(raws, "checking", last4)
    warnings: list[str] = []
    if not window_from:
        # First fetch (or "read all history again"): every financial year
        # HDFC has a statement file for. Later fetches read only what is new.
        older, warnings = savings_history.read_years(
            page, lambda m: ch.send("progress", stage="savings", msg=m), ch.poll)
        rows = savings_history.add_recent(older, rows)

    ref = f"hdfc:savings:{last4}"
    ch.send("account", ext_ref=ref, kind="savings", last4=last4, name=f"HDFC savings ••{last4}", currency="INR")
    for i, r in enumerate(rows):
        bal = r.get("balance")
        ch.send("line", ext_ref=ref, posted_on=r["date"], text=r["merchant"], amount_minor=minor(r["amount"]),
                balance_minor=minor(bal) if bal is not None else None, status_hint="settled",
                ordinal=i, raw=r["raw"])
    if balance is not None and rows:
        ch.send("balance", ext_ref=ref, as_of=rows[-1]["date"], amount_minor=minor(balance))
    if rows:
        ch.send("window", ext_ref=ref, **{"from": rows[0]["date"], "to": rows[-1]["date"]}, complete=True)
    return len(rows), warnings


def _card(ch: Channel, page, tile: dict, index: int, total: int, window_from: str | None) -> tuple[int, str]:
    """One card. Returns (lines sent, warning or "")."""
    last4 = tile["last4"]
    label = f"{(tile.get('name') or 'card').strip()} ••{last4}"
    ch.send("progress", stage="card", msg=f"Reading {label} ({index + 1} of {total})…")
    popups.ensure_logged_in_still(page, label)
    navigate.open_creditcard_tile(page, index)
    navigate.open_overview_tab(page)
    overview = fetch_creditcard.fetch_creditcard_overview(page, debug_suffix=str(index))
    screen.keep(page, f"Card ••{last4}, overview")
    navigate.open_unbilled_tab(page)
    navigate.open_settled_tab(page)
    # The whole unbilled list (one cycle), not only the new days: see LATE_DAYS.
    raws = fetch_creditcard.fetch_creditcard_rows(page, last4=last4)
    probe.snap(page, "hdfc", f"card-{index}-list")
    screen.keep(page, f"Card ••{last4}, payments")
    rows = _rows(raws, "credit", last4)
    if not window_from:
        # First fetch (or "read all history again"): every past statement too.
        past, _complete = history.card_months(
            page, lambda m: ch.send("progress", stage="card", msg=f"{label}: {m}"), ch.poll)
        rows = sorted(rows + history.merge(rows, _rows(past, "credit", last4)), key=lambda r: r["date"])
    # Payments up to the last bill day left the unbilled list: they are on the
    # past statements. Without them a fetch after the bill day misses payments.
    billed = history.last_bill_day(overview.get("billing_cycle", ""), date.today())
    quiet = not rows  # HDFC said "no settled transactions" (else the read above stops)
    missed = ""
    back_to = (date.fromisoformat(window_from) - timedelta(days=LATE_DAYS)).isoformat() if window_from else ""
    if window_from and (billed is None or window_from <= billed.isoformat()):
        try:
            past, complete = history.card_months(
                page, lambda m: ch.send("progress", stage="card", msg=f"{label}: {m}"), ch.poll,
                since=date.fromisoformat(back_to))
        except PlaywrightError:
            past, complete = [], False
        older = [r for r in _rows(past, "credit", last4) if r["date"] >= back_to]
        rows = sorted(rows + history.merge(rows, older), key=lambda r: r["date"])
        quiet = complete and not rows
        if not complete:
            missed = f"Card ••{last4}: a past statement could not be read, so billed payments can be missing. Fetch again."
    unmarked = sum(1 for r in raws if not (r.get("dr_cr_text") or "").strip())

    def fig(key: str) -> int | None:
        v = parse_balance(overview.get(key) or "")
        return minor(v) if v is not None else None

    ref = f"hdfc:card:{last4}"
    ch.send("account", ext_ref=ref, kind="credit_card", last4=last4, name=f"HDFC card ••{last4}", currency="INR",
            network=card_network(tile.get("name")), quiet=quiet)
    outstanding = fig("total_outstanding")
    bill = history.last_bill(overview.get("billing_cycle", ""), overview.get("due_text", ""), date.today())
    ch.send("card_state", ext_ref=ref, as_of=date.today().isoformat(), outstanding=outstanding,
            unbilled=fig("unbilled_amount"), unsettled=fig("unsettled_amount"), purchases=fig("unbilled_purchases"),
            credits=fig("unbilled_credits"), available=fig("available_limit"),
            limit=fig("credit_limit_total"), status_text=overview.get("payment_status", ""),
            last_payment=fig("last_payment_amount"), last_payment_on=_day(overview.get("last_payment_date", "")),
            statement_day=bill["statement_day"])
    if fig("last_statement_amount") is not None:
        iso = {k: bill[k].isoformat() if bill[k] else None for k in ("opens", "closes", "due")}
        ch.send("card_cycle", ext_ref=ref, period_from=iso["opens"], period_to=iso["closes"], due_on=iso["due"],
                statement_minor=fig("last_statement_amount"), min_due_minor=None)
    for i, r in enumerate(rows):
        ch.send("line", ext_ref=ref, posted_on=r["date"], text=r["merchant"], amount_minor=minor(r["amount"]),
                status_hint="settled", ordinal=i, raw=r["raw"])
    if outstanding is not None:
        # What you owe is a negative balance on a card account.
        ch.send("balance", ext_ref=ref, as_of=date.today().isoformat(), amount_minor=-outstanding)
    if rows:
        ch.send("window", ext_ref=ref, **{"from": rows[0]["date"], "to": rows[-1]["date"]}, complete=True)
    warning = (f"Card ••{last4}: {unmarked} lines had no debit or credit mark; they were read as spends."
               if unmarked else "")
    warning = " ".join(w for w in (warning, missed) if w)
    return len(rows), warning


def run(ch: Channel, hello: dict, workdir: Path) -> dict:
    from playwright.sync_api import sync_playwright

    config.configure(workdir)
    creds = hello.get("credentials") or {}
    username, password = creds.get("username", ""), creds.get("password", "")
    window_from = (hello.get("window") or {}).get("from")
    if not window_from:
        # The first fetch reads everything HDFC still shows.
        fetch_savings.MAX_PAGES = fetch_creditcard.MAX_SCROLLS = 2000
    counts = {"savings": 0, "cards": 0}
    warnings: list[str] = []
    qr = QrSender(ch.send, login.FIRST_QR_TTL_S, bank="hdfc")

    def status(stage: str, msg: str) -> None:
        ch.send("progress", stage=stage, msg=msg)

    with sync_playwright() as p:
        status("starting", "Opening HDFC NetBanking…")
        b, context, page = browser.open_context(p, lambda s, m, **_: status(s, m))
        screen.attach(page, ch.send)  # live view for the owner
        logged_in = False
        try:
            try:
                if username and password:
                    password_login.password_login(page, username, password, ch.poll, status)
                else:
                    login.qr_login(page, qr, ch.poll, status)
            except BaseException:
                screen.last(page)  # before the login page loads again
                login.abandon_session(page)
                raise
            logged_in = True
            screen.logged_in(page, "HDFC")
            counts["savings"], notes = _savings(ch, page, window_from)
            warnings.extend(notes)

            ch.send("progress", stage="card", msg="Reading your HDFC credit cards…")
            popups.ensure_logged_in_still(page, "savings")
            try:
                navigate.goto_creditcard_list(page)
                tiles = navigate.list_creditcard_tiles(page)
            except ActionNeeded:
                raise
            except (FetchError, PlaywrightError):
                # The savings lines are read: keep them.
                tiles = []
                warnings.append("HDFC's credit cards page did not open, so no card was read this time. Fetch again.")
            if any(not t["last4"] for t in tiles):
                warnings.append("A credit card's number could not be read; that card was skipped.")
            tiles = [t for t in tiles if t["last4"]]
            for i, tile in enumerate(tiles):
                # One card failing keeps the savings lines and the other cards.
                try:
                    n, warning = _card(ch, page, tile, i, len(tiles), window_from)
                    counts["cards"] += n
                    if warning:
                        warnings.append(warning)
                except ActionNeeded:
                    raise
                except (FetchError, RuntimeError, PlaywrightError) as exc:
                    msg = exc.message if isinstance(exc, FetchError) else "the card page changed"
                    screen.trouble(page, f"Card ••{tile['last4']} was not read")
                    warnings.append(f"Card ••{tile['last4']}: {msg}")
                if i < len(tiles) - 1:
                    try:
                        navigate.goto_creditcard_list(page)
                    except ActionNeeded:
                        raise
                    except (FetchError, PlaywrightError):
                        warnings.append("HDFC's credit cards page did not open again, so the other cards were not read. "
                                        "Fetch again.")
                        break

            status("logout", "Logging out of HDFC…")
            navigate.logout(page)
            logged_in = False
        finally:
            if logged_in:
                screen.last(page)
                status("logout", "Logging out of HDFC…")
                with suppress(Exception):
                    navigate.logout(page)
            with suppress(Exception):
                context.close()
            with suppress(Exception):
                b.close()
    return {"counts": counts, "warnings": warnings}
