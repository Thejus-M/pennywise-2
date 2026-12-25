import base64

import cv2
import numpy as np
from pwread import poster
from test_crop import call


def ticket(with_poster=True, bar=False, qr=True):
    img = np.full((1400, 700, 3), 40, np.uint8)
    cv2.rectangle(img, (50, 100), (650, 1300), (255, 255, 255), -1)
    rng = np.random.default_rng(4)
    if with_poster:
        p = cv2.resize(rng.integers(0, 255, (9, 6, 3), np.uint8), (160, 240), interpolation=cv2.INTER_CUBIC)
        if bar:
            p[210:] = (60, 40, 220)
            cv2.putText(p, "Watch", (40, 232), cv2.FONT_HERSHEY_SIMPLEX, 0.7, (255, 255, 255), 2)
        img[140:380, 90:250] = p
    for n in range(5):
        cv2.putText(img, "The Paper Lighthouse", (280, 180 + n * 40), cv2.FONT_HERSHEY_SIMPLEX, 0.8, (0, 0, 0), 2)
    if qr:
        img[600:900, 200:500] = cv2.resize(rng.integers(0, 2, (25, 25), np.uint8) * 255, (300, 300), interpolation=cv2.INTER_NEAREST)[..., None]
    cv2.rectangle(img, (100, 1150), (600, 1250), (60, 40, 220), -1)
    return img


def near(box, want, by=6):
    return box is not None and all(abs(a - b) <= by for a, b in zip(box, want))


def test_finds_the_poster_at_any_size():
    img = ticket()
    assert near(poster.find(img), (90, 140, 160, 240))
    small = cv2.imdecode(cv2.imencode(".jpg", cv2.resize(img, None, fx=0.6, fy=0.6), [1, 65])[1], 1)
    assert near(poster.find(small), (54, 84, 96, 144))


def test_the_button_under_the_picture_is_cut_off():
    assert near(poster.find(ticket(bar=True)), (90, 140, 160, 210))


def test_a_ticket_without_a_poster_has_none():
    assert poster.find(ticket(with_poster=False)) is None
    assert poster.cut(b"no photo") is None


def test_a_movie_needs_no_prodcrop():
    ok, jpg = cv2.imencode(".jpg", ticket())
    req = {"kind": "movie", "image_b64": base64.b64encode(jpg.tobytes()).decode(), "mime": "image/jpeg", "items": []}
    out, code = call({"PW_SANDBOXED": "1", "PRODCROP": ""}, req)
    assert code == 0 and out["items"] == []
    assert base64.b64decode(out["poster"]["png_b64"]).startswith(b"\x89PNG") and out["poster"]["crop"]["w"] > 100


def test_a_camera_photo_gives_a_small_picture():
    big = cv2.imencode(".jpg", cv2.resize(ticket(), None, fx=5, fy=5))[1].tobytes()
    got = poster.cut(big)
    assert got["crop"]["w"] > 700
    assert cv2.imdecode(np.frombuffer(got["png"], np.uint8), 1).shape[1] == 600
