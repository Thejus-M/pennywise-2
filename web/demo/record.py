"""Record the answers of the demo server for the public demo page: made-up data only.
Usage: uv run --no-project --with playwright python demo/record.py http://localhost:8690 OUT_DIR
It logs in as the demo user, opens the pages of the app, and saves each answer that a page asked for."""
import hashlib
import json
import pathlib
import sys
import time

from playwright.sync_api import sync_playwright

base, out = sys.argv[1], pathlib.Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
index: dict[str, list[str]] = {}
SKIP = ("/auth/demo", "/calendar.ics", "/admin/")


def keep(path: str, body: bytes, kind: str) -> None:
    if path in index or any(s in path for s in SKIP):
        return
    ext = {"application/json": "json", "image/jpeg": "jpg", "image/png": "png", "image/webp": "webp"}.get(kind.split(";")[0], "bin")
    name = f"{hashlib.sha256(path.encode()).hexdigest()[:16]}.{ext}"
    (out / name).write_bytes(body)
    index[path] = [name, kind]


with sync_playwright() as p:
    b = p.chromium.launch(executable_path="/usr/bin/chromium")
    c = b.new_context(viewport={"width": 1440, "height": 900}, service_workers="block")
    g = c.new_page()

    def seen(r):
        path = r.url.removeprefix(base)
        if path.startswith("/api/v1/") and r.request.method == "GET" and r.status == 200:
            try:
                keep(path.removeprefix("/api/v1"), r.body(), r.headers.get("content-type", "application/json"))
            except Exception:  # noqa: BLE001 - a page left before its answer came
                pass

    g.on("response", seen)
    g.goto(base + "/")
    who = g.evaluate("fetch('/api/v1/auth/demo').then(r => r.json())")
    if who["username"] != "demo.pennywise":
        sys.exit("This is not a demo server.")
    g.evaluate("n => localStorage.setItem('pw2.fingerprint.no', n)", who["username"])
    g.get_by_label("Username").fill(who["username"])
    g.get_by_label("Password", exact=True).fill(who["password"])
    g.get_by_role("button", name="Log in", exact=True).click()
    g.wait_for_selector(".app")
    g.wait_for_timeout(1500)

    def go(u):
        g.evaluate("u => { const a = document.createElement('a'); a.href = u; document.querySelector('.app').append(a); a.click(); a.remove(); }", u)
        g.wait_for_timeout(1100)

    for w in (1440, 390):
        g.set_viewport_size({"width": w, "height": 900})
        for u in ("/", "/transactions", "/insights", "/receipts", "/trips", "/bills", "/accounts", "/items", "/people", "/vehicles",
                  "/activity", "/settings/look", "/settings/banks", "/settings/rules", "/settings/cleanup", "/settings/ai",
                  "/settings/calendar", "/settings/server", "/settings/times", "/settings/security", "/settings/about", "/settings/records"):
            go(u)

    def ask(path):
        """What a tap on a thing asks for."""
        r = c.request.get(base + "/api/v1" + path)
        for _ in range(3):
            if r.status != 429:
                break
            time.sleep(2)
            r = c.request.get(base + "/api/v1" + path)
        if r.status == 200:
            keep(path, r.body(), r.headers.get("content-type", "application/json"))
        return r

    # The photos of the bills and their items, and what a tap on a payment asks for.
    data = lambda path: json.loads((out / index[path][0]).read_bytes())  # noqa: E731
    bills = data("/views/bills")["bills"]
    for x in bills:
        for one in [x["id"], *(q["id"] for q in x.get("pages") or [])]:
            ask(f"/bills/{one}/photo")
        if x.get("poster"):
            ask(f"/bills/{x['poster']}/items/999999/photo")
        for n, i in enumerate(x.get("items") or []):
            if i.get("page_photo"):
                ask(f"/bills/{i['page_photo']['id']}/items/{i['page_photo']['line']}/photo")
            elif i.get("photo") or i.get("photo_no") is not None or (i.get("photo_line") or -1) >= 0:
                at = next((v for v in (i.get("photo_no"), i.get("photo_line")) if v is not None), n)
                ask(f"/bills/{x['id']}/items/{at}/photo")
    print(len(index), "answers,", len(bills), "bills")
    (out / "index.json").write_text(json.dumps({"day": time.strftime("%Y-%m-%d"), "answers": index}))
    b.close()
