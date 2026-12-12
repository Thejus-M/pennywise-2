"""A cancel while the bank page is busy stops the fetch at once, and the
bank code's `finally` (the logout) still runs."""
import subprocess
import sys
import textwrap
import time

SCRIPT = textwrap.dedent("""
    import signal, sys, time
    from pwfetch.protocol import Cancelled, Channel
    def on_term(*_):
        raise Cancelled("cancelled")
    signal.signal(signal.SIGTERM, on_term)
    ch = Channel.open()
    try:
        try:
            ch.send("progress", msg="busy")
            time.sleep(30)          # a long Playwright wait: no read from stdin
        finally:
            ch.send("progress", msg="logged out")
    except Cancelled:
        ch.send("error", code="cancelled")
""")


def test_cancel_interrupts_a_busy_fetch_and_runs_the_logout():
    p = subprocess.Popen([sys.executable, "-c", SCRIPT], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    assert "busy" in p.stdout.readline()
    t0 = time.monotonic()
    p.stdin.write('{"t":"cancel"}\n')
    p.stdin.flush()
    out = p.stdout.read()
    p.wait(timeout=10)
    assert time.monotonic() - t0 < 5
    assert "logged out" in out and '"cancelled"' in out
