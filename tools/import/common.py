"""Carry the widget's hand-made details onto payments already in Pennywise 2.0.

Read only on the widget side: its database opens with mode=ro and its own
category logic (txdb.cashew.drafts) runs on that read-only connection.
Update only on the Pennywise side: the enrich API cannot add a payment.

All or nothing: every old payment of the bank is matched first. If one is
not in Pennywise (or two old payments fit the same new one), the script
lists them and changes nothing.

Output shows counts; on an error it lists each missing or unsure old payment
(date, amount, account, narration) on your own terminal only.
"""

from __future__ import annotations

import argparse
import base64
import getpass
import http.cookiejar
import json
import os
import secrets
import sqlite3
import sys
import urllib.error
import urllib.request
from time import sleep
from difflib import SequenceMatcher

WIDGET = os.environ.get(
    "PW_WIDGET_DIR",
    "/run/media/pc/MY Drive/Projects/omarchy-plugins/home.transactions",
)

# widget account type -> Pennywise account kind
KINDS = {"checking": "savings", "credit": "credit_card"}
# widget kinds whose category Pennywise works out itself (transfer pairs, refunds)
OWN_LOGIC = {"transfer", "refund", "repayment"}


# ------------------------------------------------------------------ widget side

def widget_rows(bank: str) -> tuple[list[dict], sqlite3.Connection]:
    sys.path.insert(0, WIDGET)
    from txdb import cashew  # noqa: E402  (the widget's own code, read only)

    conn = sqlite3.connect(f"file:{WIDGET}/data/transactions.db?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    drafts = cashew.drafts(conn, cashew.load_state(), all_rows=True, with_notes=False, by_part=False)
    rows = {r["id"]: dict(r) for r in conn.execute(
        "SELECT t.id, t.date, t.merchant, t.amount_paise, t.group_key, "
        "a.bank, a.account_type, a.last4 FROM transactions t "
        "JOIN accounts a ON a.id = t.account_id WHERE upper(a.bank) = ?", (bank.upper(),))}
    names = {r[0]: r[1] for r in conn.execute("SELECT group_key, name FROM merchant_names")}
    alias = {r[0]: r[1] for r in conn.execute("SELECT from_key, to_key FROM merchant_alias")}
    notes = {r[0]: r[1] for r in conn.execute("SELECT transaction_id, note FROM txn_notes")}
    shares: dict[str, list] = {}
    paid: dict[str, set] = {}
    for r in conn.execute("SELECT transaction_id, person, share_paise, settled FROM split_people"):
        shares.setdefault(r[0], []).append({"name": r[1], "amount_minor": r[2]})
        if r[3]:
            paid.setdefault(r[0], set()).add(r[1].strip().lower())
    detail = {r[0]: r[1] for r in conn.execute("SELECT transaction_id, detail FROM txn_splits")}
    out = []
    for d in drafts:
        r = rows.get(d["id"])
        if not r:
            continue
        key = alias.get(r["group_key"], r["group_key"])
        out.append({
            **r,
            "kind_w": d["kind"],
            "category": d.get("category") or "",
            "subcategory": d.get("subcategory") or "",
            "name": names.get(key) or names.get(r["group_key"]),
            "note": notes.get(r["id"]),
            "shares": shares.get(r["id"]) or [],
            "split_detail": detail.get(r["id"]),
            "paid_back": paid.get(r["id"], set()),
        })
    return out, conn


def receipts_for(conn: sqlite3.Connection, txn_id: str) -> list[dict]:
    return [receipt(conn, rc) for rc in conn.execute(
        "SELECT r.* FROM receipts r JOIN receipt_links l ON l.receipt_id = r.id "
        "WHERE l.state = 'linked' AND l.transaction_id = ? ORDER BY r.id",
        (txn_id,),
    ).fetchall()]


def split_detail(text: str | None, line_nos: list[int]) -> dict | None:
    """The widget's split by item with its bill lines counted 1, 2, 3… as
    Pennywise 2 counts them. None when it says nothing about items."""
    try:
        d = json.loads(text or "null")
    except ValueError:
        return None
    if not isinstance(d, dict) or not d.get("items"):
        return None
    at = {no: i + 1 for i, no in enumerate(line_nos)}
    clubs = [{**c, "lines": [at.get(n, n) for n in c.get("lines") or []]} for c in d.get("clubs") or []]
    items = [{**it, "line": at.get(it["line"], it["line"])} for it in d["items"]]
    return {**d, "items": items, "clubs": clubs, "overrides": d.get("overrides") or {}}


def line_nos(conn: sqlite3.Connection, receipt_id: str | None) -> list[int]:
    return [r[0] for r in conn.execute(
        "SELECT line_no FROM receipt_items WHERE receipt_id = ? ORDER BY line_no", (receipt_id,))]


def receipt(conn: sqlite3.Connection, rc) -> dict:
    """One widget bill: its photo and its reading as `bill.read` takes it."""
    rc = dict(rc)
    img = conn.execute("SELECT data FROM receipt_images WHERE receipt_id = ?", (rc["id"],)).fetchone()
    photo = bytes(img[0]) if img else None
    if photo is None and rc.get("stored_path"):
        p = os.path.join(WIDGET, "data", rc["stored_path"])
        if os.path.isfile(p):
            photo = open(p, "rb").read()
    manual = photo is None
    if manual:
        photo = blank_png()   # a bill typed by hand in the widget: the store needs an image
    cat = conn.execute("SELECT category, subcategory FROM receipt_categories WHERE receipt_id = ?",
                       (rc["id"],)).fetchone()
    icats = {r[0]: {"category": r[1], "subcategory": r[2]} for r in conn.execute(
        "SELECT line_no, category, subcategory FROM receipt_item_categories WHERE receipt_id = ?",
        (rc["id"],))}
    iphotos = {r[0]: base64.b64encode(bytes(r[1])).decode() for r in conn.execute(
        "SELECT line_no, png FROM receipt_item_photos WHERE receipt_id = ?", (rc["id"],))}
    items = []
    for it in conn.execute("SELECT * FROM receipt_items WHERE receipt_id = ? ORDER BY line_no", (rc["id"],)):
        it = dict(it)
        items.append({
            "description": it["description"],
            "qty": (it["qty_e4"] / 10000) if it["qty_e4"] is not None else None,
            "unit": it["unit"],
            "rate": rp(it["rate_paise"]),
            "amount": rp(it["amount_paise"]),
            "original": rp(it["original_paise"]),
            "gst_rate": (it["gst_rate_e2"] / 100) if it["gst_rate_e2"] is not None else None,
            "hsn": it["hsn"],
            **({"category": icats[it["line_no"]]} if it["line_no"] in icats else {}),
            **({"photo_png_b64": iphotos[it["line_no"]]} if it["line_no"] in iphotos else {}),
        })
    taxes = [{"rate": t["rate_e2"] / 100, "taxable": rp(t["taxable_paise"]), "cgst": rp(t["cgst_paise"]),
              "sgst": rp(t["sgst_paise"]), "igst": rp(t["igst_paise"]), "cess": rp(t["cess_paise"])}
             for t in conn.execute("SELECT * FROM receipt_taxes WHERE receipt_id = ?", (rc["id"],))]
    fees = [{"label": f["label"], "amount": rp(f["amount_paise"]), "original": rp(f["original_paise"]),
             "waived": bool(f["waived"])}
            for f in conn.execute("SELECT * FROM receipt_fees WHERE receipt_id = ? ORDER BY line_no", (rc["id"],))]
    return {
        "old_id": rc["id"],
        "photo": photo,
        "read": {
            "merchant": rc["merchant"],
            "date": rc["date"],
            "total": rp(rc["total_paise"]),
            "tax_total": rp(rc["tax_paise"]),
            "details": {
                "source": "widget",
                "manual": manual,
                "items": items, "taxes": taxes, "fees": fees,
                "category": dict(cat) if cat else None,
                "gstin": rc["gstin"], "invoice_no": rc["invoice_no"], "time": rc["time"],
                "subtotal": rp(rc["subtotal_paise"]), "discount": rp(rc["discount_paise"]),
                "round_off": rp(rc["round_off_paise"]), "payment": rc["payment_method"] or rc["payment_hint"],
                "platform": rc["platform"], "order_id": rc["order_id"],
                "saved": rp(rc["saved_paise"]), "delivery_date": rc["delivery_date"],
            },
        },
    }


def blank_png() -> bytes:
    """A small plain paper-coloured PNG (stdlib only)."""
    import struct
    import zlib
    w, h = 60, 80
    raw = b"".join(b"\x00" + b"\xf5\xf0\xe6" * w for _ in range(h))

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def rp(paise):
    return None if paise is None else paise / 100


# widget category -> (built-in key, {widget subcategory -> child key or full key})
KEYMAP = {
    "Balance Correction": ("adjust", {}),
    "Salary": ("salary", {"Bonus": "bonus", "Monthly": "monthly"}),
    "Rent Received": ("rent_in", {}),
    "Returns & Interest": ("returns", {"Dividends": "dividends", "Interest": "interest", "Maturity": "maturity"}),
    "Cashback & Rewards": ("rewards", {"App": "app", "ATM Card": "card", "Refund": "refund", "UPI": "upi"}),
    "Housing": ("housing", {"Rent": "rent", "Repairs & Maintenance": "repairs", "Furnishing": "furnishing"}),
    "Bills & Utilities": ("bills", {"Electricity": "electricity", "Mobile": "mobile", "Internet": "internet",
                                    "Gas": "gas", "Water": "water"}),
    "Subscriptions": ("subscriptions", {"Apps": "apps", "Claude Pro": "ai", "Dating App": "dating"}),
    "Groceries": ("groceries", {"Provisions": "provisions", "Vegetables & Fruits": "produce", "Meat & Fish": "meat",
                                "Dairy & Bakery": "dairy", "Snacks & Drinks": "snacks",
                                "Household Supplies": "household"}),
    "Transport": ("transport", {"Parking": "parking", "Petrol": "fuel", "Transit": "transit", "Cab & Auto": "cab",
                                "Bus/Metro/Train": "public", "Tolls": "tolls"}),
    "Vehicle": ("vehicle", {"Fines": "fines", "Insurance": "insurance", "Parts": "parts",
                            "Servicing": "servicing"}),
    "Health": ("health", {"Doctor": "doctor", "Medicine": "medicine", "Lab Tests": "tests",
                          "Insurance": "insurance"}),
    "Food Out": ("food_out", {"Breakfast": "breakfast", "Brunch": "brunch", "Delivery": "delivery",
                              "Dinner": "dinner", "Lunch": "lunch", "Others": "restaurants", "Sweets": "sweets"}),
    "Personal Care": ("personal", {"Grooming Products": "grooming", "Haircut": "salon",
                                   "Self Care Product": "selfcare", "Teeth": "teeth"}),
    "Fitness": ("fitness", {"Gym": "gym", "Sports": "sports"}),
    "Shopping": ("shopping", {"Clothing": "clothing", "Footwear": "footwear", "Luxury": "luxury", "Others": "other",
                              "Electronics": "electronics", "Home & Kitchen": "home"}),
    "Entertainment": ("entertainment", {"Items": "hobbies", "Activities": "activities", "Movies": "movies"}),
    "Gifts & Giving": ("family", {"Family Support": "support", "Gifts": "gifts"}),
    "Travel": ("travel", {"Travel": "tickets", "Place/event": "local", "Stay": "stay", "Travel Food": "food",
                          "Travel Shopping": "shopping"}),
    "Education": ("education", {"Courses": "courses", "Finance": "finance"}),
    "Investments": ("invest", {"Stocks": "stocks", "US Stocks": "us_stocks", "RD": "rd", "FD": "fd",
                               "Mutual Funds": "mutual_funds", "Dividend": "dividend"}),
    "Bank & Card Fees": ("fees", {"Annual Fee": "annual", "Interest & Late Fee": "interest", "GST on Fees": "gst",
                                  "Fuel Surcharge": "fuel_surcharge", "Other Charges": "other"}),
    "Loans & EMI": ("loan_cost", {"Principal": "principal", "Interest": "interest",
                                  "Fees & GST": "fees"}),
    "Friend Settlement": ("people", {"Lent": "lent", "Received": "repaid", "Settle": "settlement",
                                     "Split Paid": "split_paid"}),
    "Flatmates": ("flatmates", {"Bills Share": "bills", "Groceries Share": "groceries", "Settle": "settle"}),
    "Uncategorized": ("misc", {"Unknown": "unknown", "Miscellaneous": "miscellaneous"}),
}


def mapped_key(name: str, sub: str) -> str | None:
    top = KEYMAP.get(name)
    if not top:
        return None
    if not sub:
        return top[0]
    child = top[1].get(sub)
    if child is None:
        return top[0]
    return child if "." in child else f"{top[0]}.{child}"


# ------------------------------------------------------------------ Pennywise side

class Api:
    def __init__(self, base: str):
        self.base = base.rstrip("/")
        self.csrf = ""
        # The server runs the importer after an unlock and hands over that session
        # (no password is typed or kept). Not set when run from a terminal.
        self.cookie = os.environ.get("PW_SESSION_COOKIE", "")
        self.op = urllib.request.build_opener(
            urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))

    def call(self, method: str, path: str, body=None, raw: bytes | None = None, ctype="application/json"):
        data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
        req = urllib.request.Request(self.base + path, data=data, method=method)
        if data is not None:
            req.add_header("content-type", ctype)
        req.add_header("origin", self.base)
        if self.csrf:
            req.add_header("x-pw-csrf", self.csrf)
        if self.cookie:
            req.add_header("cookie", self.cookie)
        # The server allows 600 requests a minute for each address. A long run waits and goes on
        # when it hits that (429), instead of stopping half way.
        for attempt in range(40):
            try:
                with self.op.open(req, timeout=120) as r:
                    return json.loads(r.read() or b"{}")
            except urllib.error.HTTPError as e:
                msg = e.read()[:300].decode(errors="replace")
                if e.code == 429 and attempt < 39:
                    print(f"\r  server asks to slow down; waiting 20 s (try {attempt + 1})   ", end="", flush=True)
                    sleep(20)
                    continue
                raise SystemExit(f"{method} {path.split('?')[0]}: HTTP {e.code} {msg}") from None

    def login(self, user: str):
        if self.cookie:
            self.csrf = os.environ.get("PW_CSRF", "")
            return
        pw = getpass.getpass(f"Pennywise password for {user}: ")
        body = {"username": user, "password": pw}
        try:
            r = self.call("POST", "/api/v1/auth/login", body)
        except SystemExit as e:
            if "totp" not in str(e):
                raise
            body["totp"] = input("Two-factor code: ").strip()
            r = self.call("POST", "/api/v1/auth/login", body)
        self.csrf = r.get("csrf", "")

    def cmd(self, name: str, args: dict, path: str = "/api/v1/enrich/command"):
        r = self.call("POST", path,
                      {"cmd_id": "imp-" + secrets.token_hex(8), "name": name, "args": args})
        return r.get("result") or {}


def sim(a: str, b: str) -> float:
    return SequenceMatcher(None, (a or "").lower(), (b or "").lower()).ratio()


def _match_cache_path(api: Api, bank: str):
    base = os.environ.get("PW_IMPORT_STATE") or os.path.expanduser("~/.local/state/pennywise-2")
    host = api.base.split("://")[-1].replace(":", "_").replace("/", "_")
    return os.path.join(base, f"match-cache-{bank.lower()}-{host}.json")


def match_all(api: Api, bank: str, rows: list[dict], fresh: bool = False) -> tuple[dict, list, list]:
    """Old id -> new payment. One new payment takes at most one old one.

    The candidates the server gave for each old payment are kept on disk (the key holds the
    bank, kind, last 4 digits, date and amount), so a run again does not ask 1000 times.
    Only answers with at least one candidate are kept: a payment that was missing is asked
    again, because a later fetch may have brought it. `fresh=True` (--fresh-match) asks all again."""
    found, missing, unsure, taken = {}, [], [], set()
    cands = {}
    path = _match_cache_path(api, bank)
    cache: dict = {}
    if not fresh and os.path.exists(path):
        try:
            cache = json.load(open(path))
        except (OSError, ValueError):
            cache = {}
    used = asked = 0
    for k, r in enumerate(rows, 1):
        q = {"bank": bank.lower(), "kind": KINDS[r["account_type"]], "last4": r["last4"],
             "date": r["date"], "amount_minor": r["amount_paise"]}
        key = json.dumps(q, sort_keys=True)
        if key in cache and cache[key]:
            cands[r["id"]] = cache[key]
            used += 1
        else:
            sleep(0.07)
            cands[r["id"]] = api.call("POST", "/api/v1/enrich/match", q)["matches"]
            asked += 1
            if cands[r["id"]]:
                cache[key] = cands[r["id"]]
        print(f"\r  matching {k}/{len(rows)} ({used} from the saved matches)", end="", flush=True)
    print()
    if asked:
        try:
            os.makedirs(os.path.dirname(path), exist_ok=True)
            tmp = path + ".tmp"
            json.dump(cache, open(tmp, "w"))
            os.replace(tmp, path)
        except OSError:
            pass
    # rows with one candidate (or an exact date) claim their payment first
    order = sorted(rows, key=lambda r: (
        not any(m["date"] == r["date"] for m in cands[r["id"]]), len(cands[r["id"]])))
    for r in order:
        c = [m for m in cands[r["id"]] if m["id"] not in taken]
        if not c:
            missing.append(r["id"])
            continue
        best_gap = c[0]["date"] == r["date"]
        same = [m for m in c if (m["date"] == r["date"]) == best_gap and m["date"] == c[0]["date"]]
        if len(same) > 1:
            scored = sorted(same, key=lambda m: -sim(m["text"], r["merchant"]))
            if sim(scored[0]["text"], r["merchant"]) - sim(scored[1]["text"], r["merchant"]) < 0.05 \
                    and len({m["text"] for m in same}) > 1:
                unsure.append(r["id"])   # still applied: the closest text wins
            pick = scored[0]
        else:
            pick = c[0]
        taken.add(pick["id"])
        found[r["id"]] = pick
    return found, missing, unsure


def categories(api: Api) -> dict:
    cats = api.call("GET", "/api/v1/views/categories")["categories"]
    by = {}
    for c in cats:
        if c.get("archived"):
            continue
        parent = next((p for p in cats if p["id"] == c.get("parent_id")), None)
        key = ((parent["name"] if parent else c["name"]).lower(), (c["name"] if parent else "").lower())
        by[key] = c["id"]
        if c.get("key"):
            by[("key", c["key"])] = c["id"]
    return by


def category_id(api: Api, cats: dict, name: str, sub: str, money_in: bool, apply: bool, made: list):
    if not name:
        return None
    k = mapped_key(name, sub)
    if k and ("key", k) in cats:
        return cats[("key", k)]
    top = cats.get((name.lower(), ""))
    if top is None:
        made.append(name)
        if not apply:
            return "new"
        top = api.cmd("category.create", {"name": name, "direction": "income" if money_in else "expense"})["id"]
        cats[(name.lower(), "")] = top
    if not sub:
        return top
    sid = cats.get((name.lower(), sub.lower()))
    if sid is None:
        made.append(f"{name} / {sub}")
        if not apply:
            return "new"
        sid = api.cmd("category.create", {"name": sub, "parent_id": top})["id"]
        cats[(name.lower(), sub.lower())] = sid
    return sid


def tidy(api: Api, apply: bool):
    """Hide categories an earlier run made (no icon, a widget name) once no
    payment uses them: the payments now sit in the built-in ones."""
    names = {n.lower() for n in KEYMAP} | {s.lower() for _, m in KEYMAP.values() for s in m}
    cats = api.call("GET", "/api/v1/views/categories")["categories"]
    done = []
    for c in cats:
        if c.get("key") or c.get("archived") or c["name"].lower() not in names:
            continue
        kids = [k for k in cats if k.get("parent_id") == c["id"] and not k.get("archived")]
        if kids and any(k["name"].lower() not in names or k.get("key") for k in kids):
            continue
        used = api.call("GET", f"/api/v1/views/txns?category={c['id']}&limit=1")["txns"]
        if used:
            continue
        done.append(c["name"])
        if apply:
            try:
                api.cmd("category.archive", {"id": c["id"], "archived": True})
            except SystemExit:
                pass
    if done:
        print(f"old import categories {'hidden' if apply else 'to hide'}: {', '.join(sorted(done))}")


def add_args(ap: argparse.ArgumentParser) -> None:
    ap.add_argument("--server", default="http://192.168.29.144:8640")
    ap.add_argument("--user", required=True)
    ap.add_argument("--apply", action="store_true", help="write (default: dry run, counts only)")
    ap.add_argument("--fresh-match", action="store_true",
                    help="ask the server for every match again (the saved matches are ignored)")
    ap.add_argument("--skip-missing", action="store_true",
                    help="list payments not in Pennywise, then apply the rest anyway")


def run(bank: str, a: argparse.Namespace | None = None, api: "Api | None" = None):
    """One bank. From a terminal it reads its own arguments and asks for the password;
    `import_all.py` passes the arguments and one logged-in `Api` for every bank."""
    if a is None:
        ap = argparse.ArgumentParser(description=f"Import the widget's {bank} details into Pennywise 2.0")
        add_args(ap)
        a = ap.parse_args()

    rows, conn = widget_rows(bank)
    print(f"{bank}: {len(rows)} payments in the widget")
    if not rows:
        return
    if api is None:
        api = Api(a.server)
        api.login(a.user)
    found, missing, unsure = match_all(api, bank, rows, fresh=a.fresh_match)
    print(f"matched {len(found)}, not in Pennywise {len(missing)}, unsure {len(unsure)}")
    if missing or unsure:
        print("(unsure ones are applied to the closest payment)")
        by = {r["id"]: r for r in rows}

        def line(tag, i):
            r = by[i]
            amt = r["amount_paise"] / 100
            print(f"  {tag} {r['date']}  {amt:>12,.2f}  {r['bank']} {r['account_type']} ••{r['last4']}"
                  f"  {r['merchant'][:70]}  ({i})")

        for i in sorted(missing, key=lambda i: by[i]["date"]):
            line("not found", i)
        for i in sorted(unsure, key=lambda i: by[i]["date"]):
            line("unsure   ", i)
        # dates per account: which days are missing, so you know how far back to fetch
        spans: dict[str, list[str]] = {}
        for i in missing + unsure:
            r = by[i]
            spans.setdefault(f"{r['bank']} {r['account_type']} ••{r['last4']}", []).append(r["date"])
        print("\nDates per account:")
        for acct, ds in sorted(spans.items()):
            ds = sorted(set(ds))
            print(f"  {acct}: {len(ds)} days, from {ds[0]} to {ds[-1]}")
            print("    " + ", ".join(ds))
        if missing and not a.skip_missing:
            raise SystemExit("ERROR: some payments are not in Pennywise 2.0. Nothing was changed. "
                             "Fetch the full history first, or run again with --skip-missing.")
        rows = [r for r in rows if r["id"] in found]

    cats, made = categories(api), []
    sys.path.insert(0, WIDGET)
    from txdb import receipts as wr  # noqa: E402
    parts = wr.category_parts(conn, {r["id"]: (r["category"], r["subcategory"]) for r in rows}) or {}
    n = dict(category=0, multi=0, kept_hand=0, kept_lines=0, name=0, note=0, split=0, paid_back=0, bill=0, trip=0)
    renamed = set()
    total = len(rows)
    for k, r in enumerate(rows, 1):
        print(f"\r  {'applying' if a.apply else 'checking'} {k}/{total}", end="", flush=True)
        m = found[r["id"]]
        tid = m["id"]
        cat_set = False
        if r["kind_w"] not in OWN_LOGIC and r["category"]:
            ps = parts.get(r["id"]) if r["kind_w"] == "spend" else None
            if m.get("cat_source") == "user":
                n["kept_hand"] += 1
            elif ps and len(ps) >= 2:
                sign = -1 if r["amount_paise"] < 0 else 1
                lines = []
                for x in ps:
                    cid = category_id(api, cats, x["category"], x["subcategory"], sign > 0, a.apply, made)
                    lines.append({"amount": {"minor": sign * abs(round(float(x["amount"]) * 100))}, "category_id": cid})
                # make the lines add up to the payment exactly (bill rounding)
                lines[0]["amount"]["minor"] += r["amount_paise"] - sum(l["amount"]["minor"] for l in lines)
                n["multi"] += 1
                if a.apply:
                    api.cmd("alloc.set", {"txn_id": tid, "lines": lines})
            else:
                cid = category_id(api, cats, r["category"], r["subcategory"], r["amount_paise"] > 0, a.apply, made)
                if cid and cid != m.get("category_id"):
                    n["category"] += 1
                    cat_set = True
                    if a.apply:
                        if m.get("split"):
                            # my part takes the category the payment has when it is split
                            api.cmd("split.remove", {"txn_id": tid})
                        try:
                            api.cmd("txn.categorise", {"id": tid, "category_id": cid})
                        except SystemExit as e:
                            # The payment already has its own category lines (a bill split by item).
                            # Those are the user's work: leave them, do not stop the run.
                            if "split into categories" not in str(e):
                                raise
                            n["category"] -= 1
                            n["kept_lines"] += 1
                            cat_set = False
        if r["name"] and m.get("payee_id") and m["payee_id"] not in renamed:
            renamed.add(m["payee_id"])
            n["name"] += 1
            if a.apply:
                api.cmd("payee.rename", {"id": m["payee_id"], "name": r["name"][:60]})
        if r["note"] and r["note"] != m.get("note"):
            n["note"] += 1
            if a.apply:
                api.cmd("txn.note", {"id": tid, "note": r["note"][:1000]})
        if r["shares"] and (not m.get("split") or cat_set):
            n["split"] += 1
            if a.apply:
                det = None
                try:
                    det = json.loads(r["split_detail"]) if r["split_detail"] else None
                except ValueError:
                    pass
                try:
                    put = api.cmd("split.set", {"txn_id": tid, "shares": r["shares"], "detail": det}) or {}
                except SystemExit as e:
                    # The payment is already split into category lines (the user's own work, or a
                    # bill split by item): keep them and go on with the next payment.
                    if "split into categories" not in str(e):
                        raise
                    n["split"] -= 1
                    n["kept_lines"] += 1
                    put = {}
                m["shares"] = [dict(sh, settled=False) for sh in put.get("shares", [])]
        # Who already paid back in the widget (cash or a credit): mark it here too.
        if r.get("paid_back"):
            now = m.get("shares") or []
            if not a.apply and not now:
                # dry run before the split exists: count who would be marked
                n["paid_back"] += len(r["paid_back"])
            for sh in now:
                if not sh.get("settled") and sh["name"].strip().lower() in r["paid_back"]:
                    n["paid_back"] += 1
                    if a.apply:
                        api.cmd("split.settle", {"id": sh["id"]})
        bills = receipts_for(conn, r["id"])
        have = m.get("bill_list") or []
        keys = {b["import_key"] for b in have if b.get("import_key")}
        bare = [b["id"] for b in have if not b.get("read")]
        for b in bills:
            if b["old_id"] in keys:
                continue
            n["bill"] += 1
            if not a.apply:
                continue
            read = dict(b["read"])
            read["details"] = {**read["details"], "import_key": b["old_id"]}
            if bare:
                bid = bare.pop(0)          # a photo an earlier run uploaded without its content
            else:
                ctype = "image/png" if b["photo"][:4] == b"\x89PNG" else "image/jpeg"
                bid = api.call("POST", f"/api/v1/bills?txn={tid}&read=0", raw=b["photo"], ctype=ctype)["id"]
            api.cmd("bill.read", {"id": bid, **read})
    print()
    # Trip payments the widget added to a trip or took out of it (the trips
    # themselves come from plan.py; run it first).
    trips = {t["name"].lower(): t for t in api.call("GET", "/api/v1/views/trips")["trips"]}
    for name, wid, mode in conn.execute(
        "SELECT t.name, m.transaction_id, m.mode FROM trip_members m JOIN trips t ON t.id = m.trip_id"
    ):
        t = trips.get(name.lower())
        if not t or wid not in found:
            continue
        tid = found[wid]["id"]
        now = next((x["how"] for x in t["txns"] if x["id"] == tid), None)
        if now == mode:
            continue
        n["trip"] += 1
        if a.apply:
            api.cmd("trip.member", {"trip_id": t["id"], "txn_id": tid, "mode": mode})
    tidy(api, a.apply)
    print(("applied: " if a.apply else "would apply: ") + ", ".join(f"{k} {v}" for k, v in n.items()))
    if made:
        print(f"categories {'made' if a.apply else 'to make'}: {len(set(made))}")
    if not a.apply:
        print("Dry run. Run again with --apply to write.")
