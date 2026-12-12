"""Settings for one fetch, set by `pwfetch.run` from the `hello` line.

Credentials arrive only on stdin (docs/PROTOCOL.md) and live here in memory
for the length of the run. Nothing in this package prints or writes them.
"""
from pathlib import Path

LOGIN_URL = "https://yonoretail.sbi.bank.in/registration/welcome"
SBI_USERNAME = ""
SBI_PASSWORD = ""

# A private temporary folder for this run (CAPTCHA image, debug pages).
# `pwfetch.run` creates it and removes it when the run ends: bank pages are
# financial data and must not stay outside the user's vault.
OUTPUT_DIR = Path("/nonexistent")
ROOT = OUTPUT_DIR


def status(stage: str, message: str, **_) -> None:
    """Progress for the user's job sheet; replaced by `pwfetch.run`."""


def configure(username: str, password: str, workdir: Path, on_status) -> None:
    global SBI_USERNAME, SBI_PASSWORD, OUTPUT_DIR, ROOT, status
    SBI_USERNAME, SBI_PASSWORD = username, password
    OUTPUT_DIR = ROOT = workdir
    status = on_status
