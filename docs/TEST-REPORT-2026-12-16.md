# Test report — 2026-12-16 (branch ui/pennywise-1)

Tested on the live server (http://192.168.29.144:8640), build 0f0e4ff.
Accounts used: the demo account (UI, in Chrome) and a test account `claude-test`
(API and bill upload with curl). No real vault and no real bank fetch were used.

## Works

| Feature | Page | How tested |
|---|---|---|
| Demo login | Login | Chrome |
| Home: KPI, spending, bills, recent, accounts, categories, top payees | Home | Chrome |
| Insights page | /insights | Chrome |
| Transactions list, open a row, details panel | /transactions | Chrome |
| Edit a payment: note saved (checked in `views/txns`) | Row panel | Chrome + API |
| Split with friends: add person, save, "paid back" + Undo | /split/[id], row panel | Chrome |
| Put a payment in a trip | Row panel | Chrome |
| Card bill: Mark paid / Mark unpaid | /bills | Chrome |
| Plan a trip ("Next week"), trip page opens | /trips | Chrome |
| Receipts list, receipt viewer, bill slip with items and GST | /receipts | Chrome |
| Bill photo upload: JPEG, PNG, 6.5 MB JPEG → 200 | API (claude-test) | curl |
| Bill read by the local model (pwread + gemma4:e2b) finishes | API (claude-test) | curl, ~4 min per photo |
| Demo refuses uploads and bank logins with a clear message | API (demo) | curl |
| Every `GET /api/v1/views/*` returns 200 with its required `month`/`today` | API | curl |
| `auth/session`, `jobs/current`, `calendar` | API | curl |

## Does not work or is wrong

| # | Problem | Where | Seen |
|---|---|---|---|
| 1 | A UPI id is shown as the payee name ("9876543210@ybl"). The rule says never show the UPI id. | Home Recent, Transactions | Chrome |
| 2 | One Uber row shows the whole bank narration as its name ("UPI- TRANSFER TO 40123456789 UPI/DR/…/Uber/…") | Home Recent (01-Dec) | Chrome |
| 3 | After saving a split, the name changes from "Amazon Pay India" to "AMAZON PAY INDIA" | Transactions | Chrome |
| 4 | After saving a split, the payment goes back to "to review" (count 13 → 14) | Transactions | Chrome |
| 5 | After an edit, the transactions list renders only the first ~6 rows; the rest of the list is blank | /transactions | Chrome (twice) |
| 6 | "Waiting for a refund" is set (↩ mark on the row), but the panel asks "Got money back for this?" again | Row panel | Chrome |
| 7 | Recurring "Claude Pro" shows "Not paid · not seen in bank", but a ₹1,950 Claude payment exists | /bills Recurring | Chrome |
| 8 | Settings → Banks still shows the old app's text (".env file", "folder not found"); Pennywise 2 cannot set up a bank here (`NotYet`, bridge.ts:357) | /settings | Chrome |
| 9 | "Fetch all" says "No bank is set up yet. Open Settings → Banks", but Settings cannot set one up | /accounts | Chrome |
| 10 | HDFC and ICICI are tagged "OTP"; they log in by QR | /accounts | Chrome |
| 11 | The "90 days" column is empty ("–") for every account | /accounts | Chrome |
| 12 | Settings → About shows no version number | /settings | Chrome |
| 13 | Demo data: the Crossword Bookstore bill shows a Third Wave Coffee photo | /receipts (demo only) | Chrome |
| 14 | A photo with no camera date gets the warning "no date: the photo file carries no date or time" (the "modified" time is dropped on purpose) | Bill read | API |

## Known not built (code throws NotYet or has no screen)

- Bank setup, logins and install in Settings (bridge.ts:357)
- Waiting-photos inbox: "Read all" and "Remove" are faked (bridge.ts:358-360)
- Refund with no purchase (writes.ts:240)
- Typing a bill as lines (writes.ts:305)
- Transfer restore and refund mode (writes.ts:327; buttons only appear with Cashew on)
- Cashew sync and developer mode (by decision)
- No screens for: plan/envelopes, wealth, goals, held lines, AI guess review, categories editor, history/undo, recurring add/edit, card statement entry, device passcode

## Not tested in this pass

- The security screens on a real account: password change, two-step codes, admin.
  The demo refuses login changes, and the browser rule does not allow typing a password on a non-local host.
- QR bank login, OTP entry, the real SBI fetch.
- Phone layout and gestures.

## Fixes after this report (same day)

Checked again on the live server, demo account, in Chrome.

| # | Fix | Commit |
|---|---|---|
| 1 | A UPI id is never a name: no payee is made from it; the row shows "UPI payment" | 46df092 |
| 2 | Demo card rows print the shop's name ("UBER"), not an SBI UPI line | 46df092 |
| 3 | Split payments keep their payee (views read the first line, not line 0) | 46df092 |
| 4 | A friend's share (flow `lent`) no longer makes a payment "to review" | 46df092 |
| 5 | The detail panel scrolls inside itself; the list keeps its full height | 1433ed2 |
| 6 | "Waiting for a refund" shows in the panel (`refundState` is `pending`) | 1433ed2 |
| 7 | Demo recurring series follow their payee, so their payments are seen | 1433ed2 |
| 8, 9 | Settings → Banks: add a bank, save the login and SBI security answers, test fetch, remove | 5fb30ac |
| 10 | Not changed (owner's choice) | – |
| 11 | Each payment gets a running balance worked out back from today's balance; the 90-day line shows | 5fb30ac |
| 12 | About shows "pennywise 2 · v0.1.0" (version from `/auth/session`) | 5fb30ac |
| 13 | Every demo bill has its own made-up photo | 46df092 |
