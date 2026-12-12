"""The browser profile round trip: pack, unpack, cache pruning, and unsafe
tar entries refused."""

import base64
import io
import tarfile
from pathlib import Path

from pwfetch import profile


def test_round_trip_drops_caches(tmp_path: Path) -> None:
    src = tmp_path / "src"
    (src / "Default" / "Cache").mkdir(parents=True)
    (src / "Default" / "Cache" / "big").write_bytes(b"x" * 1000)
    (src / "Default" / "Cookies").write_bytes(b"cookie-jar")
    (src / "Local State").write_text("{}")
    b64 = profile.pack(src)
    assert b64
    out = tmp_path / "out"
    assert profile.unpack(b64, out)
    assert (out / "Default" / "Cookies").read_bytes() == b"cookie-jar"
    assert (out / "Local State").read_text() == "{}"
    assert not (out / "Default" / "Cache").exists()


def test_nothing_saved_gives_an_empty_folder(tmp_path: Path) -> None:
    assert not profile.unpack(None, tmp_path / "p")
    assert (tmp_path / "p").is_dir()
    assert not profile.unpack("not base64!!", tmp_path / "q")


def test_unsafe_entries_are_refused(tmp_path: Path) -> None:
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        info = tarfile.TarInfo("../escape")
        info.size = 2
        tar.addfile(info, io.BytesIO(b"hi"))
    into = tmp_path / "box" / "p"
    assert not profile.unpack(base64.b64encode(buf.getvalue()).decode(), into)
    assert not (tmp_path / "box" / "escape").exists()
