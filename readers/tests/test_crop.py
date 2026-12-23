import base64
import json
import os
import stat
import subprocess
import sys
from pathlib import Path

PNG = b"\x89PNG\r\n\x1a\n" + b"0" * 20


def fake_prodcrop(d: Path) -> str:
    """A stand-in: writes one crop for item 0 and says item 1 is not found."""
    p = d / "prodcrop"
    p.write_text(
        "#!/bin/sh\n"
        'out="$5"; mkdir -p "$out"\n'
        'printf "\\211PNG\\r\\n\\032\\n00000000000000000000" > "$out/0.png"\n'
        'echo \'{"items":[{"status":"ok","image":"\'"$out"\'/0.png","confidence":0.9,"crop":{"x":1,"y":2,"w":3,"h":4}},{"status":"unsure"}]}\'\n'
    )
    p.chmod(p.stat().st_mode | stat.S_IEXEC)
    return str(p)


def call(env_extra, req):
    env = {**os.environ, **env_extra}
    r = subprocess.run([sys.executable, "-m", "pwread.crop"], input=json.dumps(req), capture_output=True, text=True, env=env)
    return json.loads(r.stdout), r.returncode


def test_refuses_without_sandbox(tmp_path):
    out, code = call({"PW_SANDBOXED": "0", "PRODCROP": fake_prodcrop(tmp_path)}, {})
    assert code == 1 and "sandbox" in out["error"]


def test_crops_found_items(tmp_path):
    req = {"image_b64": base64.b64encode(b"jpegbytes").decode(), "mime": "image/jpeg",
           "items": [{"description": "Tea", "qty": 1, "amount": 10}, {"description": "Cake", "qty": 1, "amount": 20}]}
    out, code = call({"PW_SANDBOXED": "1", "PRODCROP": fake_prodcrop(tmp_path)}, req)
    assert code == 0
    assert [i["i"] for i in out["items"]] == [0]
    assert base64.b64decode(out["items"][0]["png_b64"]).startswith(b"\x89PNG")
    assert out["items"][0]["crop"] == {"x": 1, "y": 2, "w": 3, "h": 4}
    assert not list(Path("/tmp").glob("pwcrop-*"))
