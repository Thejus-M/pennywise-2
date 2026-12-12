"""Settings for one HDFC fetch, set by `pwfetch.banks.hdfc.fetch`.

HDFC logs in only by a QR code scanned with the HDFC app: there is no user
id or password here, and none is ever typed.
"""
from pathlib import Path

LOGIN_URL = "https://now.hdfc.bank.in/"

# The fetch's private temporary folder (debug pages). `pwfetch.run` creates
# it and removes it when the run ends: bank pages are financial data and must
# not stay outside the user's vault.
OUTPUT_DIR = Path("/nonexistent")


def ensure_output_dir() -> Path:
    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
    return OUTPUT_DIR


def configure(workdir: Path) -> None:
    global OUTPUT_DIR
    OUTPUT_DIR = workdir
