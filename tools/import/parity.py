"""Check Pennywise's name/remark rules (crates/core/src/display.rs) against
the widget's own (txdb/keys.py) on every row of the widget database.
Prints counts and the old ids of rows that differ; never the text itself.
A remark of the widget that Pennywise leaves out (an app or the bank wrote it) is
counted apart: that is on purpose."""
import os, sqlite3, subprocess, sys

from common import WIDGET

sys.path.insert(0, WIDGET)
from txdb import keys  # noqa: E402

root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
conn = sqlite3.connect(f"file:{WIDGET}/data/transactions.db?mode=ro", uri=True)
rows = conn.execute("SELECT t.id, a.bank, t.merchant FROM transactions t JOIN accounts a ON a.id = t.account_id").fetchall()
want = []
for _id, bank, m in rows:
    parsed = keys.parsed_counterparty(bank, m)
    shown = keys.display_counterparty(bank, m)
    name = (parsed["name"] if parsed else None) or (shown["name"] if shown else None) or ""
    want.append((name, keys.note(bank, m)))
inp = "".join(f"{b}\t{m.replace(chr(10), ' ')}\n" for _, b, m in rows)
got = subprocess.run(["cargo", "run", "-q", "-p", "pennywise-core", "--example", "shown"], cwd=root,
                     input=inp, capture_output=True, text=True, check=True).stdout.splitlines()
bad = [(rows[i][0], f) for i, (w, g) in enumerate(zip(want, got))
       for f, ok in (("name", w[0] == g.split("\t")[0]), ("remark", g.split("\t", 1)[1] in (w[1], ""))) if not ok]
left = sum(bool(w[1]) and not g.split("\t", 1)[1] for w, g in zip(want, got))
print(f"{len(rows)} rows, {len(bad)} differences, {left} remarks left out as filler")
for i, f in bad[:30]:
    print(f"  {f}: {i}")
sys.exit(1 if bad else 0)
