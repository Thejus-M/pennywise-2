"""The login QR redrawn in the widget's look reads back the same."""
import shutil
import subprocess

import pytest

from pwfetch import qr_style
from pwfetch.qr import QrSender

pytestmark = pytest.mark.skipif(not (shutil.which("zbarimg") and shutil.which("qrencode")),
                                reason="zbarimg and qrencode are needed")

PAYLOAD = "https://netbanking.example/qr-login?token=" + "A1b2C3d4" * 8


def bank_png(text: str) -> bytes:
    return subprocess.run(["qrencode", "-o", "-", "-s", "4", text], capture_output=True, check=True).stdout


@pytest.mark.parametrize("bank", ["hdfc", "icici"])
def test_redrawn_code_reads_back(bank):
    payload, png = qr_style.restyle(bank_png(PAYLOAD), bank)
    assert payload == PAYLOAD
    assert qr_style.decode(qr_style._inverted(png)) == PAYLOAD


def test_sender_sends_the_redrawn_code_once():
    sent = []
    q = QrSender(lambda *a, **k: sent.append(k), 60, bank="hdfc")
    assert q.show(bank_png(PAYLOAD))
    # The same code drawn again at another size is not sent twice.
    assert not q.show(subprocess.run(["qrencode", "-o", "-", "-s", "6", PAYLOAD], capture_output=True).stdout)
    assert len(sent) == 1
