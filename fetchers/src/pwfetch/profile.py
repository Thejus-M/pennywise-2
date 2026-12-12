"""The bank's browser profile, carried between fetches.

The server keeps it encrypted in the user's vault (blobs.db) and sends it in
`hello.session_state`; it comes back in a `session_state` message. On disk it
lives only in the fetch's private temp workdir, which is removed at the end.
"""

from __future__ import annotations

import base64
import io
import shutil
import tarfile
from pathlib import Path

MAX_BYTES = 8 * 1024 * 1024

# Caches: large, rebuilt by the browser, and never needed to be "the same device".
PRUNE = (
    "Cache",
    "Code Cache",
    "GPUCache",
    "GrShaderCache",
    "GraphiteDawnCache",
    "ShaderCache",
    "DawnCache",
    "Crashpad",
    "Service Worker/CacheStorage",
    "Service Worker/ScriptCache",
    "component_crx_cache",
)


def unpack(b64: str | None, into: Path) -> bool:
    """Unpack a saved profile into `into`. False when there is none or it is bad."""
    into.mkdir(mode=0o700, parents=True, exist_ok=True)
    if not b64:
        return False
    try:
        data = base64.b64decode(b64, validate=True)
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
            # "data" refuses absolute paths, "..", links out of the folder and devices.
            tar.extractall(into, filter="data")
        return True
    except (ValueError, tarfile.TarError, OSError):
        shutil.rmtree(into, ignore_errors=True)
        into.mkdir(mode=0o700, parents=True, exist_ok=True)
        return False


def prune(folder: Path) -> None:
    for top in [folder, *(p for p in folder.iterdir() if p.is_dir())] if folder.exists() else []:
        for name in PRUNE:
            shutil.rmtree(top / name, ignore_errors=True)
    for lock in ("SingletonLock", "SingletonSocket", "SingletonCookie"):
        p = folder / lock
        if p.is_symlink() or p.exists():
            p.unlink(missing_ok=True)


def pack(folder: Path) -> str | None:
    """The profile as base64 tar.gz, or None when it is missing or too big."""
    if not folder.is_dir():
        return None
    prune(folder)
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        for p in sorted(folder.rglob("*")):
            if p.is_symlink() or not (p.is_file() or p.is_dir()):
                continue
            tar.add(p, arcname=str(p.relative_to(folder)), recursive=False)
    data = buf.getvalue()
    if len(data) > MAX_BYTES:
        return None
    return base64.b64encode(data).decode()
