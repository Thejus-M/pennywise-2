# Owner requests and bug list

Kept up to date while Pennywise 2.0 is built. Build order is in
[FEATURES.md](FEATURES.md) Part 3; this file lists what the owner asked for
in conversation and the bugs found on the way.

## Requests

| # | Request | State |
|---|---|---|
| R1 | Redesign the whole web app, phone first, new logo (Khata Night) | Done |
| R2 | Build the rest of the old Pennywise features, one by one | Steps 2, 4–11, 14–20 done; 1, 12, 13, 21 left |
| R3 | A separate agent for the other banks: HDFC and ICICI by QR only, Axis and INDmoney as they are | Done (merged) |
| R4 | Show categories and subcategories with icons | Done |
| R5 | Bill reading (photos, local reading, link to payments) | Done |
| R6 | Auto linking (transfers, refunds, payees, bills) | Transfers, refunds, payees done; bills in R5 |
| R7 | Never change the old Pennywise or finance-fetchers; copy from them only | Rule, in force |
| R8 | Say clearly when a screen or result shows demo data | Rule, in force |
| R9 | All categories from the widget, with their subcategories (Food Out: Breakfast, Brunch, Lunch, Dinner, Delivery, Sweets; Subscriptions: Claude Pro; Friend Settlement; Flatmates; ...) | Done: built-in list v2 adds Breakfast, Brunch, Lunch, Dinner, AI tools, Dating apps, US stocks, Friend settlement and Flatmates (Bills share, Groceries share, Settle up); existing vaults get them at the next unlock. "Claude Pro" itself: add it under Subscriptions with + Add (R10) |
| R10 | A + to add your own categories and subcategories, with a larger set of icons to pick from | Done: Settings → Categories: "+ New category" (spending or money in), "+ Add" under each category, the pencil to rename or change the icon, 129 icons to pick from, "Hide this category"; all undoable |
| R11 | Unlock feels slow: show that work is happening (the logo animated while it unlocks, a vibration when it is done) | Done: login and unlock show the logo drawing itself with the balloon floating; a success vibration when it opens, a warning one when the password is wrong |
| R12 | Find why unlock is slow and make it faster where it is safe | Found: a normal unlock is about 1.5 s (the deliberate Argon2 check). The 18–22 s unlocks were the first unlock after a server update: it backs up the whole vault to the external drive before it migrates. Two unlocks at once failed with an error; now they wait for each other. Each unlock now logs open/seed/check times (no data) to confirm on the next update |
| R14 | Login page: a "Try the demo" button that fills in demo login details and opens a demo vault full of made-up data, so every screen can be seen and tested. Server setting to turn it on; the demo vault is separate from real vaults and is reset on each start || Done: `PW_DEMO=1` turns it on. User `demo.pennywise` (not admin), rebuilt with 3 months of made-up data at each start. It cannot add banks, fetch, upload bills or change its password/2FA. A real user with that name is never touched |
| R13 | A show/edit screen for recurring payments | Done (step 14): Settings → Recurring payments |
| R15 | SBI security questions (the 10 SBI asks), answers saved encrypted | Done |
| R16 | Hide INDmoney from the add-bank list for now | Done |
| R17 | Each bank with its own logo in the bank list | Done |
| R18 | Transfers auto-categorised like the widget (UPI ref, card bill, own name) | Done |
| R19 | Fetch panel on the left (laptop) / bottom (phone); minimise and keep working | Done |
| R20 | HDFC and ICICI QR in the widget's styled look | Done |
| R21 | Admin can clear a user's data and keep the login | Done |
| R22 | Passcode in place of the password on a trusted device | Done (6 digits, 5 tries) |
| R23 | Passkeys and the fingerprint reader | Done as an unlock: the phone's finger, face or screen lock opens the vault of a session that is logged in (WebAuthn PRF). It never logs in |
| R24 | See the bank's page live while a fetch runs (laptop and phone) | Done |
| R25 | First fetch reads the whole history; later fetches only from the last saved day | Done: HDFC cards (past statements), HDFC savings (financial years), SBI savings (all pages), SBI card (View more, 180-day ranges back to the calendar's oldest bright day); "Read all history again" button |
| R26 | Cancel always logs out of the bank, for every bank | Done (cancel stops at once; logout step shown) |
| R27 | OTP auto-filled from the clipboard | Done (PC clipboard on the server; browser clipboard on HTTPS/localhost) |
| R28 | Always show the CAPTCHA when it cannot be read | Done (SBI) |
| R29 | Enrich API: add bills, extracted content, categories, names, notes to existing payments; never add a payment | Done (`/api/v1/enrich/match`, `/api/v1/enrich/command`) |
| R30 | One import script per bank (SBI, HDFC, Axis, ICICI) carrying everything from the widget; old data wins over guesses; a missing payment is an error, nothing applied | Scripts done (`tools/import`); the owner runs SBI and HDFC into the admin vault |
| R31 | Widget's name and note extractor in the list and the filter | Done: list and payment sheet show the widget's name and remark; search finds both |
| R32 | Transfer row like the widget (from → to account chips, kind, certainty dots) and every other widget detail missing in 2.0 | Done: transfer row; bill item photos, item categories and fees in the bill view. Widget features still missing in 2.0: item price history (goods), envelopes, trips with members and budgets, split paid-back state on import |
| R33 | Item price history (widget goods) | Done: Settings › Items and prices |
| R34 | Trips (dates, place, budget, take a payment out, categories that never join) | Done: Settings › Trips; Home shows trip spending apart |
| R35 | Envelopes: monthly budget per group (fixed, living, lifestyle, goals) | Done: Settings › Envelopes; move money, copy last month |
| R36 | Import split paid-back state, envelopes and trips from the widget | Done: bank scripts settle shares and add trip payments; plan.py for envelopes and trips |
| R37 | Write a note on a payment | Done: note box in the payment sheet |
| R38 | Split names from all non-card payments, and new names | Done: suggestions filter as you type |
| R39 | Card shows network logo, bank, card name, last 4 | Done |
| R40 | Bills link to their payment by themselves | Done: each bank import links waiting bills; receipt mark with count on the row |
| R41 | A log of every fetch (Fetch all too): steps with times, and per account what was read, new, already saved or held | Done: the last 10 fetches of each bank are kept in the vault (`blobs.db`, `fetch_log`, a ring of 10); no login or OTP. Pictures of the pages after the login are kept with them (`fetch_photo`). Settings → Fetch records: not in the settings list, found by search or from "Privacy and about". `GET /api/v1/banks/{id}/log` and `/log/{seq}/photos/{n}` |
| R42 | A tag on petrol: which vehicle (car, bike), basic details and a picture from the internet for reference | Done: `vehicle`, `txn_vehicle` (migration 34), page Vehicles, a one-tap question on petrol payments, "Find a picture" (Wikipedia, only on the button). Km and cost compare fills of the same vehicle only |

## Bugs

| # | Bug | State |
|---|---|---|
| B1 | Subcategory chips showed the parent's icon | Fixed |
| B2 | Missing space in "income.Only" | Fixed |
| B3 | Segment buttons were disabled and invisible | Fixed |
| B4 | A confirmed transfer's sheet said "Pick a category" | Fixed |
| B5 | "AMAZON PAY" lost its name ("PAY" was a noise word) | Fixed |
| B6 | Refund words ("REFUND") became part of a payee name ("Myntra Refund") | Fixed |
| B7 | Two payments of the same amount alone were linked as a transfer | Fixed (amount alone is only a suggestion) |
| B8 | A card name alone was taken as a sure card bill payment | Fixed |
| B9 | The live server's PID file held the shell's PID, not the server's | Fixed |
| B10 | Stopping the server hangs while a browser keeps the live-update stream open | Fixed (stops in a few ms; checked 2026-12-26) |
| B11 | "Your vault is locked" kept coming: live restarts during use and during a fetch | Fixed: restarts wait for a running fetch; the feed opens the unlock sheet; plain text in place of the raw error |
| B12 | HDFC savings history stopped near the end of November | Fixed (statement page, financial years) |
| B13 | HDFC custom dates typed in the wrong form (DD-MM-YYYY wanted) and appended to old text | Fixed |
| B14 | SBI card read only the current statement | Fixed (View more, Last 180 days, calendar's oldest bright day) |
| B15 | An empty SBI card page made the server refuse the whole save (savings lost too) | Fixed (the card is skipped with a note) |
| B16 | Fetch warnings were hidden in the folded steps | Fixed (shown after the result) |
| B17 | SBI CAPTCHA image did not load and was never shown to the user | Fixed |
| B18 | Cancel did not stop a busy fetcher or log out | Fixed |
| B19 | The live view did not show on the laptop when minimised | Fixed (thumbnail in the mini card) |
| B20 | The probe's clicks on SBI's page broke the card step | Fixed (probe off by default) |
