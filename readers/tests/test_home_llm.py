"""The model server at home: used when free, never in the way of another job, and never outside the house."""
import json
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer

import pytest

from pwread import guess, home_llm, llm


class Fake(BaseHTTPRequestHandler):
    busy = vision = False
    task = 7
    path = "/m/Qwen3.5-9B.gguf"
    asked: list = []
    reply = '{"ok": 1}'
    cut = False

    def log_message(self, *a):
        pass

    def _json(self, o):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps(o).encode())

    def do_GET(self):
        c = type(self)
        assert self.headers["Authorization"] == "Bearer k"
        if self.path == "/props":
            return self._json({"modalities": {"vision": c.vision}, "model_path": c.path})
        self._json([{"is_processing": c.busy, "id_task": c.task, "n_ctx": 8000}])

    def do_POST(self):
        c = type(self)
        c.asked.append(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
        c.task += 1
        self.send_response(200)
        self.end_headers()
        for m in ({"choices": [{"delta": {"reasoning_content": "hm"}}]}, {"choices": [{"delta": {"content": c.reply}}]}):
            self.wfile.write(b"data: " + json.dumps(m).encode() + b"\n\n")
        if not c.cut:
            self.wfile.write(b'data: {"choices":[{"delta":{},"finish_reason":"stop"}],"timings":{"prompt_n":5,"prompt_ms":2.0,"predicted_n":3,"predicted_ms":4.0}}\n\ndata: [DONE]\n\n')


@pytest.fixture
def server(tmp_path, monkeypatch):
    class F(Fake):
        asked = []
    s = HTTPServer(("127.0.0.1", 0), F)
    threading.Thread(target=s.serve_forever, daemon=True).start()
    (tmp_path / "url").write_text(f"http://127.0.0.1:{s.server_port}\n")
    (tmp_path / "key").write_text("k\n")
    monkeypatch.setenv("PW_LLM_DIR", str(tmp_path))
    monkeypatch.setattr(home_llm, "QUIET", 0.05)
    monkeypatch.setattr(home_llm, "LOOK_EVERY", 0.02)
    monkeypatch.setattr(home_llm, "WAIT", 0.0)
    monkeypatch.setattr(home_llm, "_ours", set())
    monkeypatch.setattr(home_llm, "_gave_up", None)
    yield F
    s.shutdown()


def test_an_answer_with_its_model_and_times(server):
    seen = []
    a = home_llm.answer("hi", on_text=lambda k, p: seen.append(k))
    assert a["text"] == '{"ok": 1}' and a["model"] == "Qwen3.5-9B (home server)" and not a["capped"]
    assert a["stats"]["eval_count"] == 3 and a["stats"]["eval_duration"] == 4_000_000
    assert seen == ["thinking", "answer"]


def test_it_stays_away_from_a_server_that_works_for_another_job(server):
    server.busy = True
    assert home_llm.answer("hi") is None
    server.busy = False
    old = home_llm._slot

    def between(setup):  # another job came and went while we looked
        server.task += 1
        return old(setup)
    home_llm._slot = between
    try:
        assert home_llm.answer("hi") is None
    finally:
        home_llm._slot = old
    assert server.asked == []


def test_a_busy_server_is_waited_for_and_the_reason_is_told(server, monkeypatch):
    monkeypatch.setattr(home_llm, "WAIT", 5.0)
    server.busy, waits = True, []

    def wait():
        waits.append(1)
        server.busy = False
    assert home_llm.answer("hi", on_wait=wait) and waits == [1] and home_llm.why == ""
    monkeypatch.setattr(home_llm, "WAIT", 0.1)
    server.busy = True
    assert home_llm.answer("hi", on_wait=lambda: waits.append(2)) is None and home_llm.why == "busy"
    # One wait for nothing is enough for a while.
    assert home_llm.answer("hi", on_wait=lambda: waits.append(3)) is None and waits == [1, 2]
    assert home_llm.answer("hi", images=["AA"]) is None and home_llm.why == "blind"


def test_no_photo_for_a_model_that_cannot_see_and_no_text_that_is_too_long(server):
    assert home_llm.answer("hi", images=["AA"]) is None
    assert home_llm.answer("x" * 30000) is None
    assert server.asked == []
    server.vision = True
    assert home_llm.answer("hi", images=["AA"])
    server.path = "/m/gemma-4-E4B.gguf"  # it sees, but it reads bills badly
    assert home_llm.answer("hi", images=["AA"]) is None and home_llm.why == "blind"


def test_an_answer_that_was_cut_off_is_no_answer(server):
    server.cut = True
    assert home_llm.answer("hi") is None


@pytest.mark.parametrize("url", ["http://8.8.8.8:8080", "http://example.com", "ftp://127.0.0.1", ""])
def test_only_an_address_in_the_house(server, tmp_path, url):
    (tmp_path / "url").write_text(url)
    assert home_llm._setup() is None and home_llm.answer("hi") is None


def test_the_reader_and_the_category_guess_ask_it_first_and_the_local_model_after(server, monkeypatch):
    local = []
    monkeypatch.setattr(llm, "thinks", lambda m: False)
    monkeypatch.setattr(guess, "reachable", lambda: False)  # no local model needed
    monkeypatch.setattr(llm, "_call", lambda *a: local.append(1) or llm._Reply('{"ok": 2}'))
    assert llm.generate_json("gemma4:e2b", "hi") == {"ok": 1} and not local
    server.reply = '{"results":[{"i":1,"category":"Food Out","subcategory":"","why":"Tea"}]}'
    rows = [{"id": "a", "text": "TEA", "amount_minor": -1000}]
    cats = [{"name": "Food Out", "type": "expense", "subcategories": []}]
    said = []
    monkeypatch.setattr(guess, "out", lambda **f: said.append(f))
    assert guess.run({"rows": rows, "categories": cats}) == 0
    assert said[0]["results"][0]["category"] == "Food Out" and said[-1]["model"] == "Qwen3.5-9B (home server)"
    server.busy = True
    assert llm.generate_json("gemma4:e2b", "hi") == {"ok": 2} and local


class Dies(Fake):
    """A chunked answer whose connection ends inside a chunk: the server stopped."""
    protocol_version = "HTTP/1.1"

    def _json(self, o):
        b = json.dumps(o).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def do_POST(self):
        self.rfile.read(int(self.headers["Content-Length"]))
        self.send_response(200)
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        self.wfile.write(b'50\r\ndata: {"cho')
        self.wfile.flush()
        self.close_connection = True
        self.connection.shutdown(2)


def test_a_server_that_dies_halfway_is_no_answer(server, tmp_path):
    s = HTTPServer(("127.0.0.1", 0), Dies)
    threading.Thread(target=s.serve_forever, daemon=True).start()
    (tmp_path / "url").write_text(f"http://127.0.0.1:{s.server_port}")
    try:
        assert home_llm.answer("hi") is None
    finally:
        s.shutdown()


def test_a_category_answer_that_is_no_use_goes_to_the_local_model(server, monkeypatch):
    server.reply = "not json"
    local = []

    def ollama(*a, **k):
        local.append(1)
        raise OSError("no local model here")
    monkeypatch.setattr(guess, "reachable", lambda: True)
    real = guess.urllib.request.urlopen
    monkeypatch.setattr(guess.urllib.request, "urlopen",
                        lambda r, *a, **k: real(r, *a, **k) if "/api/" not in getattr(r, "full_url", str(r)) else ollama())
    monkeypatch.setattr(guess, "out", lambda **f: None)
    guess.run({"rows": [{"id": "a", "text": "TEA", "amount_minor": -1000}],
               "categories": [{"name": "Food Out", "type": "expense", "subcategories": []}]})
    assert local


def test_a_free_slot_is_taken_and_our_own_last_job_needs_no_wait(server, monkeypatch):
    slots = [{"id": 0, "is_processing": True, "id_task": 5, "n_ctx": 8000}, {"id": 1, "is_processing": False, "id_task": 9, "n_ctx": 8000}]
    real = server._json
    monkeypatch.setattr(server, "_json", lambda self, o: real(self, slots if isinstance(o, list) else o))
    server.vision = True
    assert home_llm.places() == (2, 1)
    monkeypatch.setattr(home_llm, "QUIET", 60.0)     # the test would hang here if it looked at the wrong slot
    monkeypatch.setattr(home_llm, "_ours", {9})
    told = []
    monkeypatch.setattr(home_llm, "ON_TASK", told.append)
    assert home_llm.answer("hi") and server.asked[-1]["id_slot"] == 1 and server.asked[-1]["return_progress"] is True
    assert told == [9]


def test_it_tells_how_much_of_the_photo_it_has_looked_at(server, monkeypatch):
    def post(self):
        self.rfile.read(int(self.headers["Content-Length"]))
        self.send_response(200)
        self.end_headers()
        for m in ({"choices": [], "prompt_progress": {"total": 900, "processed": 450}},
                  {"choices": [{"delta": {"content": "{}"}, "finish_reason": "stop"}]}):
            self.wfile.write(b"data: " + json.dumps(m).encode() + b"\n\n")
    monkeypatch.setattr(server, "do_POST", post)
    seen = []
    assert home_llm.answer("hi", on_look=lambda a, b: seen.append((a, b))) and seen == [(450, 900)]


def test_the_photo_is_prepared_before_the_turn_and_the_turn_is_asked_once(monkeypatch):
    calls = []
    monkeypatch.setattr(llm, "TURN", lambda: calls.append(1))
    llm.take_turn()
    llm.take_turn()
    assert calls == [1]
