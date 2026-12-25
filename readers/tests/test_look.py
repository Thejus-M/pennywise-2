"""The small look: the same picture in another file is near, another picture is not."""
import base64
import io

from PIL import Image, ImageDraw

from pwread import look, signs


def pic(text: str, size=(720, 1280)) -> Image.Image:
    im = Image.new("RGB", size, "white")
    d = ImageDraw.Draw(im)
    for i, w in enumerate(text.split()):
        d.rectangle([40, 60 + i * 90, 40 + 40 * len(w), 110 + i * 90], fill="black")
    return im


def data(im: Image.Image, **kw) -> bytes:
    f = io.BytesIO()
    im.save(f, **kw)
    return f.getvalue()


def far(a: str, b: str) -> int:
    x, y = (bytes.fromhex(s.split(":")[1]) for s in (a, b))
    return max(abs(p - q) for p, q in zip(x, y))


def test_look():
    a = pic("Demo Mart rice milk total")
    first = look.look(data(a, format="PNG"))
    again = look.look(data(a.resize((540, 960)), format="JPEG", quality=70))
    other = look.look(data(pic("Other shop with nine words on its long paper"), format="PNG"))
    assert first.startswith("1778:") and len(first) == 5 + 768
    assert far(first, again) <= 24 < far(first, other)
    b64 = base64.b64encode(data(a, format="PNG")).decode()
    assert look.run({"photos": [b64, "bm8="]})["looks"] == [first, ""]


def test_signs_need_no_model():
    assert signs.detect("Cinepolis AUDI 3 2 seats show time") == ("movie", True)
