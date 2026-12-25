"""Axis popups: which overlays count as popups and which must stop the run.
The generic handling lives in guard.handle_popups."""
import re
from contextlib import suppress

from playwright.sync_api import Page

from ..guard import FetchError, PlaywrightError, StopRule, _try_close, handle_popups, mask_digits

# Angular Material dialogs/overlays and Bootstrap modals. The always-present
# side menu (.submenu-container, role=dialog aria-modal=false) and dropdown
# or calendar panels are not popups.
DIALOGS = (".cdk-overlay-container mat-dialog-container, .cdk-overlay-container [role=dialog], "
           ".cdk-overlay-container [role=alertdialog], [role=dialog][aria-modal=true], .modal.show")
NOT_POPUPS = ("app-cards-flyout, .submenu-container, .mat-select-panel, .mat-datepicker-content, .mat-menu-panel, .mat-tooltip, "
              "input.designotp")  # the OTP dialog holds the OTP boxes: never a popup to close

# Only while the login page is open. Inside, news and terms use the same words
# ("your login can be blocked if…"), and that is no lock. On the login page only a
# lock that is there counts: "will be blocked" is advice.
LOGIN_RULES = [
    StopRule(r"(account|user|login|access|customer id|(internet|net) ?banking)\b(?:(?!\b(?:will|can|may|might|could|would|gets?|from being)\b).){0,40}\b(locked|blocked|disabled|suspended)|"
             r"(maximum|too many) (number of )?(allowed |failed |invalid |wrong )*(login )?(attempts|tries)|attempts exceeded",
             "Axis said on its login page that this login is locked or blocked. Pennywise stopped and does not try again by itself. "
             "Log in once in the Axis app or on its website to check, then fetch again."),
    StopRule(r"(invalid|incorrect|wrong).{0,30}(customer id|password|login id|credentials)",
             "Axis rejected the customer ID or password. Stopped after one try so the account doesn't lock. Change the login in Pennywise, then fetch again."),
]
STOP_RULES = [
    StopRule(r"password.{0,40}(expired|must (be )?change|change your password to continue|reset your password)",
             "Axis requires a password change. Change it on the Axis website, then change the login in Pennywise.",
             soft=True),
    StopRule(r"session (has )?(expired|timed out)|you have been logged out|please log ?in again",
             "Axis ended the session. Fetch again.", exc=FetchError),
    StopRule(r"under maintenance|temporarily unavailable|service unavailable",
             "Axis NetBanking is temporarily unavailable. Try again later.", exc=FetchError),
]
# "Your session is about to expire": keep it alive. "Already logged in on
# another device": usually our own earlier run; continue here.
KEEPALIVE = r"^(continue|extend( session)?|stay( logged)? in|keep me logged in|login here|continue here)$"


# Boxes that ask for a consent (new terms, "I Agree & Accept" / "I Do Not agree").
# That answer is the user's: nothing is pressed, the box only leaves this page.
CONSENT = re.compile(r"\bI (do not |don'?t )?(agree|accept)\b", re.I)

# Offers and notices lie over the page in a box fixed to the window, some in a
# shadow root or a frame. None of their buttons is pressed ("Book FD"): the box is
# taken out of the page. Never the page itself, a menu, a dialog of the bank (those
# go through handle_popups), a loader (no words) or a box that asks for typing.
_COVER_JS = """(remove) => {
  const W = innerWidth, H = innerHeight;
  const page = 'app-root, router-outlet, nav, header, footer, main, [role=main], #navList1, .submenu-container, app-cards-flyout, .logoutButtonDesktop';
  const keep = page + ', .cdk-overlay-container, .modal, .mat-select-panel, .mat-datepicker-content, .mat-menu-panel, .mat-tooltip';
  const typed = 'input:not([type=hidden]):not([type=checkbox]):not([type=radio]):not([type=button]):not([type=submit]), textarea, select';
  const up = e => e.parentElement || (e.getRootNode() instanceof ShadowRoot ? e.getRootNode().host : null);
  const deep = (x, y) => { let e = document.elementFromPoint(x, y);
    while (e && e.shadowRoot) { const n = e.shadowRoot.elementFromPoint(x, y); if (!n || n === e) break; e = n; } return e; };
  // All of it: its own words, those in shadow roots, and whether it has a picture or a frame.
  const look = root => { let text = root.innerText || '', pic = false, asks = false;
    const go = r => { if (r.matches && r.matches('img, picture, video, iframe')) pic = true;
      if (r.matches && r.matches(typed)) asks = true;
      for (const e of r.children || []) go(e);
      if (r.shadowRoot) { text += ' ' + (r.shadowRoot.textContent || ''); go(r.shadowRoot); } };
    go(root); return { text: text.trim(), pic, asks }; };
  const spots = [[.5, .5, .12], [.5, .33, .12], [.5, .67, .12], [.08, .9, .03], [.92, .9, .03]];
  for (const [fx, fy, least] of spots) {
    let cover = null;
    for (let e = deep(W * fx, H * fy); e && e !== document.body; e = up(e)) {
      const s = getComputedStyle(e), r = e.getBoundingClientRect();
      if (s.position === 'fixed' && r.width * r.height >= W * H * least && (least > .1 || Number(s.zIndex) >= 100)) cover = e;
    }
    if (!cover) continue;
    // Out of the shadow root: its host goes, not only the box inside.
    while (cover.getRootNode() instanceof ShadowRoot) cover = cover.getRootNode().host;
    if (cover.closest(keep) || cover.querySelector(page)) continue;
    const { text, pic, asks } = look(cover);
    if (asks) continue;
    const r = cover.getBoundingClientRect();
    // The grey shade an offer leaves behind.
    const shade = remove === 'shade' && !text && !pic && !cover.children.length && r.width * r.height >= W * H * .9;
    if (!shade && ((text.length < 3 && !pic) || /^\\W*(loading|please wait|processing)/i.test(text))) continue;
    if (remove) { cover.remove(); document.body.style.overflow = ''; }
    return text.slice(0, 2000) || '(a picture)';
  }
  return null;
}"""


# The same consent box, however the page builds it: found by its two answers, not
# by its class. It goes up to where the page itself begins, with its grey shade.
_CONSENT_JS = """() => {
  const page = 'app-root, router-outlet, #navList1, .submenu-container, .logoutButtonDesktop, main, [role=main], .cdk-overlay-container, #custid, #pass, input.designotp';
  const up = e => e.parentElement || (e.getRootNode() instanceof ShadowRoot ? e.getRootNode().host : null);
  const said = [];
  const go = r => { for (const e of r.children || []) {
    if (/^I (do not |don'?t )?agree\\b/i.test((e.textContent || e.value || '').trim()) && (e.textContent || '').length < 40) said.push(e);
    go(e); if (e.shadowRoot) go(e.shadowRoot); } };
  go(document.body);
  const no = said.find(e => /^I (do not|don'?t)/i.test((e.textContent || '').trim()));
  const yes = said.find(e => /^I agree/i.test((e.textContent || '').trim()));
  if (!no || !yes || !no.getClientRects().length) return false;
  const words = p => (p.textContent || '').trim();
  // The nearest box that lies over the page and has the question too, not only the two answers. A box
  // that is a plain part of the page goes alone: the parts beside it stay.
  const over = p => { const s = getComputedStyle(p); return p.matches('dialog, [role=dialog], [role=alertdialog], .modal') ||
    s.position === 'fixed' || (s.position === 'absolute' && Number(s.zIndex) > 0); };
  const asks = p => (p.contains(yes) || p.getRootNode() !== yes.getRootNode()) && words(p).length > words(no).length + words(yes).length + 20;
  let box = no, lies = null, plain = null;
  for (let p = up(box); p && p !== document.body && p !== document.documentElement; p = up(p)) {
    if (p.matches(page) || p.querySelector(page)) break;
    box = p;
    if (!asks(p)) continue;
    plain ||= p;
    if (over(p)) { lies = p; break; }
  }
  if (lies || plain) {
    box = lies || plain;
    // With the empty layers round it.
    for (let p = up(box); p && p !== document.body && !p.matches(page) && !p.querySelector(page) && words(p) === words(box); p = up(p)) box = p;
  }
  while (box.getRootNode() instanceof ShadowRoot) box = box.getRootNode().host;
  if (!box.contains(yes) && !(box.shadowRoot && box.shadowRoot.contains(yes))) return false;
  box.remove();
  document.querySelectorAll('.cdk-overlay-backdrop, .modal-backdrop, .overlay-backdrop, .mat-dialog-backdrop').forEach(b => b.remove());
  document.body.classList.remove('modal-open'); document.documentElement.classList.remove('cdk-global-scrollblock');
  document.body.style.overflow = '';
  return true;
}"""


# From the start of the login until its end: a lock can be told on a page with no login fields.
logging_in = False


def at_login(page: Page) -> bool:
    """The login form or the code boxes are on the page. Once the bank's menu
    shows, the login is done, also while the code box is still closing."""
    try:
        menu = page.locator("#navList1")
        if menu.count() and menu.first.is_visible():
            return False
        return logging_in or page.locator("#custid, #pass, input.designotp").count() > 0
    except PlaywrightError:
        return True


def _covers(page: Page, rules) -> list[str]:
    notes: list[str] = []
    for _ in range(8):  # one can lie under another
        try:
            text = page.evaluate(_COVER_JS, "")
            if text:
                for rule in rules:
                    if not rule.soft and rule.pattern.search(text):
                        raise rule.exc(rule.message)
            if not page.evaluate(_COVER_JS, "shade" if notes else "yes"):
                break
        except PlaywrightError:
            break
        notes.append(mask_digits(" ".join((text or "shade").split())[:60]))
        print(f"popup handled (taken off the page): {notes[-1]}", flush=True)
    return notes


def _consents(page: Page, rules) -> list[str]:
    notes = []
    dialogs = page.locator(DIALOGS)
    for i in reversed(range(min(dialogs.count(), 10))):
        with suppress(PlaywrightError):
            d = dialogs.nth(i)
            if not d.is_visible() or d.locator("input.designotp").count():
                continue
            # A lock can be told in a box of any kind: that one is for handle_popups, which stops the fetch.
            said = d.inner_text()
            if any(r.pattern.search(said) for r in rules):
                continue
            if CONSENT.search(" ".join(d.locator("button, a, [role=button]").all_inner_texts())):
                _try_close(page, d, 4, None)  # 4: taken off the page, nothing pressed
                notes.append("a consent box")
                print("popup handled (taken off the page): a consent box; its question stays open for you", flush=True)
    return notes


def dismiss(page: Page) -> list[str]:
    rules = (LOGIN_RULES if at_login(page) else []) + STOP_RULES
    notes = []
    with suppress(PlaywrightError):
        # First: its safety advice ("account blocked") is no lock of this login.
        if page.evaluate(_CONSENT_JS):
            notes.append("a consent box")
            print("popup handled (taken off the page): a consent box; its question stays open for you", flush=True)
    notes += _covers(page, rules)
    with suppress(PlaywrightError):
        notes += _consents(page, rules)
    return notes + handle_popups(page, DIALOGS, rules, keepalive_re=KEEPALIVE, ignore_selector=NOT_POPUPS)


def click(page: Page, locator, timeout: int = 15000) -> None:
    """Click, also when an offer comes late and covers the button."""
    for left in (2, 1, 0):
        dismiss(page)
        try:
            locator.click(timeout=timeout if not left else min(timeout, 6000))
            return
        except PlaywrightError:
            if not left:
                raise


def wait_for(page: Page, locator, timeout: int = 30000) -> None:
    """Wait until it shows; a box that comes late goes in the meantime."""
    for left in range(max(1, timeout // 2000), 0, -1):
        try:
            locator.wait_for(state="visible", timeout=2000)
            return
        except PlaywrightError:
            if left == 1:
                raise
            dismiss(page)
