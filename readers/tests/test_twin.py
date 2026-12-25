"""The same picture in another file, and a picture that only looks alike. Made-up bills."""
import base64
import io

import pytest
from PIL import Image, ImageDraw, ImageFont

from pwread import twin


def bill(total="Rs 418.00", number="ORDER 100231", w=1080, h=2000, dark=False):
    back, ink = ("#111", "#eee") if dark else ("white", "#222")
    im = Image.new("RGB", (w, h), back)
    d = ImageDraw.Draw(im)
    f = ImageFont.load_default(28)
    for n, t in enumerate(["DEMO MART", number, "Rice 1 kg      120.00", "Soap      298.00", "Total  " + total] + [f"Line {i} of the text" for i in range(20)]):
        d.text((60, 80 + n * 74), t, fill=ink, font=f)
    d.rectangle((700, 300, 1000, 600), fill="#c33")
    return im


def file(im, kind="JPEG", **k):
    b = io.BytesIO()
    im.save(b, kind, **k)
    return b.getvalue()


def same(a, b):
    return twin.run({"a": [base64.b64encode(a).decode()], "b": base64.b64encode(b).decode()})["same"]


@pytest.mark.parametrize("dark", [False, True])
def test_a_photo_sent_again_is_the_same_picture(dark):
    im = bill(dark=dark)
    first = file(im, "PNG")
    assert same(first, file(im, quality=55))
    for w in (1280, 810, 720, 591):
        small = im.resize((w, round(im.height * w / im.width)))
        assert same(first, file(small, quality=60)), w
        assert same(file(small, quality=60), file(im, "WEBP", quality=70)), w


@pytest.mark.parametrize("dark", [False, True])
@pytest.mark.parametrize("other", [{"total": "Rs 413.00"}, {"number": "ORDER 100237"}, {"total": "Rs 478.00"}, {"number": "ORDER 100281"}])
def test_one_other_digit_is_another_bill(other, dark):
    assert not same(file(bill(dark=dark), quality=90), file(bill(dark=dark, **other), quality=90))


def page(number, w, h, size, ink):
    im = Image.new("RGB", (w, h), "white")
    d = ImageDraw.Draw(im)
    for n, t in enumerate(["DEMO NET", number, "Plan 100   418.00"] + [f"Line {i} of the text" for i in range(20)]):
        d.text((60, 60 + n * size * 2), t, fill=ink, font=ImageFont.load_default(size))
    return im


@pytest.mark.parametrize("paper", [(1920, 1080, 14, "#666"), (2480, 3508, 33, "black")])
def test_small_print_on_a_wide_page_counts(paper):
    a, b = page("ORDER 100231", *paper), page("ORDER 100237", *paper)
    assert not same(file(a, "PNG"), file(b, "PNG"))
    assert not same(file(a, "PNG"), file(b, quality=70))
    assert same(file(a, "PNG"), file(a, quality=60))
    small = [file(i.resize((paper[0] * 3 // 5, paper[1] * 3 // 5)), quality=70) for i in (a, b)]
    assert same(file(a, "PNG"), small[0]) == (paper[0] < paper[1])
    assert not same(file(a, "PNG"), small[1])


def test_a_tall_page_made_tiny_is_no_proof():
    a, b = bill(h=8000), bill(number="ORDER 100237", h=8000)
    tiny = file(b.resize((216, 1600)), quality=80)
    assert not same(file(a, "PNG"), tiny)


def test_a_lying_camera_photo_from_a_chat_app_is_the_same():
    im = bill(w=4032, h=3024)
    assert same(file(im), file(im.resize((1600, 1200)), quality=75))


def test_another_shape_is_another_picture():
    im = bill()
    assert not same(file(im), file(im.crop((0, 0, 1080, 1700))))
    assert not same(file(im), file(im.rotate(180)))


def test_any_photo_of_the_bill_counts():
    a, b = file(bill(number="ORDER 200000")), file(bill())
    e = lambda x: base64.b64encode(x).decode()  # noqa: E731
    assert twin.run({"a": [e(a), e(b)], "b": e(file(bill(), quality=60))}) == {"same": True}


@pytest.mark.parametrize("small", [590, 480, 400, 365])
def test_a_small_copy_of_a_wide_page_is_no_proof(small):
    page = lambda number: bill(number=number).resize((2480, 4593))  # noqa: E731
    other = page("ORDER 100237")
    assert not same(file(page("ORDER 100231")), file(other.resize((small, round(4593 * small / 2480))), quality=75))
