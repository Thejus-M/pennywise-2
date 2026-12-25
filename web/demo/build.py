"""Make the public demo from a web build and the recorded answers.
Usage: uv run --no-project python demo/build.py BUILD_DIR RECORDED_DIR OUT_DIR [/base/]"""
import json
import pathlib
import re
import shutil
import sys

build, rec, out = (pathlib.Path(a) for a in sys.argv[1:4])
base = sys.argv[4] if len(sys.argv) > 4 else "/pennywise-2/"
here = pathlib.Path(__file__).parent
if out.exists() and any(out.iterdir()):
    sys.exit(f"{out} is not empty")
shutil.copytree(build, out, dirs_exist_ok=True)
(out / "service-worker.js").unlink(missing_ok=True)
shutil.copytree(rec, out / "data")
day = json.loads((rec / "index.json").read_text())["day"]


def fill(name):
    return (here / name).read_text().replace("__BASE__", base).replace("__DAY__", day)


# What the app reads from the address bar has no prefix; "back to the start" goes to the demo.
seen = [0, 0]
for f in (out / "_app").rglob("*.js"):
    old = f.read_text()
    new, a = re.subn(r"(?<![\w.])((?:window\.)?location)\.pathname\b(?!\s*=[^=])", "demoPath()", old)
    new, b = re.subn(r"(?<![\w.])((?:window\.)?location)\.href=([`'\"])/\2", lambda m: f"{m[1]}.href={json.dumps(base)}", new)
    seen = [seen[0] + a, seen[1] + b]
    if new != old:
        f.write_text(new)
assert all(seen), seen

page = (out / "index.html").read_text()
assert page.count("<head>") == 1
(out / "app.html").write_text(page.replace("<head>", f'<head>\n<script src="{base}demo-shim.js"></script>\n<script src="{base}demo-tour.js" defer></script>', 1))
for name in ("index.html", "404.html"):
    (out / name).write_text(fill("boot.html"))
(out / "demo-sw.js").write_text(fill("sw.js"))
(out / "demo-shim.js").write_text(fill("shim.js"))
(out / "demo-tour.js").write_text(fill("tour.js"))
(out / ".nojekyll").touch()
print("made", out, sum(f.stat().st_size for f in out.rglob("*") if f.is_file()) // 1024, "KB")
