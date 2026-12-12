"""pwfetch.qr: each new login code is sent once, as the bank's own PNG,
with an expiry in RFC 3339 UTC."""
import base64

from conftest import make_png

from pwfetch import qr


def test_expiry_is_rfc3339_utc():
    assert qr.expires_at(30, now=0) == "1970-01-01T00:00:30Z"
    assert qr.expires_at(-5, now=0) == "1970-01-01T00:00:00Z"


def test_a_code_is_sent_once_and_a_new_one_again():
    sent = []
    s = qr.QrSender(lambda t, **f: sent.append((t, f)), ttl_s=60, clock=lambda: 0)
    one, two = make_png(1), make_png(2)
    assert s.show(one) and not s.show(one)
    assert s.show(two, ttl_s=30)
    assert [t for t, _ in sent] == ["qr", "qr"]
    assert base64.b64decode(sent[0][1]["png_b64"]) == one
    assert sent[0][1]["expires_at"] == "1970-01-01T00:01:00Z"
    assert sent[1][1]["expires_at"] == "1970-01-01T00:00:30Z"
    s.forget()
    assert s.show(two), "after forget the same code may be shown again"


def test_only_a_png_is_sent():
    sent = []
    s = qr.QrSender(lambda t, **f: sent.append(t), ttl_s=60)
    assert not s.show(b"")
    assert not s.show(b"<html>not an image</html>")
    assert not s.show(b"\x89PNG\r\n\x1a\n" + b"0" * (qr.MAX_PNG_BYTES + 1))
    assert sent == []


def test_data_url():
    png = make_png(3)
    assert qr.png_from_data_url("data:image/png;base64," + base64.b64encode(png).decode()) == png
    assert qr.png_from_data_url("https://bank.example/qr.png") == b""
    assert qr.png_from_data_url(None) == b""
