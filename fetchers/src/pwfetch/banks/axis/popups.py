"""Axis popups: which overlays count as popups and which must stop the run.
The generic handling lives in guard.handle_popups."""
from playwright.sync_api import Page

from ..guard import FetchError, StopRule, handle_popups

# Angular Material dialogs/overlays and Bootstrap modals. The always-present
# side menu (.submenu-container, role=dialog aria-modal=false) and dropdown
# or calendar panels are not popups.
DIALOGS = (".cdk-overlay-container mat-dialog-container, .cdk-overlay-container [role=dialog], "
           ".cdk-overlay-container [role=alertdialog], [role=dialog][aria-modal=true], .modal.show")
NOT_POPUPS = ("app-cards-flyout, .submenu-container, .mat-select-panel, .mat-datepicker-content, .mat-menu-panel, .mat-tooltip, "
              "input.designotp")  # the OTP dialog holds the OTP boxes: never a popup to close

STOP_RULES = [
    StopRule(r"(account|user|login|customer id)\b.{0,40}\b(is )?(locked|blocked|disabled|suspended)|"
             r"(maximum|too many) (invalid |wrong )?(attempts|tries)|attempts exceeded",
             "Axis has locked login after too many attempts. Unlock it with Axis, then fetch again."),
    StopRule(r"(invalid|incorrect|wrong).{0,30}(customer id|password|login id|credentials)",
             "Axis rejected the customer ID or password. Stopped after one try so the account doesn't lock. Change the login in Pennywise, then fetch again."),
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


def dismiss(page: Page) -> list[str]:
    return handle_popups(page, DIALOGS, STOP_RULES, keepalive_re=KEEPALIVE, ignore_selector=NOT_POPUPS)
