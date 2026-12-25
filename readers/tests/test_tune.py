"""The server's settings reach the models of this one job."""
import pytest

from pwread import home_llm, llm, tune


@pytest.fixture(autouse=True)
def back():
    was = {m: dict(vars(m)) for m in (home_llm, llm)}
    yield
    for m, v in was.items():
        for k in ("HOME", "ON", "WAIT", "QUIET", "READS_PHOTOS", "LOCAL", "THINK", "KEEP_ALIVE", "MAX_WIDTH", "DEFAULT_VISION_MODEL", "VISION_MODEL_GEMMA"):
            if k in v:
                setattr(m, k, v[k])


def test_use():
    tune.use(None)
    assert home_llm.ON and llm.LOCAL
    tune.use({"ai_home": False, "ai_local": False, "ai_wait": 10, "ai_quiet": 0, "ai_photo_models": "Demo", "ai_model": "demo:1b",
              "ai_think": False, "ai_keep": 5, "ai_width": 1000})
    assert home_llm.answer("hi") is None and home_llm.WAIT == 600 and home_llm.READS_PHOTOS == "demo"
    assert not llm.available() and llm.generate_json("demo:1b", "hi", on_chunk=lambda t: None) == {}
    assert (llm.DEFAULT_VISION_MODEL, llm.KEEP_ALIVE, llm.MAX_WIDTH, llm.THINK) == ("demo:1b", "5m", 1000, False)


def test_somebody_elses_bill_never_goes_to_the_files_server(monkeypatch, tmp_path):
    (tmp_path / "url").write_text("http://10.0.0.1:1")
    (tmp_path / "key").write_text("k")
    monkeypatch.setenv("PW_LLM_DIR", str(tmp_path))
    assert home_llm._setup() == ("http://10.0.0.1:1", "k")
    tune.use({"home": None})
    assert home_llm._setup() is None
    tune.use({"home": {"url": "http://10.0.0.4:8080/", "key": "own"}})
    assert home_llm._setup() == ("http://10.0.0.4:8080", "own")


def test_only_a_model_that_reads_well_gets_photos():
    p = {"modalities": {"vision": True}, "model_path": "/m/Qwen3.5-9B.gguf"}
    assert home_llm.sees(p)
    assert not home_llm.sees(p | {"model_path": "/m/gemma-4-E4B.gguf"}) and not home_llm.sees(p | {"modalities": {}})
