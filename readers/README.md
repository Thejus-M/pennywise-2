# pwread: the bill reader

Reads one photographed bill and prints its fields as one JSON line. Copied
from `receipt-ledger-stitcher` (the old Pennywise's reader, which stays
unchanged); only the entry point (`run.py`) is new, plus two edits: no
timing file is written, and the category list comes from the request.

Nothing leaves the machine: tesseract runs locally and the vision model is
called on `http://127.0.0.1:11434` (ollama, `gemma4:e2b`).

Protocol: one JSON line in on stdin,

    {"t": "read", "image_b64": "...", "name": "bill.jpg", "categories": [{"name": ..., "type": ..., "subcategories": [...]}]}

and JSON lines out: `{"t": "progress", "msg": ...}` while it works, then
`{"t": "bill", ...fields}` or `{"t": "error", "msg": ...}`. The photo is
written to a private temporary folder (in `XDG_RUNTIME_DIR` when set, which
is memory) and removed before the reader exits.
