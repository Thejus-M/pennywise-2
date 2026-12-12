"""Deterministic (no AI/LLM) parsing of raw scraped statement rows into the
row shape used by omarchy-transactions' Model.js:

  id, date, merchant, amount, currency, bank, accountType, last4,
  source, rawStatementRowId, tracked

Every function here is pure string/regex/date logic — nothing calls out to
any model or external service.
"""
from __future__ import annotations

import hashlib
import re
from datetime import datetime

# HDFC statement dates seen in the wild come in a few formats; try each.
_DATE_FORMATS = ["%d %b %Y", "%d/%m/%Y", "%d-%m-%Y", "%d %B %Y", "%Y-%m-%d"]

# HDFC's real UI spells September as "Sept" (4 letters), not the standard
# 3-letter "%b" abbreviation Python expects — confirmed from a live page
# ("01 Sept 2026"). Normalize before matching rather than adding a whole
# extra format just for one month.
_MONTH_FIXUPS = {"Sept": "Sep"}


def parse_date(text: str) -> str:
    """'01 Sep 2026' / '01 Sept 2026' / '01/09/2026' / '01-09-2026' -> '2026-09-01'."""
    cleaned = text.strip()
    for wrong, right in _MONTH_FIXUPS.items():
        cleaned = re.sub(rf"\b{wrong}\b", right, cleaned, flags=re.IGNORECASE)
    for fmt in _DATE_FORMATS:
        try:
            return datetime.strptime(cleaned, fmt).strftime("%Y-%m-%d")
        except ValueError:
            continue
    raise ValueError(f"Unrecognized date format: {text!r}")


_AMOUNT_RE = re.compile(r"[-+]?[\d,]+\.?\d*")

# Channel-routed transfers (NEFT/IMPS/RTGS/...) carry the Dr/Cr marker as
# part of their own fixed-format description prefix, e.g.
# "NEFT CR-ICICI...-REGULAR SALARY" or "IMPS DR-...". Used only as a
# fallback when the dedicated Dr/Cr <span> didn't resolve one — confirmed
# on real data: a salary "NEFT CR-..." row came through with an empty
# dr_cr_text and silently defaulted to a debit, recording a salary credit
# as a spend. A broader version of this bug is still open — see
# fetch_savings.py's module docstring and fetch_savings_debug_dump():
# EVERY savings credit without a channel prefix (interest paid, UPI
# received, etc.) comes through misclassified as a debit, not just this
# one case, and the actual cause isn't confirmed yet (a plausible-looking
# .inner_text()-on-a-hidden-element theory did NOT reproduce in an
# isolated test, so it was wrong, or at least not the whole story).
# Anchored to the start of the description and restricted to known
# channel names so it can't misfire on a merchant name that happens to
# contain "cr"/"dr" (e.g. "DR REDDY").
_CHANNEL_PREFIX_RE = re.compile(r"^(NEFT|IMPS|RTGS|ECS|ACH|NACH)\s+(CR|DR)\b", re.IGNORECASE)


# Card-payment wording on a card's own row (the bank's name for money paid into the card).
_CARD_PAYMENT_RE = re.compile(r"credit card payment|\bcc payment\b|payment received|\bbbps\b|\bbppy\b", re.IGNORECASE)


def parse_amount(amount_text: str, dr_cr_text: str = "", description_text: str = "") -> float:
    """'₹1,234.56' + 'Dr' -> -1234.56 ; '1,234.56' + 'Cr' -> 1234.56.

    Falls back, in order, to: the Dr/Cr marker embedded in a channel-routed
    transfer's own description prefix (see _CHANNEL_PREFIX_RE), then a
    leading +/- sign on amount_text itself, or a 'Dr'/'Cr'/'-' suffix
    embedded directly in amount_text, when dr_cr_text isn't given
    separately or came back empty.
    """
    combined = f"{amount_text} {dr_cr_text}".strip()
    match = _AMOUNT_RE.search(amount_text.replace(",", ""))
    if not match:
        raise ValueError(f"No numeric amount found in {amount_text!r}")
    value = abs(float(match.group().replace(",", "")))

    is_debit = bool(re.search(r"\bdr\b|\bdebit\b|^-", combined, re.IGNORECASE))
    is_credit = bool(re.search(r"\bcr\b|\bcredit\b|^\+", combined, re.IGNORECASE))

    if is_debit and not is_credit:
        return -value
    if is_credit and not is_debit:
        return value

    channel_match = _CHANNEL_PREFIX_RE.match(description_text.strip())
    if channel_match:
        return value if channel_match.group(2).upper() == "CR" else -value

    # No explicit marker: honor an embedded sign, default to debit (spend)
    # since that's the overwhelming majority of statement rows.
    if match.group().strip().startswith("-"):
        return -value
    if match.group().strip().startswith("+"):
        return value
    return -value


def make_row_id(*parts: str) -> str:
    """Stable id for a raw row, so re-fetching the same statement window
    doesn't produce duplicate transactions downstream."""
    digest = hashlib.sha256("|".join(parts).encode("utf-8")).hexdigest()
    return digest[:16]


def parse_balance(balance_text: str) -> float | None:
    """'₹1,000.00' -> 1000.0, and None when there is no figure in it (a
    row scraped from a page that doesn't print a running balance)."""
    if not balance_text:
        return None
    match = _AMOUNT_RE.search(str(balance_text).replace(",", ""))
    if not match:
        return None
    value = float(match.group())
    return -value if "-" in str(balance_text) and value > 0 else value


def normalize_row(
    *,
    date_text: str,
    description_text: str,
    amount_text: str,
    dr_cr_text: str = "",
    closing_balance_text: str = "",
    account_type: str,
    last4: str,
    bank: str = "HDFC",
    currency: str = "INR",
) -> dict:
    """Raw scraped strings -> the Model.js row shape. `closing_balance_text`
    is the running balance printed beside the amount on a savings row; a
    credit-card row has none and leaves `balance` None."""
    date_iso = parse_date(date_text)
    amount = parse_amount(amount_text, dr_cr_text, description_text)
    # A payment to the card is money in, whatever the row's icon says: HDFC's Unsettled tab gave two
    # "Credit Card Payment" rows (2026-11-30) a debit sign, so each payment counted
    # as spending twice (the bank debit and the card "debit") and never paired as a transfer.
    if account_type == "credit" and _CARD_PAYMENT_RE.search(description_text or ""):
        amount = abs(amount)
    merchant = " ".join(description_text.split())  # collapse odd whitespace
    # A card row's id must not depend on how the page draws its debit/credit mark: HDFC dropped the icon
    # on 2026-11-30, every row read without it got a new id and was saved a second time (many copies).
    # With no mark, the id uses the text the old ids were made with, from the sign decided above.
    id_mark = dr_cr_text
    if account_type == "credit" and not (dr_cr_text or "").strip():
        id_mark = "debit icon" if amount < 0 else "credit icon"
    row_id = make_row_id(date_text, description_text, amount_text, id_mark, last4)

    return {
        "id": f"hdfc-{row_id}",
        "date": date_iso,
        "merchant": merchant,
        "amount": amount,
        "currency": currency,
        "bank": bank,
        "accountType": account_type,
        "last4": last4,
        "source": "bank-scrape",
        "rawStatementRowId": row_id,
        "tracked": False,
        "balance": parse_balance(closing_balance_text),
    }
