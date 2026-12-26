"""The lines of the fetch log: the name of what is clicked, never what is typed. Made-up pages."""
import pytest

from pwfetch import steps


@pytest.fixture
def said(monkeypatch):
    from patchright import sync_api as patched
    from playwright import sync_api

    for lib in (sync_api, patched):
        for kind, names in ((lib.Locator, ("click", "check", "fill", "select_option")), (lib.Page, ("goto",))):
            for n in names:
                monkeypatch.setattr(kind, n, getattr(kind, n))
    out = []
    steps.tell(lambda t, **f: out.append((t, f)))
    yield out
    steps._SAY = None


def test_each_step_has_the_name_of_the_thing_and_no_typed_value(page, said):
    page.set_content("""<button>View Transactions</button><button aria-label="Account 12345678">x</button>
      <button id=k>7</button><button id=i><img alt="Right Arrow"></button>
      <label>Customer ID<input id=u></label><input id=p type=password placeholder=Password value=old-secret>
      <select aria-label="Rows per page"><option>10<option>20</select><button id=slow disabled>Next</button>""")
    page.locator("button").first.click()
    page.locator("button").nth(1).click()
    page.locator("#k").click()
    page.locator("#i").click()
    page.locator("#u").fill("my-user-id")
    page.locator("#p").fill("my-secret-pass")
    page.locator("#p").fill("")
    page.locator("select").select_option("20")
    with pytest.raises(Exception):
        page.locator("#slow").click(timeout=200)
    texts = [f["msg"] for _, f in said]
    assert texts == ['Click "View Transactions"', 'Click "Account ••••••••"', "Click a button", 'Click "Right Arrow"',
                     'Fill in "Customer ID"', 'Fill in "Password"', 'Choose in "Rows per page"', 'Click "Next"',
                     'That did not work (TimeoutError): Click "Next"']
    assert all(f["detail"] is True for _, f in said)
    assert "secret" not in str(said) and "my-user" not in str(said)


def test_an_address_has_no_query_and_no_number(page, said):
    page.route("**/*", lambda r: r.fulfill(body="x", content_type="text/html"))
    page.goto("https://bank.example/card/12345678/list?token=abc")
    assert said[0][1]["msg"] == "Open https://bank.example/card/•/list"


def test_axis_runs_in_patchright_and_is_told_too(said):
    from patchright import sync_api as patched

    assert patched.Locator.click.told and patched.Page.goto.told


def test_a_stop_during_a_step_is_never_lost(said):
    """The stop comes as an exception from a signal, at any line."""
    from pwfetch.protocol import Cancelled

    class Stops:
        def evaluate(self, *a, **kw):
            raise Cancelled("cancelled")

    with pytest.raises(Cancelled):
        steps._name(Stops(), "button")

    def send(*a, **kw):
        raise Cancelled("cancelled")

    steps._SAY = send
    with pytest.raises(Cancelled):
        steps._say("Click")


@pytest.mark.parametrize("library", ["playwright", "patchright"])
def test_the_missing_browser_of_each_library_is_fetched_with_that_library(monkeypatch, library):
    import importlib
    import types

    from pwfetch.banks import guard

    error = importlib.import_module(f"{library}.sync_api").Error
    ran, tries = [], []
    monkeypatch.setattr(guard.subprocess, "run", lambda cmd, **kw: ran.append(cmd) or types.SimpleNamespace(stdout="", returncode=0))

    def launch():
        tries.append(1)
        if len(tries) == 1:
            raise error("Executable doesn't exist at /x")
        return "browser"

    assert guard.launch_with_install(launch) == "browser"
    assert ran[0][2] == library
