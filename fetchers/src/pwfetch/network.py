"""The card network (Visa, RuPay, ...) a bank's card page shows, so the app can
draw its mark. Only what the page prints: no match gives "", never a guess."""

from __future__ import annotations

import re

_NAMES = (
    (re.compile(r"\bvisa\b", re.I), "visa"),
    (re.compile(r"\bmaster\s?card\b", re.I), "mastercard"),
    (re.compile(r"\brupay\b", re.I), "rupay"),
    (re.compile(r"\b(?:amex|american\s?express)\b", re.I), "amex"),
    (re.compile(r"\bdiners\b", re.I), "diners"),
)


def card_network(name: str | None, number: str | None = "") -> str:
    """From the card's printed name, else from the first digits of its printed
    number ("4111 **** **** 1234"; a number with its start masked says nothing)."""
    found = {network for pattern, network in _NAMES if pattern.search(name or "")}
    if len(found) == 1:
        return found.pop()
    head = re.match(r"\d{4}", (number or "").strip())
    if found or not head:
        return ""
    n = int(head.group())
    if n // 1000 == 4:
        return "visa"
    if 51 <= n // 100 <= 55 or 2221 <= n <= 2720:
        return "mastercard"
    if n // 100 in (60, 65, 81, 82) or n // 10 == 508:
        return "rupay"
    if n // 100 in (34, 37):
        return "amex"
    if n // 100 in (36, 38):
        return "diners"
    return ""
