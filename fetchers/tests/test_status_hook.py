"""The status hook pwfetch.run installs must take the extra keyword
arguments the SBI code passes (login.py sends digits= and auto= with the
OTP prompt)."""

from pathlib import Path

from pwfetch.banks.sbi import config


def test_status_hook_takes_extra_keywords(tmp_path: Path) -> None:
    sent: list[tuple[str, str]] = []
    # The same shape as the hook in pwfetch/run.py.
    config.configure("u", "p", tmp_path, lambda s, m, **_: sent.append((s, m)))
    config.status("otp-needed", "Enter the OTP", digits=6, auto=True)
    config.status("logging-in", "Logged in")
    assert sent == [("otp-needed", "Enter the OTP"), ("logging-in", "Logged in")]
