"""Settings for one HDFC fetch, set by `pwfetch.banks.hdfc.fetch`.

HDFC logs in with the customer ID and password saved in Pennywise plus an SMS
OTP, or (with no saved login) by a QR code scanned with the HDFC app. The
login comes from the hello message and is never stored here.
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
