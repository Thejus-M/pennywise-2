#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# ///
"""Bring the Pennywise 1 receipts that have no payment to Pennywise 2.

`import-pennywise1.py` brings the bills that are linked to a payment. This
script brings the rest: the photo with its reading (items, categories, item
photos, taxes, fees), so nothing is read again. It never adds a payment.
Pennywise 2 links a bill itself when it is sure; the others wait in Receipts.

A split made on a bill comes too. When the bill links, the payment gets the
exact old parts. When it waits, the people of each item wait on the bill, and
the split is made once the payment comes. Pennywise 2 shares tax by price, so
those parts can differ by a few rupees: run the script again after the payment
came, and it sets the old parts (once, if nobody was marked as paid back).

Every receipt comes, also a second page of another bill and one that looks like
a copy (same date and total as another bill); these are listed, so you can
check them. Pennywise 1 is only read.

  scripts/import-receipts.py             # dry run: shows the plan
  scripts/import-receipts.py --apply     # writes

It asks for the Pennywise 2 user and password. Running it again is safe.
"""

from __future__ import annotations

import argparse
import json
import os
import sqlite3
import sys
import time
import urllib.error
import urllib.parse
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools/import"))
sys.path.append(str(Path(__file__).resolve().parent.parent / "readers/src/pwread"))
import common  # noqa: E402
import signs  # noqa: E402

STATE_DIR = Path(os.environ.get("PW_IMPORT_STATE", Path.home() / ".local/state/pennywise-2"))
APP = "/api/v1/commands"


def old_db() -> sqlite3.Connection:
    path = Path(common.WIDGET) / "data/transactions.db"
    c = sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True, timeout=10)
    c.row_factory = sqlite3.Row
    return c


def picks(detail: dict, line_nos: list[int]) -> list[dict]:
    """The old split by item as `bill.assign` takes it: lines count from 0, and
    each line of a club gets the club's people."""
    at = {no: i for i, no in enumerate(line_nos)}
    clubs = {c["id"]: c["lines"] for c in detail.get("clubs") or []}
    out = []
    for it in detail.get("items") or []:
        people = it.get("people") or []
        for no in clubs.get(it["line"], [it["line"]]):
            if no in at and people:
                out.append({"line": at[no], "me": "You" in people,
                            "people": [p for p in people if p != "You"]})
    return sorted(out, key=lambda p: p["line"])


def same_day_and_total(live, rc, brought):
    """The one bill here with the day and the total of this receipt, or None when that is not sure."""
    other = lambda b: b["id"] in brought or (b.get("details") or {}).get("import_key")  # noqa: E731 - of another receipt
    hit = [b for b in live.values() if not other(b) and b.get("bill_on") == rc["date"] and rc["total_paise"] and b.get("total_minor") == rc["total_paise"]]
    return hit[0] if len(hit) == 1 else None


def old_split(conn, rid: str) -> dict | None:
    s = conn.execute("SELECT * FROM receipt_splits WHERE receipt_id = ?", (rid,)).fetchone()
    if s is None:
        return None
    lines = common.line_nos(conn, rid)
    return {
        "shares": [{"name": p["person"], "amount_minor": p["share_paise"]}
                   for p in json.loads(s["people"]) if p["share_paise"] > 0],
        "picks": picks(json.loads(s["detail"] or "{}"), lines),
        "detail": common.split_detail(s["detail"], lines),
        "note": (s["note"] or "").strip(),
    }


def same_people(split: dict, shares: list[dict]) -> bool:
    return {s["name"].lower() for s in split["shares"]} == {s["name"].lower() for s in shares}


def put_split(api, bid: str, want: dict, bill: dict) -> str:
    """What became of the old split: exact, waiting or kept (see the report)."""
    if want["note"]:
        plan = (bill.get("details") or {}).get("plan") or {}
        if not plan.get("note"):
            api.cmd("bill.plan", {"id": bid, "category_id": plan.get("category_id"),
                                  "trip_id": plan.get("trip_id"), "note": want["note"][:1000]}, APP)
    if bill["link_state"] != "linked":
        if not (bill.get("details") or {}).get("assign"):
            api.cmd("bill.assign", {"id": bid, "items": want["picks"]}, APP)
        return "waiting"
    tid = bill["txn"]["id"]
    now = api.call("GET", f"/api/v1/views/txns/{tid}").get("split")
    if now:
        from_bill = (now.get("detail") or {}).get("by_bill") == bid
        if not from_bill or not same_people(now, want["shares"]) or any(s["settled_at"] for s in now["shares"]):
            return "kept"
    api.cmd("split.set", {"txn_id": tid, "shares": want["shares"], "detail": want["detail"]}, APP)
    return "exact"


def made_at(rc) -> str:
    """The widget dates a bill by its photo, and its smaller copy of the photo has no date inside."""
    return urllib.parse.urlencode({"taken": f"{rc['date']} {rc['time'] or '00:00'}:00"}) if rc["date"] else ""


def own_kind(rc) -> bool:
    """A ticket, a UPI screen, a salary slip …: the widget knows shop bills only and has no show, film or
    UPI number. Pennywise 2 reads such a photo itself."""
    kind, sure = signs.detect(rc["raw_text"] or "")
    return sure and kind != signs.BILL


def bring_groups(conn, api, done: dict, apply: bool) -> int:
    """The groups of people for a split. Each comes once: one deleted or changed in Pennywise 2 stays so."""
    old = {}
    try:
        for r in conn.execute("SELECT g.name AS g, m.person AS p FROM people_groups g JOIN people_group_members m "
                              "ON m.group_id = g.id ORDER BY g.id, m.position"):
            if r["p"].strip().lower() not in ("you", "me"):
                old.setdefault(r["g"], []).append(r["p"])
    except sqlite3.OperationalError:  # an older widget has no groups
        return 0
    brought = done.setdefault("groups", [])
    fresh = {g: p for g, p in old.items() if g.lower() not in brought}
    if not fresh or not apply:
        return len(fresh)
    now = (api.call("GET", "/api/v1/views/settings").get("settings") or {}).get("split.groups") or []
    have = {g["name"].lower() for g in now}
    add = [{"name": g, "members": p} for g, p in fresh.items() if g.lower() not in have]
    if add:
        api.cmd("setting.set", {"key": "split.groups", "value": now + add}, APP)
    brought.extend(g.lower() for g in fresh)
    return len(add)


def bring_trips(conn, api, done: dict, apply: bool) -> tuple[int, int, list]:
    """The trips of the widget, with the payments that the user put on or took off each one.
    Each trip comes once: one deleted or changed in Pennywise 2 stays so. A trip of the same name here is that trip."""
    try:
        old = conn.execute("SELECT id, name, start_date, end_date, place, budget_paise, note FROM trips ORDER BY start_date").fetchall()
        members = conn.execute("SELECT m.trip_id, m.transaction_id, m.mode, upper(a.bank) FROM trip_members m "
                               "JOIN transactions t ON t.id = m.transaction_id JOIN accounts a ON a.id = t.account_id").fetchall()
    except sqlite3.OperationalError:  # an older widget has no trips
        return 0, 0, []
    brought = done.setdefault("trips", {})  # old trip id -> Pennywise 2 trip
    fresh = [t for t in old if str(t["id"]) not in brought]
    if not fresh:
        return 0, 0, []
    here = {t["name"].strip().lower(): t["id"] for t in api.call("GET", "/api/v1/views/trips").get("trips") or []}
    # The widget's payments as Pennywise 2 payments, bank by bank (the same match as the payment import).
    want = {str(t["id"]) for t in fresh}
    by_bank: dict = {}
    for m in members:
        if str(m[0]) in want:
            by_bank.setdefault(m[3], set()).add(m[1])
    new_of: dict = {}
    missing = []
    for bank, ids in by_bank.items():
        try:
            rows, _ = common.widget_rows(bank)
            found, lost, _ = common.match_all(api, bank, [r for r in rows if r["id"] in ids])
        except Exception as e:  # noqa: BLE001 - one bank must not stop the trips
            missing.append(f"{bank}: {e}")
            continue
        new_of.update({k: v["id"] for k, v in found.items()})
        missing.extend(f"{bank} payment not found" for _ in lost)
    made = joined = 0
    for t in fresh:
        tid = here.get(t["name"].strip().lower())
        if tid is None:
            made += 1
            if apply:
                tid = api.cmd("trip.add", {"name": t["name"], "start_on": t["start_date"], "end_on": t["end_date"],
                                           "place": t["place"] or None, "budget_minor": t["budget_paise"],
                                           "note": t["note"] or None}, APP)["id"]
        for m in members:
            if m[0] != t["id"] or m[1] not in new_of:
                continue
            joined += 1
            if apply and tid:
                api.cmd("trip.member", {"trip_id": tid, "txn_id": new_of[m[1]], "mode": m[2]}, APP)
        if apply and tid:
            brought[str(t["id"])] = tid
    return made, joined, missing


CADENCE = {(1, "week"): "weekly", (1, "month"): "monthly", (3, "month"): "quarterly", (1, "year"): "yearly", (12, "month"): "yearly"}


def bring_recurring(api, done: dict, apply: bool) -> tuple[int, list]:
    """The recurring payments that the widget shows (Cashew's, read only): the running ones, and the ended ones as ended. Each comes once,
    and one with the same name here is that one. A rhythm Pennywise 2 has no word for is listed, not brought."""
    sys.path.insert(0, common.WIDGET)
    try:
        from txdb import cashew_recurring, cashew_twins  # noqa: E402 (the widget's own code, read only)
        base = cashew_twins.find_browser_copy()
        if base is None:
            return 0, []
        cdb = sqlite3.connect(f"{base.as_uri()}?mode=ro", uri=True)
        try:
            every = cashew_recurring.series(cdb)
            # One for each name: the running one, else the one paid last (it comes in as ended).
            best: dict = {}
            for x in every:
                k = x["title"].strip().lower()
                o = best.get(k)
                if o is None or (x["active"], x["lastPaid"] or "") > (o["active"], o["lastPaid"] or ""):
                    best[k] = x
            items = list(best.values())
        finally:
            cdb.close()
    except Exception as e:  # noqa: BLE001 - without Cashew there is nothing to bring
        return 0, [f"recurring: {type(e).__name__}"]
    brought = done.setdefault("recurring", [])
    here = {(r.get("name") or "").strip().lower() for r in (api.call("GET", f"/api/v1/views/recurring?today={time.strftime('%Y-%m-%d')}").get("series") or [])}
    cats = common.categories(api)
    n, skipped = 0, []
    for s in items:
        key = f"{s['title']}|{s['account']}|{s['kind']}".lower()
        if not s["active"]:
            key += "|ended"
        if key in brought or s["title"].strip().lower() in here:
            continue
        cadence = CADENCE.get((s["every"], s["unit"]))
        amount = round(float(s["amount"]) * 100)
        if not cadence or not amount:
            skipped.append(f"{s['title']} (every {s['every']} {s['unit']})")
            continue
        cat = cats.get((s["category"].lower(), s["subcategory"].lower())) or cats.get((s["category"].lower(), ""))
        n += 1
        if apply:
            got = api.cmd("recurring.add", {"name": s["title"], "kind": "subscription" if s["kind"] == "subscription" else "bill",
                                      "category_id": cat, "amount_minor": amount, "cadence": cadence,
                                      "start_on": s["next"] or s["lastPaid"] or time.strftime("%Y-%m-%d"),
                                      "note": "From the widget"}, APP)
            if not s["active"] and got.get("id"):
                api.cmd("recurring.end", {"id": got["id"], "ended_on": s["lastPaid"] or time.strftime("%Y-%m-%d")}, APP)
            brought.append(key)
    return n, skipped


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--apply", action="store_true", help="write (without it: dry run)")
    ap.add_argument("--server", default="http://127.0.0.1:8640")
    ap.add_argument("--user", help="Pennywise 2 user (asked when left out)")
    a = ap.parse_args()

    conn = old_db()
    api = common.Api(a.server)
    user = a.user or input("Pennywise 2 user: ").strip()
    try:
        api.login(user)
    except urllib.error.URLError as e:
        raise SystemExit(f"Pennywise 2 does not answer at {a.server}: {e.reason}") from None
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    state_file = STATE_DIR / f"import-receipts-{user}.json"
    done = json.loads(state_file.read_text()) if state_file.exists() else {}
    done.setdefault("bills", {})   # old id -> Pennywise 2 bill
    done.setdefault("splits", [])  # old ids whose split is settled for good
    done.setdefault("own", [])     # old ids that Pennywise 2 reads itself (once)

    def save():
        state_file.write_text(json.dumps(done))

    try:
        groups = bring_groups(conn, api, done, a.apply)
        if a.apply:
            save()
    except SystemExit as e:
        groups = 0
        print(f"  ! groups: {e}")
    trips = (0, 0, [])
    try:
        trips = bring_trips(conn, api, done, a.apply)
        if a.apply:
            save()
    except SystemExit as e:
        print(f"  ! trips: {e}")
    recurring = (0, [])
    try:
        recurring = bring_recurring(api, done, a.apply)
        if a.apply:
            save()
    except SystemExit as e:
        print(f"  ! recurring: {e}")

    def bills() -> list[dict]:
        return api.call("GET", "/api/v1/views/bills")["bills"]

    have = bills()
    live = {b["id"]: b for b in have}
    for b in have:
        key = (b.get("details") or {}).get("import_key")
        if key:
            done["bills"].setdefault(key, b["id"])
    here = {(b["bill_on"], b["total_minor"]) for b in have
            if b["total_minor"] and b["id"] not in done["bills"].values()}
    linked = {(r[0], r[1]) for r in conn.execute(
        "SELECT r.date, r.total_paise FROM receipts r JOIN receipt_links l ON l.receipt_id = r.id "
        "WHERE r.total_paise > 0")}
    pages = {r[0] for r in conn.execute("SELECT page_id FROM receipt_clubs")}

    n = dict.fromkeys(("new", "already here", "linked", "waiting"), 0)
    sp = dict.fromkeys(("exact", "waiting", "kept"), 0)
    check, errors = [], []
    for rc in conn.execute("SELECT * FROM receipts WHERE id NOT IN (SELECT receipt_id FROM receipt_links) "
                           "ORDER BY date, id").fetchall():
        rid = rc["id"]
        label = f"{rc['date']}  {(rc['total_paise'] or 0) / 100:>10,.2f}  {rc['merchant'] or '(no name)'}"
        bid = done["bills"].get(rid)
        if not bid:
            if rid in pages:
                check.append(f"{label}  (a page of another bill)")
            elif rc["total_paise"] and (rc["date"], rc["total_paise"]) in linked | here:
                check.append(f"{label}  (same date and total as another bill)")
        elif bid not in live:
            continue  # brought before, then removed in Pennywise 2: leave it out
        try:
            has = live[bid]["details"] or {} if bid else {}
            if a.apply and own_kind(rc) and rid not in done["own"] and not has.get("kind") and not has.get("edited"):
                b = common.receipt(conn, rc)
                if not b["read"]["details"]["manual"]:
                    if bid:
                        api.call("POST", f"/api/v1/bills/{bid}/read", {})
                    else:
                        bid = api.call("POST", f"/api/v1/bills?{made_at(rc)}", raw=b["photo"], ctype="image/jpeg")["id"]
                        n["new"] += 1
                    done["bills"][rid] = bid
                    done["own"].append(rid)
                    save()
                    continue
            if bid and (live[bid]["state"] == "read" or rid in done["own"]):
                n["already here"] += 1
            else:
                n["new"] += 1
                if a.apply:
                    b = common.receipt(conn, rc)
                    if not bid:
                        bid = api.call("POST", f"/api/v1/bills?read=0&{made_at(rc)}", raw=b["photo"], ctype="image/jpeg")["id"]
                        done["bills"][rid] = bid
                        save()
                    read = dict(b["read"])
                    read["details"] = {**read["details"], "import_key": rid}
                    api.cmd("bill.read", {"id": bid, **read})
                    now = next((x for x in bills() if x["id"] == bid), None)
                    if same_day_and_total(live, rc, set(done["bills"].values())):
                        # Pennywise looks now if its picture is here already: the split must not go on a copy.
                        for _ in range(20):
                            if not now:
                                break
                            time.sleep(0.5)
                            now = next((x for x in bills() if x["id"] == bid), None)
                    if not now:  # the same picture was here already: that bill has this receipt now
                        now = next((x for x in live.values() if (x.get("details") or {}).get("import_key") == rid), None) or \
                            same_day_and_total(live, rc, set(done["bills"].values()))
                        if not now:
                            check.append(f"{label}  (its picture was here already; look at its split)")
                            continue
                        done["bills"][rid] = bid = now["id"]
                        save()
                    live[bid] = now
            want = old_split(conn, rid)
            if want and not a.apply:
                sp["kept" if rid in done["splits"] else "waiting"] += 1
            elif want and live[bid]["state"] != "read":
                sp["waiting"] += 1
            elif want and rid not in done["splits"]:
                how = put_split(api, bid, want, live[bid])
                sp[how] += 1
                if how != "waiting":
                    done["splits"].append(rid)
                    save()
            elif want:
                sp["kept"] += 1
            if a.apply:
                n["linked" if live[bid]["link_state"] == "linked" else "waiting"] += 1
        except SystemExit as e:  # common.Api stops on an HTTP error; go on with the next bill
            errors.append(f"{label}: {e}")

    print()
    if a.apply:
        print("Written.")
        print(f"  groups of people       {groups}")
        print(f"  trips                  {trips[0]} new, {trips[1]} payments put on them")
        print(f"  recurring payments     {recurring[0]}")
        print(f"  brought now            {n['new']}")
        print(f"  already here           {n['already here']}")
        print(f"  linked to a payment    {n['linked']}")
        print(f"  waiting in Receipts    {n['waiting']}")
        print(f"  splits: {sp['exact']} set with the old parts, {sp['waiting']} wait for the payment, "
              f"{sp['kept']} left as they are")
    else:
        print("DRY RUN: nothing written. Add --apply to write.")
        print(f"  groups of people       {groups}")
        print(f"  trips to bring         {trips[0]}, payments on them {trips[1]}")
        print(f"  recurring to bring     {recurring[0]}")
        print(f"  to bring               {n['new']}")
        print(f"  already here           {n['already here']}")
        print(f"  bills with a split     {sum(sp.values())}")
    if check:
        print(f"  brought too, please check ({len(check)}):" if a.apply else f"  to bring too, please check ({len(check)}):")
        for s in check:
            print(f"    {s}")
    for e in trips[2]:
        print(f"  ! trip: {e}")
    for e in recurring[1]:
        print(f"  ! recurring not brought: {e}")
    for e in errors:
        print(f"  ! {e}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
