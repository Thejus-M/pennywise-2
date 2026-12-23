"""Rebuild src/lib/p2/catIconNodes.json from catIcons.json (lucide drawings).

    uv run --no-project python scripts/gen-cat-icons.py

Reads the drawing of every named icon from node_modules/@lucide/svelte (ISC licence).
"""
import json, re, sys, pathlib

root = pathlib.Path(__file__).resolve().parent.parent
names = sorted(set(json.loads((root / "src/lib/p2/catIcons.json").read_text()).values()))
base = root / "node_modules/@lucide/svelte/dist/icons"
out, missing = {}, []
for n in names:
    f = base / f"{n}.svelte"
    if not f.exists():
        missing.append(n)
        continue
    m = re.search(r"__iconData = (\{.*?\});", f.read_text(), re.S)
    out[n] = json.loads(m.group(1))["node"]
if missing:
    sys.exit("missing lucide icons: " + ", ".join(missing))
(root / "src/lib/p2/catIconNodes.json").write_text(json.dumps(out, separators=(",", ":")) + "\n")
print(len(out), "icons")
