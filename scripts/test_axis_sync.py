"""The Axis scripts against a made-up server."""
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools" / "import"))

import axis_sync  # noqa: E402


class FakeApi:
    def __init__(self, jobs):
        self.jobs, self.sent = jobs, []

    def call(self, method, path, body=None):
        if path.endswith("/answer"):
            self.sent.append(body["value"])
            self.jobs.pop(0)
            return {}
        job = self.jobs[0]
        if job["status"] == "running" and len(self.jobs) > 1:
            self.jobs.pop(0)
        return {"job": job}


def test_each_question_is_answered_once():
    def need(n):
        return {"status": "need_otp", "asks": n, "need": {}, "progress": ["x"]}
    api = FakeApi([{"status": "running", "progress": []}, need(1), need(2), {"status": "done", "progress": ["end"]}])
    answers = ["111111", "222222"]
    assert axis_sync.follow(api, ask=lambda j: answers.pop(0), pause=0)["status"] == "done"
    assert api.sent == ["111111", "222222"]


def test_axis_must_be_set_up():
    with pytest.raises(SystemExit, match="not set up"):
        axis_sync.pick_bank([{"bank": "sbi"}])
    with pytest.raises(SystemExit, match="login is not saved"):
        axis_sync.pick_bank([{"bank": "axis", "has_login": False}])
