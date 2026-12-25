# Pennywise 2.0 — features and build order

This is the single feature list for Pennywise 2.0 (rewritten 2026-12-10).

- **Part 1** lists every feature the old Pennywise (`Projects/penniwise`, the
  `home.transactions` widget, txdb and the fetchers) already has, with its
  state in 2.0.
- **Part 2** lists the requirements the owner set for 2.0.
- **Part 3** is the order to build the rest in.

Sources: `penniwise/FEATURES.md`, `penniwise/research/FEATURES-DONE.md`,
`penniwise/ROADMAP.md`, and the owner's decisions. Phases and architecture are in
[PLAN.md](PLAN.md); insight details in [INSIGHTS.md](INSIGHTS.md).

2.0 status: **Done** · **Part** · **Missing** · **Dropped** (the owner chose
against it) · **Later** · **Next**.

## Owner decisions that shape the list

- Payments come **only from the bank**. No manual payments and no editing of a
  payment; the category and the review mark can change, with undo.
- A fetch runs only when the user presses Fetch. Bank logins are stored
  encrypted in the user's vault, with a browser profile per bank login.
- SBI first. **Other banks are on hold** until the rest is done.
- The whole UI and the logo are redesigned from scratch: phone first, touch
  gestures, vibration and visual feedback.

## Part 1 — Features the old Pennywise already has

### 1.1 Bank fetch
| Old feature | 2.0 |
|---|---|
| Fetch per bank: HDFC, Axis, SBI, ICICI, INDmoney; "Fetch all" chain | Part: SBI only |
| Bank chips with balance / "₹X due"; only one fetch at a time | Done: all banks fetch together; logins one after another, one panel shows them all |
| Live fetch status line, red on error, Cancel (kills the process group) | Done |
| OTP entry: 6 boxes, paste fills all, auto-send, Android SMS autofill (`one-time-code`) | Part: one box; no 6-box input |
| QR login (HDFC, ICICI), QR redrawn live, "open on PC to scan" note on the phone | Missing (protocol has `qr`) |
| CAPTCHA OCR (SBI) | Done (vendored) |
| After a fetch: result notification, receipt auto-link | Part: result in the sheet only |
| SMS OTP auto-fill from the clipboard (`sms-otp-clip`) | Done: the server's own PC, admin only, a box for each bank in Settings (default on); `PW_OTP_CLIPBOARD=0` turns it off |

### 1.2 Credit cards and bills
| Old feature | 2.0 |
|---|---|
| BILLS section: "to pay ₹X", "building ₹Y" this cycle | Done (Settings → Card bills) |
| Bill row: bill amount, spend so far, state pill (NOT PAID, OVERDUE, BILL SENT, BILL PAID, IN CREDIT), worked out from the numbers, not the bank's text | Done: paid, part paid, not paid, overdue, in credit |
| Due text "due 02-Dec (5d)", min due, closes, paid on | Done |
| Expanded bill: last bill, paid, left to pay, minimum, next close, outstanding, unsettled, limit/available/used | Partly: last bill, paid, left, minimum, next close |
| Mark as paid / unpaid (manual override) | Done |
| Part-paid and overdue bills ("₹X of ₹Y paid") | Done |
| Credit-limit bar, per-card colour, utilisation colour, shared limit pools (HDFC 2 cards) | Missing |
| Bill-due reminder (red `!`, push once per card per day) | Missing |
| Calendar feed (.ics) of due dates | Done as a download (Recurring → Add to my calendar): recurring series as repeating events, unpaid card bills, reminder a day before. No subscribe URL (it would need a secret link without login) |
| Card brand mark (Mastercard / RuPay) | Missing |

### 1.3 Transactions list
| Old feature | 2.0 |
|---|---|
| Day groups with sticky header, weekday, day net total (transfers excluded) | Part |
| Virtual list (smooth with thousands of rows), scroll kept on reload | Done (content-visibility; auto-paging) |
| Skeleton loading, no flicker on reload | Part |
| Row: category ring + sub badge, direction colour, display name (UPI name, not the UPI id) | Part |
| Marks on a row: bill, note, refund, duplicate ("dup?"), locked | Part (step 6): refund, copy, transfer marks |
| Swipe left on the phone for actions; long press starts selection | Part (swipe exists) |
| Selection mode, select all of the filtered rows | Done (long press; select all) |
| Details: full date, account, counterparty, note, UPI remark, category **with its source** (rule / taught / bill / this txn), raw statement text, UPI reference | Part (step 8): payee and category source shown; no UPI ref |
| Peek cards for the note and the bill slip | Missing |
| Edit panel: rename, category, note, bill lines, link a bill | Dropped: rename and note (payments are read-only). Category: Done |
| Remembered names; merge two payees | Done (step 8): Payees screen, rename, merge |
| Optimistic save with rollback and Retry toast; ordered write queue | Part |

### 1.4 Search and filters
| Old feature | 2.0 |
|---|---|
| Search on name, raw text, amount in any form (3,200 / 3200.00), category, note, UPI remark, bill items | Part (no amount forms, no bill items) |
| Filter chips with count, "X of Y rows", Clear all | Part |
| Accounts (multi-select), In/Out, Transfers, Pending, Has bill, Needs refund link | Part |
| Amount min/max with `k`, `l`, `lakh`, `cr` (1.5l = 1,50,000) | Done |
| Month stepper, 30d, This month, This FY, period calendar | Part |
| Filter saved per device; filters in the URL | Part |
| A filter never splits a transfer | Done |

### 1.5 Money logic
| Old feature | 2.0 |
|---|---|
| Category rules: bank defaults, taught per payee, from the note, from the bill, per txn | Part (step 8): this txn, taught per payee, built-in list (`rules/payees/IN.toml`); note and bill rules later |
| Transfer detection between own accounts (UPI ref, amount, time); one transfer card; 3 certainty dots; never income or spending | Done (step 5): amount and day pairs; UPI ref not used yet |
| Transfers with a bank fee: only the fee counts | Done (step 5) |
| UPI Lite top-ups as transfers | Done (step 5) |
| Refunds: link a credit to its purchase, full / partial / pending; refunds are neither income nor spending, only the unrefunded part counts | Done (step 6): suggestions only until payee keys (step 8); manual pick of a purchase not built yet |
| Card bill payment is not spending | Done (step 5) |
| Duplicate flags (same account, amount, text, ≤ 2 days, same balance): Remove / Not a duplicate | Done (step 6): Hide this copy (void, never deleted) / Not a copy |
| Reconcile and lock an account up to the last day balances check out | Done (Accounts → Check against the bank) |
| Red freshness dot when running balances do not add up; "bank is stale after" setting | Done (step 4) |
| Money as integer paise; Indian grouping ₹1,00,000; no "-₹0"; local IST day; midnight rollover | Done |

### 1.6 Insights and home
| Old feature | 2.0 |
|---|---|
| Month summary: spent, income, "excl. ₹X transfers" | Part |
| KPI strip with a Month / FY switch | Part (FY setting only) |
| Spending chart with a "usual pace" line (median of 3 months) | Done |
| Money-in dots, week totals | Partly |
| Categories card, "Changed" tab (spending against usual, ranked) | Done |
| Top payees; top sources of money in | Done |
| Accounts card: last 3 rows per account; 90-day running balance line; own bank order | Part |
| Review run: go through the rows that need a category one by one (R key, Skip, Stop) | Done (step 8): /review with big buttons, Skip, Stop, swipe, teach a payee rule |

### 1.7 Recurring and receipts
| Old feature | 2.0 |
|---|---|
| Recurring drawer: active series, ₹/month, next date, "NOT SEEN in bank", ended | Done (step 14): /recurring, suggestions from bank lines, Home "Coming up" |
| Receipts: import photos, OCR reader (local Ollama), states (to link, check, filed, cash, ignored) | Done (local reader, states) |
| Bill viewer: zoom 24x, pinch, rotate, swipe between bills, minimap | Done: one window for laptop and phone, arrow keys, either side folds, shrinks to a corner card on a laptop |
| Receipts list: search by shop, item or person; filters To link, Owed to me, No category, All; peek at the bill and the photo | Done |
| Edit bill fields: shop, platform, order id, items with GST, charges, discount, CGST/SGST/IGST | Done: tap a value to change it in place; saved at once, with Undo |
| Other photos: UPI screen, salary slip, train ticket, movie ticket, petrol dashboard | Done: the reader finds the kind (words in the text first, then one short question to the model), and the chip in the bill window changes it. Each kind has its own fields (`details.upi/salary/ticket/trip`), layout and rule to find its payment (`crates/core/src/bill_kind.rs`): the UPI id in the bank text, the exact net pay as money in, a ticket paid up to 120 days before, the petrol payment of that day nearest in time. A pick that is not sure is only suggested. A UPI screen and a petrol photo leave room for the shop's own bill. A petrol pump's slip is a shop bill with `details.fuel` (pump, nozzle); it is read from its words with no model when litres × price reach the total. A dashboard's display is cut out and read at two sizes; only what both say is kept, and the camera's clock fills the time. The slip and the dashboard of one payment show each other's figures and the km for each litre since the fill before. PAN, UAN, account and employee numbers are never read into fields |
| Link a bill to a payment (suggested matches), auto-link after a fetch; drop a photo on a row | Done |
| AI category with a reason, from the local Ollama (gemma), checked against the real category list | Done: runs by itself after a fetch or a note, on payments with no category and on payments with a note; "Ask AI" on a payment, on a selection and on the no-category filter; a card says when answers wait; "AI suggested" filter with the reason, Approve, Reject and Approve all, all with Undo; a rejected category is not given again |
| Product photos on bill lines | Done (cut from the photo; "Cut product photos again" in the ⋯ menu) |
| Join several screenshots of one order into one bill | Done: "Same order?" at the top of Receipts, "Join with another bill" and "Add another screenshot" in the ⋯ menu; the photo side pages through them; a photo can be separated again and hand edits stay |
| "Received?" for an online order | Done per order, not per item: orders are guessed (last 30 days), "Received it?" shows from the due day on the bill, the payment and Home; Yes, Not yet (2 days), Change date, Not an order; "Arriving" filter |
| Read new phone photos by itself (watch the synced folder) | Later: needs the server |

### 1.8 App, security, devices
| Old feature | 2.0 |
|---|---|
| Login with limits (5 tries, doubling wait) | Done (stronger) |
| Phone tab bar: Home, Insights, Transactions, Bills, More | Part (Home, Payments, Banks, Accounts, More) |
| Dark / light theme | Part |
| Hide amounts (H key, eye button) | Done: Settings → Hide amounts, H key; every amount shows ₹••• (charts keep their shape) |
| Push notifications (fetch result, bill due, sync failed) | Missing |
| PWA install, deep links; the last data and bill photos open with no server, encrypted per user (`web/src/lib/device.ts`) | Done, except the share target for receipt photos |
| Keyboard map, `?` help, Esc order, command palette | Part |
| Export the filtered list as CSV | Done (Payments → More filters) |
| "What leaves this PC" privacy page | Missing |
| Accessibility | Part |

### 1.9 Owner-only (developer mode)
| Old feature | 2.0 |
|---|---|
| Cashew sync (send rows, Drive sync, "N to sync"), Cashew page, minimised card | Later, dev mode only |
| INDmoney portfolio tab | Later |
| Omarchy bar widget on the same data | Later (thin client) |

## Part 2 — What 2.0 must be (the owner's words in this conversation)

| # | Requirement | Status |
|---|---|---|
| 1 | Many users; nobody sees anything of another user; no shared data | Done |
| 2 | Single source of truth: payments, refunds, transfers and splits reconcile, never counted twice | Part |
| 3 | Every change has history and undo | Done |
| 4 | Balances reconcile against opening + payments | Part |
| 5 | Privacy: encrypted per user | Done (helpers sandboxed, step 17) |
| 6 | Rules and the user's corrections first, AI second | Part (step 8): rules done; AI is step 16 |
| 7 | Receipts read by local AI only | Missing |
| 8 | From scratch, new repo, start empty | Done |
| 9 | Runs on the home server (LAN, phone on Wi-Fi) **and** the internet | LAN only |
| 10 | **No manual payments.** Add a bank + login; first fetch = full history; later = to the last day with overlap | Done |
| 11 | SBI first with the old script, then more banks | Done for SBI (real test open) — **done** |
| 12 | Fetch only when the user presses it; logins in the vault | Done |
| 13 | A separate browser profile per user | Done (needs a restart) |
| 14 | SBI security questions (pick 3 of SBI's list) | Waits for the owner's list |
| 15 | 2FA optional; **passkeys** | 2FA Done; fingerprint unlock Done (it does not log in) |
| 16 | HTTPS on `<name>.duckdns.org` | Missing |
| 17 | Phone-first, touch, gestures, vibration, great UI, rebuilt with the UI skills | Next |
| 18 | Unclear bank lines held until the owner decides | Done: "Needs a look" screen (step 4) |
| 19 | Money in without a category is not income | Done |
| 20 | India-first, DB ready for the future: FY from April, UPI rails, EPF/PPF/NPS/MF/FD/gold, tax | Schema hooks Done |
| 21 | Insights that answer: what I earn, what I can safely spend, leaks, savings, afford it, emergency, wealth in 1–10 years | Missing |
| 22 | Cashew and the widget later, optional | Later |

## Part 3 — Build order (owner: other banks wait; redesign the whole UI and the logo)

Each step builds on the one before it. Other banks go last.

| Step | What | Why here |
|---|---|---|
| 1 | Restart the server with the profile build; real SBI fetch, twice | Real data first; everything after it is tested on it |
| 2 | **Full UI redesign from scratch, new logo** (phone-first, gestures, haptics, visual feedback) with the UI skills | The owner dislikes the current UI; every later screen is built once, in the new design |
| 3 | SBI security questions | As soon as the owner sends the list; it can block the login |
| 4 | Held-lines screen + balance gap warning + freshness dot | Wrong data must be visible before totals are trusted |
| 5 | Transfers (own accounts, UPI Lite, fee-only), card bill payment not spending | The biggest source of double counting |
| 6 | Refunds (link, full/partial/pending, only the unrefunded part counts) + duplicate flags | Correct totals |
| 7 | Credit cards and bills: bill rows, state pills, due dates, part-paid, limit bar and pools, mark paid | The biggest old feature still missing; needs step 5 |
| 8 | Category rules + payees + merge payees + category source + review run | Rules before AI; needed by insights |
| 9 | Home and insights parity: KPI Month/FY, usual pace, categories "Changed", top payees and sources, 90-day balance line, excl. transfers — **done** | Old app's dashboards, on correct numbers |
| 10 | Search and filter parity: amount forms, `1.5l`/`cr`, period calendar, transfers never split, filters in URL, selection mode, virtual list | Daily use — **done** (a filter that would split a transfer is not handled yet) |
| 11 | Reconcile and lock an account | Accuracy principle — **done** |
| 12 | HTTPS on duckdns + passkeys | The owner asked for it early; needed for the internet and the PWA |
| 13 | PWA install (done), hide amounts, notifications (fetch result, bill due), calendar feed, export CSV | Phone app feel |
| 14 | Recurring payments UI | The owner asked for it; better after rules — **done** |
| 15 | Receipts: photos, local OCR, bill viewer, link to payment, share target — **done except the share target** (`readers/`, `/bills`; the share target needs the PWA, step 13) | Principle 6 |
| 16 | AI category guess (local model) | After rules (principle 5) |
| 17 | Fetcher sandbox (bwrap) | Done: fetcher and reader run in bubblewrap (no home, read-only system and project, own /tmp); PW_SANDBOX=0 turns it off |
| 18 | Insights: earn, safe-to-spend, leaks, savings, emergency fund, goals, forecast, FY report | Needs steps 5–9 |
| 19 | Wealth, India tax, AI advisor | Done: Settings → Wealth (net worth with holdings, FY tax old vs new, tips by rules) |
| 20 | **Other banks:** HDFC, ICICI (QR login), Axis; INDmoney | On hold (owner) |
| 21 | Cashew adapter (dev mode), Omarchy widget client | Later |

### Added after the plan (owner's requests, 2026-12-11)

- **Split with people** — **done**. In a payment you made: "Split with people". Add people (saved for next time), and with a read bill tick who had each line (tax and charges shared by everyone on the bill); type an amount to fix someone's part. Your part keeps the category; each person's part is money lent, not spending. People page (`/people`): who owes what since when, search, who is settled, and persons only in the bank payments. A person's page: open parts, paid back, payments between you, Paid all (you pick the money that came in, or cash; it becomes "repaid", not income), a reminder to send, Rename, and Join names (two names of one person; also changes saved splits, waiting bills and groups; refused when both are in one payment). All undoable. The maths is Pennywise 1's splitter, copied.
- **Card bills** — **done** (manual bills, no card data source yet). Settings → Card bills: per credit card the bill from the statement (amount, minimum, bill day, due day; the bill day and due day come from the card's terms), the payments to the card found in the bank lines (card bill payments, by last 4 digits when there are 2+ cards), and the state worked out from the numbers: Bill paid, Part paid, Not paid, Overdue, In credit. "Mark paid" for payments Pennywise cannot see. Home "Coming up" shows bills due in 10 days or overdue. A credit card can now be added by hand on Accounts (the only account kind that can; it holds no payments).
- **Recurring payments** — **done** (step 14), see above.
