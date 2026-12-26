"""Each login with a password says when it is sent: from then on the bank's SMS can come, and the server
must not give a copied code to another bank."""
from pathlib import Path

import pytest

BANKS = Path(__file__).parent.parent / "src/pwfetch/banks"


@pytest.mark.parametrize("name", ["axis/login.py", "sbi/login.py", "hdfc/password_login.py"])
def test_the_login_is_announced_right_before_the_click(name):
    lines = [ln.strip() for ln in (BANKS / name).read_text().splitlines()]
    at = [i for i, ln in enumerate(lines) if "LOGIN_BUTTON)" in ln and "click" in ln]
    assert at and all(lines[i - 1] == "guard.login_sent()" for i in at)
