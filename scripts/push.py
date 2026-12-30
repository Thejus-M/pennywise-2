#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["pywebpush>=2.0", "cryptography>=42"]
# ///
"""Web push for the reminders of Pennywise 2.

  push.py key KEYFILE          print the public key (and make the key pair when there is none)
  push.py send KEYFILE         read {"sub": {...}, "text": "...", "tag": "..."} on stdin, send it

The text is short and plain: it names no bank, card or amount. The push service only carries it,
encrypted for the user's browser. Exit 2: the browser has gone (the subscription should be dropped).
"""
from __future__ import annotations

import base64
import json
import os
import sys
from pathlib import Path

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import ec


def key(path: Path) -> ec.EllipticCurvePrivateKey:
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        k = ec.generate_private_key(ec.SECP256R1())
        pem = k.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption())
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(fd, "wb") as f:
            f.write(pem)
    return serialization.load_pem_private_key(path.read_bytes(), password=None)


def public(k: ec.EllipticCurvePrivateKey) -> str:
    raw = k.public_key().public_bytes(serialization.Encoding.X962, serialization.PublicFormat.UncompressedPoint)
    return base64.urlsafe_b64encode(raw).rstrip(b"=").decode()


def main() -> int:
    if len(sys.argv) != 3 or sys.argv[1] not in ("key", "send"):
        print(__doc__, file=sys.stderr)
        return 1
    path = Path(sys.argv[2])
    k = key(path)
    if sys.argv[1] == "key":
        print(public(k))
        return 0
    from pywebpush import WebPushException, webpush

    msg = json.loads(sys.stdin.read())
    try:
        webpush(
            subscription_info=msg["sub"],
            data=json.dumps({"text": msg["text"], "tag": msg.get("tag", "")}),
            vapid_private_key=str(path),
            vapid_claims={"sub": "mailto:pennywise@localhost"},
            ttl=6 * 3600,
            # Phones hold back normal pushes while they sleep: a reminder should show at once.
            headers={"Urgency": "high"},
        )
    except WebPushException as e:
        code = getattr(e.response, "status_code", 0)
        print(f"push failed: HTTP {code}", file=sys.stderr)
        return 2 if code in (404, 410) else 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
