"""Import the widget's money plan into Pennywise 2.0: envelopes with their
categories and monthly amounts, trips (name, dates, place, budget, note) and
the categories that never join a trip. Run this before the bank scripts: they
add the trip payments the widget added or took out by hand.

    uv run --no-project python plan.py --user admin            # dry run
    uv run --no-project python plan.py --user admin --apply

The widget database is opened read only. Nothing is deleted in Pennywise.
"""
from __future__ import annotations

import argparse
import json
import sqlite3

from common import WIDGET, Api, categories, mapped_key


def cat_for(cats: dict, name: str) -> str | None:
    """A widget category name -> a Pennywise category id (never creates one)."""
    k = mapped_key(name, "")
    if k and ("key", k) in cats:
        return cats[("key", k)]
    return cats.get((name.lower(), ""))


def main():
    ap = argparse.ArgumentParser(description="Import the widget's envelopes and trips into Pennywise 2.0")
    ap.add_argument("--server", default="http://192.168.29.144:8640")
    ap.add_argument("--user", required=True)
    ap.add_argument("--apply", action="store_true", help="write (default: dry run, counts only)")
    a = ap.parse_args()

    conn = sqlite3.connect(f"file:{WIDGET}/data/transactions.db?mode=ro", uri=True)
    api = Api(a.server)
    api.login(a.user)
    cats = categories(api)
    n = dict(envelope=0, months=0, trip=0, never=0)
    unknown: set[str] = set()

    # Envelopes: by name; an existing one keeps its id and gets the widget's group and categories.
    months = sorted({r[0] for r in conn.execute("SELECT month FROM envelope_months")})
    first = months[-1] if months else "2026-01"
    have = {e["name"].lower(): e for e in api.call("GET", f"/api/v1/views/envelopes?month={first}")["envelopes"]}
    ids: dict[str, str] = {}
    for name, grp, raw in conn.execute("SELECT name, grp, categories FROM envelopes ORDER BY sort, name"):
        cids = []
        for c in json.loads(raw or "[]"):
            cid = cat_for(cats, c)
            if cid:
                cids.append(cid)
            else:
                unknown.add(c)
        e = have.get(name.lower())
        if e and e["group"] == grp and sorted(e["category_ids"]) == sorted(set(cids)):
            ids[name] = e["id"]
            continue
        n["envelope"] += 1
        if a.apply:
            r = api.cmd("envelope.set", {"id": e["id"] if e else None, "name": name, "group": grp,
                                         "category_ids": sorted(set(cids))})
            ids[name] = r["id"]
        elif e:
            ids[name] = e["id"]
    for m in months:
        amounts = {ids[nm]: p for nm, p in conn.execute(
            "SELECT name, assigned_paise FROM envelope_months WHERE month = ?", (m,)) if nm in ids}
        if not amounts:
            continue
        now = {e["id"]: e["assigned_minor"] for e in api.call("GET", f"/api/v1/views/envelopes?month={m}")["envelopes"]}
        diff = {k: v for k, v in amounts.items() if now.get(k) != v}
        if diff:
            n["months"] += 1
            if a.apply:
                api.cmd("envelope.assign", {"month": m, "amounts": diff})

    # Trips: by name. Payments join a trip by its dates; plan.py does not touch them.
    got = api.call("GET", "/api/v1/views/trips")
    trips = {t["name"].lower(): t for t in got["trips"]}
    for name, start, end, place, budget, note in conn.execute(
        "SELECT name, start_date, end_date, place, budget_paise, note FROM trips ORDER BY start_date"
    ):
        f = {"name": name, "start_on": start[:10], "end_on": end[:10], "place": place,
             "budget_minor": budget, "note": note}
        t = trips.get(name.lower())
        if t and all(t.get(k) == f[k] for k in ("start_on", "end_on", "place", "budget_minor", "note")):
            continue
        n["trip"] += 1
        if a.apply:
            api.cmd("trip.update" if t else "trip.add", {**({"id": t["id"]} if t else {}), **f})
    never = set(got["never"])
    for (c,) in conn.execute("SELECT category FROM trip_never"):
        cid = cat_for(cats, c)
        if not cid:
            unknown.add(c)
            continue
        if cid in never:
            continue
        n["never"] += 1
        if a.apply:
            api.cmd("trip.never", {"category_id": cid, "never": True})

    print(("applied: " if a.apply else "would apply: ") + ", ".join(f"{k} {v}" for k, v in n.items()))
    if unknown:
        print(f"widget categories with no Pennywise category (left out): {len(unknown)}")
    if not a.apply:
        print("Dry run. Run again with --apply to write.")


if __name__ == "__main__":
    main()
