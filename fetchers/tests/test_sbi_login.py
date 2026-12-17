"""SBI's login form, made up: after a wrong CAPTCHA it clears itself and moves
the cursor to the username a moment later, as the real page does."""
from __future__ import annotations

import base64

import pytest
from conftest import make_png

from pwfetch.banks import guard
from pwfetch.banks.sbi import config, login

URL = "https://yono.sbi.bank.in/login"


def _png(n: int) -> str:
    return "data:image/png;base64," + base64.b64encode(make_png(n)).decode()


HTML = """
<form onsubmit="return false">
  <mat-form-field>User <input aria-label="UserName" id="u"></mat-form-field>
  <mat-form-field>Password <input type="password" id="p"></mat-form-field>
  <app-captcha-input><img id="pic" src="%s"><button type="button" class="iconbtn" onclick="next()"><img alt="refresh" width=9 height=9></button></app-captcha-input>
  <input aria-label="enterCaptchaLabel" id="c">
  <button type="button" onclick="go()">Login</button>
</form>
<dialog class="dialogue-container"><p>Sorry! The captcha is wrong.</p><button onclick="shut()">EXIT</button></dialog>
<script>
const pics = %s; let at = 0; window.sent = []; window.late = %d; window.keep = true;
const $ = (i) => document.getElementById(i), box = document.querySelector("dialog");
function next() { at++; $("pic").src = pics[at]; }
function wipe() { for (const i of ["u","p","c"]) $(i).value = ""; $("u").focus(); }
function go() {
  sent.push([$("u").value, $("p").value, $("c").value]);
  if ($("c").value === "GOOD1") {
    document.body.innerHTML = '<dff-mpin-dialog><div class="otp-mpin-modal-container">' +
      '<dff-mpin><input class="input-value-otp"></dff-mpin>'.repeat(6) + '</div></dff-mpin-dialog>';
  } else box.setAttribute("open", "");
}
function shut() { box.removeAttribute("open"); setTimeout(next, 100); setTimeout(wipe, late); }
setInterval(() => { if (!keep) $("u") && ($("u").value = ""); }, 50);
</script>"""


@pytest.fixture
def sbi(page, tmp_path, monkeypatch):
    def start(answers, late=300):
        page.route(URL, lambda r: r.fulfill(status=200, content_type="text/html",
                                            body=HTML % (_png(0), [_png(i) for i in range(9)], late)))
        page.goto(URL)
        config.configure("user.one", "pass-word", tmp_path, lambda *a, **k: None)
        asked = []

        def ask(kind, prompt, digits, timeout):
            asked.append((kind, prompt, (tmp_path / "captcha_raw.png").read_bytes()))
            return answers.pop(0)
        monkeypatch.setattr(guard, "ASK", ask)
        return asked
    return start


def test_the_owner_types_the_picture_at_once(sbi, page, tmp_path):
    asked = sbi(["GOOD1"])
    login._enter_password_and_captcha(page)
    assert [(k, p) for k, p, _ in asked] == [("captcha", "Type the CAPTCHA from the picture.")]
    assert asked[0][2] == make_png(0)
    assert not (tmp_path / "captcha_raw.png").exists()


@pytest.mark.parametrize("late", [0, 300, 900])
def test_after_a_wrong_captcha_every_field_is_right_again(sbi, page, late):
    asked = sbi(["WRONG", "GOOD1"], late)
    sent = []
    page.on("console", lambda m: sent.append(m.text))
    page.evaluate("() => { const g = go; go = () => { console.log([$('u').value,$('p').value,$('c').value].join('|')); g(); } }")
    login._enter_password_and_captcha(page)
    assert sent == ["user.one|pass-word|WRONG", "user.one|pass-word|GOOD1"]
    assert "wrong" in asked[1][1] and asked[1][2] == make_png(1)


def test_a_new_picture_can_be_asked_for(sbi, page):
    asked = sbi(["refresh", "GOOD1"])
    login._enter_password_and_captcha(page)
    assert [a[2] for a in asked] == [make_png(0), make_png(1)]
    assert "new picture" in asked[1][1]


def test_nothing_is_sent_when_the_form_does_not_keep_the_text(sbi, page):
    sbi(["GOOD1"])
    page.evaluate("() => { keep = false }")
    with pytest.raises(guard.FetchError, match="nothing was sent"):
        login._enter_password_and_captcha(page)
    assert page.evaluate("() => sent") == []
