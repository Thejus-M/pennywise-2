import base64
import json

from pwread import mirage
from test_crop import call, fake_prodcrop


def test_not_set_up_or_broken_is_no_fault(tmp_path, monkeypatch):
    monkeypatch.delenv("PW_MIRAGE", raising=False)
    assert mirage.boxes(tmp_path / "a.jpg", tmp_path / "o.json") is False
    # An engine that does not load: the cutter goes on with the pixels alone.
    (tmp_path / "libcactus.so").write_bytes(b"no library")
    (tmp_path / "mirage.cact").write_bytes(b"no model")
    env = {"PW_SANDBOXED": "1", "PW_MIRAGE": str(tmp_path), "PRODCROP": fake_prodcrop(tmp_path)}
    out, code = call(env, {"image_b64": base64.b64encode(b"x").decode(), "mime": "image/jpeg", "items": [{"description": "Tea"}]})
    assert code == 0 and len(out["items"]) == 1


def test_the_boxes_go_to_prodcrop(tmp_path, monkeypatch):
    from pwread import crop

    monkeypatch.setattr(mirage, "boxes", lambda shot, out: out.write_text("{}") > 0)
    seen = []

    class Done:
        returncode, stdout = 0, json.dumps({"items": []})

    monkeypatch.setattr(crop.subprocess, "run", lambda cmd, **k: seen.append(cmd) or Done)
    crop.run({"image_b64": base64.b64encode(b"x").decode(), "items": []}, "prodcrop")
    assert seen[0][-2] == "--mirage" and seen[0][-1].endswith("mirage.json")
