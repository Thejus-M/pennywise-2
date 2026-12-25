# Pennywise 2.0: design rules

The web app follows these rules on every screen. Product truth is in
[PRODUCT.md](PRODUCT.md); the feature list and build order in
[docs/FEATURES.md](docs/FEATURES.md). Tokens live in `web/src/lib/tokens.css`;
change a value there, never inline.

## 1. The idea

Pennywise is the family **bahi-khata** (the red cloth account book), made for
a phone at night. A wine-red **cover band** carries the answer (this month's
spend, what is due); below it, **ruled pages** carry the bank's lines, each
day closed with its own total. Gold is the string that ties the book: the one
accent. Calm, dense, readable; character in small places (the logo's balloon,
the gold dashed edge, शुभ लाभ on the empty first page), never in the numbers.

Owner's words that rule every decision: *fast like a native app, calm and
private, clear numbers first, some personality.* Dark is the default; light
is a full equal theme, never an afterthought.

## Colors

Every colour is a token in `web/src/lib/tokens.css`; components read roles, not
hex. Neutral dark ground, one accent (amber), money colours for in and out.

| Role (token) | Dark (default) | Light | Use |
|---|---|---|---|
| `--bg` | `#0f1012` | `#f4f4f1` | page ground |
| `--surface` | `#17181b` | `#ffffff` | cards |
| `--raised` | `#1f2125` | `#f0efeb` | sheets, menus, hovered cards |
| `--sunken` | `#0b0c0d` | `#e9e8e4` | ground below the page |
| `--fg` | `#ececee` | `#1c1d20` | main text |
| `--muted` | `#a3a5ad` | `#5d6068` | secondary text |
| `--accent` | `#f0a33a` | `#a85c08` | primary buttons, focus, active marks |
| `--on-accent` | `#1d1305` | `#ffffff` | text on an accent fill |
| `--accent-container` | `#3a2a12` | `#fbe6c8` | active chips and tabs |
| `--accent-text` | `#f6c27d` | `#7a4306` | accent used as text |
| `--debit` | `#ef7a72` | `#b33226` | money out |
| `--credit` | `#5cc26e` | `#1f7535` | money in |
| `--pending` | `#e2b24f` | `#8a5906` | due soon, needs a look |
| `--debit-container` | `#3b1f1d` | `#fbe1de` | ground of an error or late box |
| `--credit-container` | `#1b3321` | `#dcf1e0` | ground of a success box |
| `--on-debit` | `#2a0a08` | `#ffffff` | text on a solid debit fill |
| `--dim-1` | `#b3b5bc` | `#4f525a` | text grey, strongest |
| `--dim-2` | `#a3a5ad` | `#5d6068` | text grey |
| `--dim-3` | `#9b9da5` | `#63666e` | text grey |
| `--dim-4` | `#92949c` | `#6b6e76` | text grey, weakest |
| `--track` | `#2b2d32` | `#e3e2dd` | empty part of a bar |
| `--mark-bill` | `#5cc26e` | `#23803a` | bill mark |
| `--mark-note` | `#6aa9ff` | `#1f63c6` | note mark |
| `--mark-refund` | `#b48cff` | `#7443c9` | refund mark |

Rules:
- **Gold is rare.** One gold fill per screen at most (the primary action, e.g.
  Fetch). Gold elsewhere is text or a 1–3 px line.
- **Money colour never stands alone:** out is `−₹`, in is `+₹`. Transfers and
  neutral amounts are `--fg` with no sign.
- **No pure white text in dark** (`--fg` is warm off-white) and **no grey**:
  every neutral is tinted wine.
- Category colours (ring grounds) come from the category's own hue, darkened
  for dark mode, lightened for light mode; never from the accent.

## Typography

| Token | Font | Use |
|---|---|---|
| `--sans` (`--font`) | **Figtree** (variable, self-hosted) | all UI text and display-size figures |
| `--mono` | **PW Mono** (JetBrains Mono Nerd Font, 400 and 700, self-hosted) | amounts and category glyphs |

- Numbers: always `font-variant-numeric: tabular-nums` (class `.num`), so
  amounts line up in columns. Indian grouping `₹1,00,000`.
- App page scale: 12 `--t-xs` · 13 `--t-sm` · 15 `--t-md` · 18 `--t-lg` ·
  24 `--t-xl` · `--t-display` clamp(30px, 2.6vw, 40px). The phone feed uses the
  `--fs-*` sizes, which follow the text size setting.
- Inputs are at least 16 px on touch (phones must not zoom). Body line height 1.4.
- Payee names keep the bank's case; long names end with `…`, and a row never
  wraps.
- No eyebrow labels above headings and no all-caps paragraphs. Day headers
  are sentence case.

## 4. Space, shape, depth

- Spacing steps (px): 4 · 8 · 12 · 16 · 20 · 24 · 32. Row padding 8 px
  vertical, 18 px side. More space above a day header (16) than below it (4).
- Radius: 10 px controls, 14 px rows and cards in sheets, 22 px sheet top,
  999 px pills. The phone page itself has no cards: lines sit on the page.
- Depth: only sheets and menus float (`--elev`: soft, offset shadow). No
  coloured glows, no glass, no gradients except the gold dashed edge.
- **The khata marks** (the only decoration):
  - a 3 px gold dashed edge under the cover band;
  - a 1 px `--margin` vertical rule at x = 70 px through the list (the ledger
    margin), hidden on selected rows;
  - a day total right-aligned in the day header.

## 5. Layout and navigation

- Phone first (360–430 px), one column. At ≥ 900 px the tab bar becomes a
  wine left rail (232 px) with the brand; at ≥ 1024 px Home splits into two
  columns. Max content width 720 px for single lists.
- **Tab bar** (bottom, 5 items): Home · Payments · Banks · Accounts · More.
  Accounts becomes **Cards** when build step 7 (cards and bills) lands.
  Icons are authored SVG, 1.8 px stroke, 22 px, in a 56 × 30 pill; the active
  tab has an accent icon, label and a tinted pill. Admin and Security live
  under More.
- **Cover band** on Home: logo + "Pennywise" + Fetch, then the month figure,
  money in and what is left on the right. The next card due joins it as a pill
  row with step 7; until then nothing stands in its place.
- **Sheets** (bottom sheets) for details, fetch and forms. Drag the handle
  down to close; Esc and the scrim also close. At ≥ 700 px the sheet sits
  centred with all corners rounded.
- **Back**: every non-tab screen has a back control top-left and supports the
  browser/Android back gesture (history entries for sheets).

## 6. Components

- **Payment row** (the core unit, from the old Pennywise list):
  40 px category ring tinted from the category colour, with the top
  category's icon and a small badge with the subcategory's icon (`?` when
  none) · title line: payee (650) and a
  gold dot when it needs a look · meta line: category (or "Needs a category"
  in `--warn`), then bank `••last4` from the account · amount right, 700,
  tabular, signed. Min height 58 px; the whole row is the tap target. Card
  brand marks, split people and sync marks join when their features exist;
  never as placeholders.
- **Category icons:** every built-in category key has one Lucide icon
  (names and drawings in `web/src/lib/p2/catIcons.ts`; `web/src/lib/ui/CatIcon.svelte`
  draws it with a 1.9 px stroke). `web/src/lib/ui/CatAvatar.svelte` draws the
  ring: the ring holds the subcategory's icon and the badge the top category;
  with no subcategory the ring holds the category's own icon.
- **Category picker** (`CategoryPicker.svelte`): the current category as a
  row; tap opens a grid of top categories (44 px rings, 96 px cells) ordered
  by the payment's direction; a category with subcategories opens them, with
  "(general)" first. No `<select>` for categories on a phone.
- **Transfer block** (`TransferBlock.svelte`, in the payment sheet): a ⇄
  badge, the kind ("Between my accounts", "with a fee", "UPI Lite top-up",
  "Credit card bill") and the other side. A suggestion sits on `--warn-bg`
  with three certainty dots and "Yes, a transfer" / "No"; a linked one has a
  kind segment and "Not a transfer". Money out with no transfer offers "Card
  bill" and "UPI Lite" chips. In lists a suggestion reads "Transfer?" in
  `--warn`; linked transfers are not red and stay out of day totals.
- **AI answer** (`AiLine.svelte`, under a row with the "AI suggested" filter
  and in the payment sheet): a sparkle, the category (or "Change to X?" when
  the payment has one), the reason as its own line, Approve and Reject, on
  `--accent-container`. A row shows only the sparkle. `AiCard.svelte` floats on
  top of any page when a run left new answers: one sentence, Review and Later.
- **Refund and copy block** (`RefundBlock.svelte`, in the payment sheet):
  same box as the transfer block. Money in: "Looks like a refund" with
  certainty dots and the purchase, Yes / No; once linked, "Refund" with "Not
  a refund". A purchase: "Refunded in full" / "Refunded ₹X of ₹Y" / "Waiting
  for a refund", each refund listed, and an "Expect a refund" chip. A likely
  copy: "This looks like a copy" with "Hide this copy" / "Not a copy". In
  lists: "Refund?", "Waiting for a refund", "A copy?" in `--warn`.
- **Payees** (`/payees`): rows with the payee's rule ring, payment count and
  total; a row opens in place with the category picker (the rule), Remove
  the rule, rename, "Same payee as" merge and See payments. Payment rows show
  the payee name; the sheet shows the raw bank text under it, where the
  category came from, and "Use for every <payee> payment".
- **Review run** (`/review`): one payment card, "Use it for every <payee>
  payment" (on by default), a 96 px icon grid, Skip and Keep without one;
  swipe the card left to skip; Stop goes Home.
- **Categories screen** (`/categories`, from More and Home): Spending, Money
  in, Money that moves; each top category with its month total, its
  subcategories as icon chips; every item opens its payments.
- **Bills** (`/bills`, from More; `BillThumb`, `BillViewer`, `BillBlock`):
  a bill row is a 44 × 56 px photo thumb, the shop, where it stands ("Is
  this its payment?" / "No payment yet" in `--warn`, else "Paid <day>") and
  the total. The page has one gold "Add bill photos" button and groups Needs
  a look, Reading (the thumb's edge breathes gold) and With their payments.
  The viewer: the photo (tap to zoom), shop, day, GST, items as a dashed
  ruled list closed by a solid total rule, then the payment (Yes / No when
  suggested, "Not this payment" when linked, "Pick the payment" when none)
  and "Remove this bill" in `--danger` with a second tap. The payment sheet
  lists its bills and has "Add a bill photo" (opens the camera); rows with a
  bill show a small bill mark after the payee.
- **Home insights** (step 9): a Month / FY segment over In (`--in`, +),
  Spent (`--out`, −) and Left, with "Excludes ₹X moved between your own
  accounts"; the pace chart (`PaceChart.svelte`): the month's cumulative
  spend as a 2 px accent line ending in a dot, the usual pace (median of the
  three months before) as a 2 px dashed `--muted` line, one axis, a legend
  that shows the touched day's values, and "₹X more/less than usual by
  <day>" (more in `--warn`); "Where it went" has Spent / Changed tabs
  (Changed: now against usual, ▲ in `--out`, ▼ in `--in`); "Paid most to"
  and "Money came from" (top 5 payees); a 90-day `BalanceLine` under each
  account (touch shows the day's balance).
- **Payments filters** (step 10): the chip row ends with "More filters · n";
  it opens a `--surface` panel with period chips (Last 30 days, This month,
  This FY), From/To dates, "At least ₹" / "At most ₹" (typed: 500, 2k,
  1.5l), a Both / Money out / Money in segment, "Save this filter" and
  "Clear all". Saved filters are chips above it (this device only), × to
  forget. A search that reads as an amount also matches that size.
- **Selection mode**: press and hold a payment (500 ms, `select` haptic);
  rings become 40 px tick circles, picked rows get `--surface`; a floating
  `--raised` pill above the tab bar: "n picked", All, Category (gold, opens
  the picker in a sheet), Reviewed, ×. One command, one undo.
- **Day header**: `Today · Thursday, 10-Dec` left in `--muted` 600, day total
  right in `.num`. Sticky while its day scrolls.
- **Chips** (filters): `--surface` pills, active = `--accent` fill. Scroll sideways
  in one line; never wrap.
- **Buttons**: primary = gold fill (one per screen); secondary = `--surface`
  with `--fg`; destructive = text in `--danger`, isolated, confirmed with a
  second tap. All ≥ 44 px tall.
- **Inputs**: `--surface` fill, 1 px `--line`, 10 px radius, gold focus ring
  2 px. Labels above, errors below in `--danger` with the fix in words.
- **OTP input**: 6 boxes, numeric keypad, `autocomplete="one-time-code"`,
  paste fills all, sends when full.
- **Pills/status**: `5 DAYS`, `HELD`, `PAID`: 11 px, 800, tracked .04em,
  `--warn` on `--warn-bg` (or in/out colours).
- **Toast** with Undo: bottom, above the tab bar, 5 s, one at a time.
- **Empty states**: a Baloo 2 title, one line of help, one action. The first
  empty Home says शुभ लाभ.

## 7. Touch, gestures, feedback

- Targets ≥ 44 × 44 px. A button inside a row or a card is drawn smaller (32 px small, 40 px
  normal) and reaches over its edge to 44 px. Only the main button of a view is drawn 44 px; spacing between targets ≥ 8 px.
- Every tap shows **visual feedback within 50 ms**: pressed scale .97 and a
  `--surface` flash on rows. This is the feedback on iPhone, where the web
  cannot vibrate.
- **Haptics** (`buzz()` in `web/src/lib/motion.ts`, Android via
  `navigator.vibrate`; "Vibration on taps" in Settings turns it off; reduced
  motion also turns it off):
  - `tap` 8 ms: a press, a swipe that reaches its commit point;
  - `success` [10, 40, 14]: a swipe or a hold that is done, a bill saved;
  - `warn` [24, 60, 24]: with the shake on an error;
  - never on scroll or on every keypress.
- Gestures now: a payment row has none (the user asked for that); swipe the cover
  band left/right to change month; drag a sheet down to close it. Planned:
  long press starts selection (step 10). Every gesture also has a visible
  button (the payment sheet, the month arrows, the close button).

## 8. Motion

- One easing: `cubic-bezier(.16, 1, .3, 1)` (fast out). 120 ms for presses,
  200 ms for sheets and tabs, 320 ms for the cover figure count-up (the one
  authored moment: when the month's spend changes, after a fetch or a month
  step, the figure rolls to its new value).
- Content is visible by default; motion never hides it. `prefers-reduced-motion`
  turns slides into fades and the count-up into a swap.

## 9. Words

- Plain, short, active. "Fetch from SBI", "Type the OTP SBI sent", "3 new
  payments, 12 already saved". Errors say what happened and what to do.
- Money words: *spent, came in, left, due, paid*. Never "transactions" in the
  UI: they are **payments**.
- Dates `10-Dec`, `10-Dec-25` only when not this year; always the local day.

## 10. Browser surfaces

Text selection is accent-tinted; the caret is `--accent`; scrollbars thin and
`--line`; focus rings 2 px gold with 2 px offset; links underlined with 3 px
offset; `color-scheme` set per theme; `theme-color` meta follows `--cover`. The theme is kept per device
(`localStorage pw-theme`) and set by an inline script in `app.html` before
the first paint; the server hashes that script into its CSP.

## 11. Logo

- The mark: the Pennywise 1 "p" with its small red balloon: amber `#f0a33a`
  p, red `#e5484d` balloon and string, on a near-black `#121212` tile
  (112/512 corner radius). Headers show the tile itself: 34 px in the rail,
  26 px in the phone header, 48 px on the login page.
- Files: `web/static/icon.svg` (tile, also the favicon and the header logo),
  `icon-192.png`, `icon-512.png`, `icon-maskable-512.png`,
  `apple-touch-icon.png`.
- Never recolour the balloon, never put the mark on gold, never stretch it.

## 12. Accessibility

Contrast ≥ 4.5:1 for text (checked for both themes); colour is never the only
signal; every icon button has a label; sheets trap focus and return it;
reduced motion respected; the app works at 200 % text zoom without horizontal
scroll.

## Shared parts (2026-12-24)

These parts win over an older line above that says something else. A page uses them and draws no copy; `web/src/lib/ui/shared.test.js`, `tokens.test.js` and `format.test.ts` stop copies.

- **Page frame.** `<main class="pw-page">` gives the width, the side space and the top space. Every title starts at the same place.
- **`PageHeader`**: the title, a figure or count beside it, the buttons at the right. With `sub` it is a page below another one: a second line and a back arrow on every width.
- **`Button`**: `main` (amber, one in a view), `tonal`, normal, `quiet`, `danger`. `busy` while it works; a second press does nothing.
- **`Segment`**: one of 2 to 5. Arrow keys, Home and End. `tabs` for views of the page, `title` in the head of a card.
- **`Chip`**: a filter that can be on beside others.
- **`Sheet`**: the one pop-up. A bottom sheet under 900 px, a dialog in the centre from there. `modal.ts` keeps the focus inside, gives it back, and closes with Esc or the Back button of the phone.
- **`Ask`**: a question in the place of its button, the safe answer first. Never `confirm()`. When Undo can bring it back, do not ask.
- **`Menu`**: the one ⋯ menu. A risky line asks a second time in its place.
- **`EmptyState`**: what is missing, one line, one action. With `error` it says that a load failed. "Empty" never shows for a failed load.
- **`Switch`**: on or off, for something that acts at once. The whole row is the control; `bare` when the name stands beside it.
- **Settings** is an index with one page for each section (`/settings/banks`). A PC shows both. `web/src/lib/settings/index.ts` lists every setting with the words people use for it; the search and Ctrl+K read it, so a new setting goes in there too. `SettingRow` is one line: name, help, control.
- **`InlineEdit`**: a text changes where it stands. It saves when the field is left, keeps the text when the save fails, and has no Save button; the message has Undo.
- **`CategoryPicker`**: the one place to pick a category, for one payment or many. The likely ones come first; it says how many payments change.
- **`SelectBar`**: the bar for ticked payments: count, sum, Category, Reviewed, ⋯. X or a hold ticks. The ticks end with the page.
- **`leaveGuard`** (`web/src/lib/leave.ts`): a page with work that is not saved. The first try to leave says so, the second one leaves.
- **A button that is off says why**, in words beside it, with the way to fix it.
- **`format.ts`**: every date, time and amount. "18-Dec", or "18-Dec-25" when it is not this year; amounts always with two decimals. Never `toLocaleString`.
- **Signs** come from `Icon`, not from letters such as ✈, ▲ or ›.

## Touch and motion helpers (Transactions and Receipts)

All in `web/src/lib/motion.ts`; each one is off or shortened under reduced motion.

- `swipeRow`: touch swipe on receipt and Activity rows, never on payment rows (right: link, left: not a bill or undo). Rubber band, haptic tick at the commit point, toast with Undo. The sliding row lifts (scale and shadow).
- `holdConfirm`: press and hold with a fill ring (receipt Remove, split a transfer). Enter or Space held works too.
- `collapse`: removed list items fold to zero height.
- `Odometer.svelte` (NumberFlow): month figures and day totals roll to the new value.
- `glide`: one sliding pill for tabs, segments and filter options.
- Toasts stack, older ones sit behind and fan out on hover; `store.toast(text, tone, retry, key, undo)`.
- `CheckDraw.svelte`: a check that draws itself. The bill Save button turns into a spinner, then a check.
- `decodeText` (receipt title), `velocityTilt` (receipt photo), phone search that grows from a round button, show-filter options that open from the tapped button.

## Bill split (payment sheet)

- People are round cards in the bill header (`AvatarFan.svelte`). They overlap like a hand of cards; hover or tap slides them apart in the same row with a name and amount. No pop-up. Tap a card to pick that person.
- The bill is read-only until **Edit** is pressed. Edit unlocks item split, categories, clubs, adding people and the Equal all / Percentage switch; Save and Cancel end it.
- A picked person: their lines show their part ("216.67 of 650"), tax rows show their part, then their total and its percentage of the payment on a bar that fills to that percentage.
- **Equal all / Percentage** (whole bill): Equal all splits every item evenly; Percentage fixes a percentage per person of the whole payment (saved as typed totals). Per-item modes (Even, Percent, Shares, Amount) stay as overrides; clubs show under a curly brace.
- The split page has an "Only <person>" fold for the focused view.

### Bill rows and circles (round 4)

- Circles: the open card splits the row. Cards before it slide left, cards after it slide right, its name and amount open in the gap. Hover or click opens it; click picks.
- Rows: logo-only category (`CatAvatar` ring + badge) | item with who has it, a part bar and name/amount | Qty | Price | Amount. Always visible. A picked person fades the other rows.
- Logos over words: Edit, Cancel, Undo, Save, mode switches use `Icon`; words show on laptop, tooltip only on phone. Bank and card marks sit in the sheet header.

### Bill rows, round 6

- A row is `name + small category badge | Qty | Price | Amount`, then one split row: avatars, a coloured bar, and the percentage (each person's, or only the picked person's). Tax, charges and round off get the same split row.
- The bill is a container: columns hide by the panel's own width (Qty under 360 px, Price under 300 px). `.slip` has one `minmax(0, 1fr)` column; without it a wide row stretched the bill past the screen.
- Split without me: "Include me in this split" in Edit (Pennywise) and "Not me" in the widget. A line without You gives You 0; the others share the extras.
- The detail pane on Transactions is resizable (grip on its left edge, saved in localStorage `pw.detailW`).

### Round 7

- Category logo: ring plus subcategory badge, drawn from 22 px up; the bill uses it at 26 px after the item name.
- Tax, charges, discount and round-off rows show the split row. Real extras: equal among the people who share an item. Tax in the prices: split by what each person's items cost (`apportion`, to the paisa).
- Eye button in the bill header hides or shows the category and the split rows (saved as `pw.billEye`).

## Receipts

- **One text bill.** `BillPaper` draws every finished bill: the window, the peek and the payment panel. Its sums come from `slipLines` and `checkLine` in `bill-lines.ts` and from nowhere else.
- **List.** From 900 px a table on the full width; columns drop by the width of the list, not of the window. On a phone: photo, shop, one line, total, state.
- **Peek, then open.** The chevron or Space unfolds the bill under its row, and the thumbnail floats the photo. On a phone both are in a bottom sheet. Click, tap or Enter opens the window.
- **Window.** Photo left, bill right. On a phone the bill comes first and the photo is a tab. One main action in words (Link to a payment, or Yes / No for a suggestion). Other tools are icons with a tooltip; rare or risky ones are in the ⋯ menu with an icon and words.
- **Edit in place.** A value looks like text: an underline on hover, a dotted one always on touch. Enter, Tab or leaving saves; Esc cancels; a bad number says why and does not save. Every save has Undo. The pencil only adds the × marks and the add buttons.
- **Kinds.** `KindBody` draws a photo as what it is: the shop paper (`BillPaper`), a payment slip, a salary slip, a train or movie ticket with a tear line, or a petrol dashboard (dark in both themes, like the real display). `kinds.ts` is the one table of what each kind has: tab word, tools, category, split. A tool that a kind does not have is not shown. `KindChip` beside the title says the kind; "Shop bill?" in the waiting colour means the reader is not sure.
- **State** always has an icon and a word: To link, Waiting (a salary slip or a dashboard whose payment is not here yet; not counted as work), Check, Not read, Linked, Cash, Not a bill.
- **Several photos.** A joined bill is one row that says "2 photos". The photo side has a pill with arrows and one dot for each photo, and the arrow keys turn them while the photo has the focus. "Same order?" is one quiet line above the filters, one pair at a time.
- **Delivery.** `DeliveryLine` is the only place that says when an order comes: truck and "Arrives by 24-Dec", then from that day the amber "Received it?" with Yes and Not yet. It is on the bill, on the payment and in the Home card, which shows only while an order is due. In a list row the truck comes first in the second line.
- The help line about editing shows on one visit only.
- **Widths.** Photo and bill side by side from 700 px (tablet, phone held sideways); below that, tabs. Tool labels shorten by the width of the bill pane. Checked from 320 to 2560 px: nothing may pass the right edge.
