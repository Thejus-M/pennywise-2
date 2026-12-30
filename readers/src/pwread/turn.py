"""`t: turn`: which way up a photo is, without a model. The app then shows it upright."""
import base64
import tempfile
from pathlib import Path

from . import normalize


def run(req: dict) -> int:
    data = base64.b64decode(req["image_b64"], validate=True)
    with tempfile.TemporaryDirectory(prefix="pwread-") as folder:
        path = Path(folder) / "photo.jpg"
        path.write_bytes(data)
        return normalize.choose_rotation(normalize._load_upright(path))[0]
