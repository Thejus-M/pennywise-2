"""Start the Axis fetch on your Pennywise server and follow it to its end.
Used by scripts/axis-all.py (whole history) and scripts/axis-update.py (new
payments only), then read the credit card (axis_card.py). Passwords and codes are asked for here and never saved."""
from __future__ import annotations

import argparse
import getpass
import time

import axis_card
from common import Api

END = ("done", "failed", "cancelled")


def pick_bank(banks: list[dict]) -> dict:
    axis = [b for b in banks if b.get("bank") == "axis"]
    if not axis:
        raise SystemExit("Axis is not set up. Add it in Pennywise: Settings, Banks.")
    if not axis[0].get("has_login"):
        raise SystemExit("The Axis login is not saved. Add it in Pennywise: Settings, Banks.")
    return axis[0]


def ask(job: dict) -> str:
    need = job.get("need") or {}
    if job["status"] == "need_otp":
        return getpass.getpass(f"{need.get('hint') or 'OTP'} (hidden): ")
    return getpass.getpass(f"{need.get('prompt') or 'Axis asks a question'} (hidden): ")


def follow(api: Api, ask=ask, pause: float = 1.5) -> dict:
    """Show the progress, answer what Axis asks, return the finished job."""
    shown, answered = "", 0
    while True:
        job = api.call("GET", "/api/v1/jobs/current").get("job")
        if not job:
            raise SystemExit("The fetch stopped. Look at Pennywise, then try again.")
        last = (job.get("progress") or [""])[-1]
        if last != shown:
            print(" ", last, flush=True)
            shown = last
        if job["status"] in END:
            return job
        if job["status"] in ("need_otp", "need_input") and job.get("asks", 0) != answered:
            value = ask(job).strip()
            # Answered on the phone or the website meanwhile: nothing to send.
            now = api.call("GET", "/api/v1/jobs/current").get("job") or {}
            if now.get("asks") == job.get("asks") and now.get("status") == job["status"] and value:
                api.call("POST", "/api/v1/jobs/current/answer", {"value": value})
            if value:
                answered = job.get("asks", 0)
            continue
        time.sleep(pause)


def get_bank(api: Api) -> dict:
    return pick_bank(api.call("GET", "/api/v1/views/banks").get("banks") or [])


def main(full: bool) -> None:
    p = argparse.ArgumentParser(description="Fetch Axis: " + ("every payment Axis keeps." if full else "only what is new."))
    p.add_argument("--url", default="http://127.0.0.1:8640", help="your Pennywise server")
    p.add_argument("--user", required=True, help="your Pennywise user name")
    p.add_argument("--card", choices=("ask", "yes", "no", "only"), default="ask",
                   help="read the credit card too (you scroll its page); only: skip the savings account")
    p.add_argument("--past", action="store_true", help="the card's past statements too")
    p.add_argument("--keep", action="store_true", help="keep the card pictures after the save")
    a = p.parse_args()
    api = Api(a.url)
    api.login(a.user)
    if a.card != "only":
        savings(api, full)
    if a.card == "ask":
        a.card = "yes" if input("Read the credit card too? You scroll its page in your browser. (yes/no) "
                                ).strip().lower() in ("y", "yes") else "no"
    if a.card != "no":
        axis_card.read_card(api, get_bank(api), full, keep=a.keep, past=a.past)


def savings(api: Api, full: bool) -> None:
    bank = get_bank(api)
    api.call("POST", f"/api/v1/banks/{bank['id']}/fetch" + ("?full=true" if full else ""), {})
    try:
        job = follow(api)
    except KeyboardInterrupt:
        api.call("POST", "/api/v1/jobs/current/cancel", {})
        raise SystemExit("\nCancelled.") from None
    for w in job.get("warnings") or []:
        print("Note:", w)
    if job["status"] != "done":
        raise SystemExit(f"Axis fetch {job['status']}: {job.get('error') or 'no reason given'}")
    r = job.get("result") or {}
    print(f"Done: {r.get('added', 0)} new, {r.get('matched', 0)} already saved, {r.get('held', 0)} to check in Pennywise.")
