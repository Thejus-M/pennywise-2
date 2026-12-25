"""Product photos for a bill: the photo and the items in on stdin (one JSON object), the
cut pictures out on stdout (one JSON object). Runs `prodcrop` (PRODCROP) inside the sandbox.

The bill's names and amounts are written only to a private folder in the sandbox's own
memory-backed /tmp and are removed when the job ends. Without the sandbox this refuses to run.
"""

from __future__ import annotations

import base64
import binascii
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from . import mirage, poster

MAX_BYTES = 15 * 1024 * 1024


def out(**m) -> None:
    print(json.dumps(m, ensure_ascii=False), flush=True)


def run(req: dict, prodcrop: str) -> dict:
    try:
        photo = base64.b64decode(req.get("image_b64") or "", validate=True)
    except (binascii.Error, ValueError):
        return {"error": "the photo is not readable"}
    if not photo or len(photo) > MAX_BYTES:
        return {"error": "the photo is empty or too large"}
    if req.get("kind") == "movie":
        got = poster.cut(photo)
        return {"items": [], "poster": got and {"crop": got["crop"], "png_b64": base64.b64encode(got["png"]).decode()}}
    items = [i for i in (req.get("items") or []) if isinstance(i, dict)][:200]
    ext = {"image/png": ".png", "image/webp": ".webp"}.get(req.get("mime"), ".jpg")
    tmp = Path(tempfile.mkdtemp(prefix="pwcrop-"))
    try:
        os.chmod(tmp, 0o700)
        shot = tmp / f"bill{ext}"
        shot.write_bytes(photo)
        (tmp / "bill.json").write_text(json.dumps({"items": [
            {"description": str(i.get("description") or "")[:200], "qty": i.get("qty"), "amount": i.get("amount")}
            for i in items]}))
        try:
            looked = mirage.boxes(shot, tmp / "mirage.json")
            seen = ["--mirage", str(tmp / "mirage.json")] if looked else []
            p = subprocess.run([prodcrop, str(shot), "--bill", str(tmp / "bill.json"), "--out", str(tmp / "out"), *seen],
                               capture_output=True, text=True, timeout=120)
        except (subprocess.SubprocessError, OSError):
            return {"error": "the cropper could not run"}
        if p.returncode != 0:
            return {"error": "the cropper failed"}
        try:
            report = json.loads(p.stdout)
        except ValueError:
            return {"error": "the cropper sent something unreadable"}
        found = []
        for n, got in enumerate(report.get("items") or []):
            if not isinstance(got, dict) or got.get("status") != "ok" or not got.get("image"):
                continue
            path = Path(got["image"])
            try:
                png = path.read_bytes()
            except OSError:
                continue
            found.append({"i": n, "confidence": got.get("confidence"), "crop": got.get("crop"),
                          "png_b64": base64.b64encode(png).decode()})
        # Without Mirage this look does not count as its look: the bill gets another one later.
        return {"items": found, "mirage": looked}
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main() -> int:
    if os.environ.get("PW_SANDBOXED") != "1":
        out(error="the cropper runs only in the sandbox")
        return 1
    try:
        req = json.loads(sys.stdin.read(60 * 1024 * 1024))
    except ValueError:
        out(error="bad request")
        return 1
    prodcrop = os.environ.get("PRODCROP", "")
    if req.get("kind") != "movie" and (not prodcrop or not Path(prodcrop).is_file()):
        out(error="prodcrop is not installed")
        return 1
    out(**run(req, prodcrop))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
