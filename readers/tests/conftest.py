import pytest


@pytest.fixture(autouse=True)
def no_home_server(tmp_path, monkeypatch):
    """No test talks to the real model server at home."""
    monkeypatch.setenv("PW_LLM_DIR", str(tmp_path / "none"))
