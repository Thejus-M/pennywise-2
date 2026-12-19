"""Settings for one ICICI fetch. It logs in with the saved user id and
password when there is one, else by a QR code scanned with the ICICI app."""
from pathlib import Path

LOGIN_URL = ("https://retailnetbanking.icici.bank.in/login-page"
             "?utm_source=website&utm_medium=onelink&utm_campaign=home_home_na")

# How long the fetch waits for the scan, in seconds. ICICI draws a new code
# about every 30 seconds and stops after a few.
LOGIN_TIMEOUT = 300.0
# How long one code is shown (measured on the old fetcher's live runs).
QR_TTL_S = 30.0

# The fetch's private temporary folder (debug pages); removed at the end.
OUTPUT_DIR = Path("/nonexistent")


def configure(workdir: Path) -> None:
    global OUTPUT_DIR
    OUTPUT_DIR = workdir
