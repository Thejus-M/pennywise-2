"""Settings for one Axis fetch. The customer ID and password come from the
hello message (the login saved in Pennywise); they are never printed or
written anywhere."""
from pathlib import Path

LOGIN_URL = "https://omni.axis.bank.in/axisretailbanking/"

USERNAME = ""
PASSWORD = ""
# The fetch's private temporary folder (debug pages); removed at the end.
OUTPUT_DIR = Path("/nonexistent")


def status(stage: str, msg: str) -> None:
    """Progress for the job sheet; set by configure()."""


def configure(username: str, password: str, workdir: Path, on_status) -> None:
    global USERNAME, PASSWORD, OUTPUT_DIR, status
    USERNAME, PASSWORD, OUTPUT_DIR = username, password, workdir
    status = on_status
