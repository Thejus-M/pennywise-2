# Fetcher and parser protocol v1 (JSONL)

Fetchers (`fetchers/`) and statement parsers (`parsers/`) are sandboxed
subprocesses. They never open a database and never compute transaction ids. They
read JSON lines on stdin and write JSON lines on stdout. The Rust definitions in
`crates/server` are the source of truth; JSON Schema files are exported to
`docs/protocol/`.

Every line is one JSON object with a `t` field (the message type). Amounts are
integers in minor units (`*_minor`). Dates are `YYYY-MM-DD`.

## stdin (daemon → process)

| `t` | Fields | When |
|---|---|---|
| `hello` | `protocol`, `connector`, `credentials{...}`, `session_state` (base64, optional), `window{from,to}`, `history_from{last4: day}` (earliest saved day per account), `open_cards[last4]` (cards in use: the fetcher warns about one it did not find) | First line, always. The only place secrets travel. |
| `otp` | `value` | Answer to `need_otp`. |
| `input` | `value` | Answer to `need_input` (for example a captcha). At most 40 characters; 4,000 for `kind` `oauth`. |
| `cancel` | — | The user pressed cancel. The process ends with `error{code:"cancelled"}`. |

`window.from` is the last day already saved (none on the first run: read
everything the bank shows). The fetcher reads back until a page reaches a day
older than it, so that whole day is read again; the server's matcher drops the
lines it already has.

## stdout (process → daemon)

| `t` | Fields | Meaning |
|---|---|---|
| `hello` | `protocol`, `connector`, `version` | First line. |
| `progress` | `stage`, `msg`, `logged_in?` | Shown in the user's fetch panel. `logged_in: true` once, right after the login: the next bank may then start its login, and page pictures may be kept from here on. |
| `progress` with `detail: true` | `msg` | One click, field or address, for the fetch log: the name of the thing on the page with its digits covered, never what is typed. |
| `need_otp` | `digits`, `channel`, `hint` | Ask the user for an OTP. |
| `qr` | `png_b64`, `expires_at` | Show a login QR code to scan with the bank's app. Sent again each time the code changes. Nothing is answered. |
| `screen` | `jpeg_b64`, `keep?`, `failed?`, `login?` | A live picture of the bank's page (at most one a second, JPEG). The daemon holds the latest in memory for the owner's fetch panel. With `keep` (a short name of the step) it is also saved in the user's encrypted vault with the record of this fetch: never before `logged_in`, never while a code is asked, except with `failed: true`: the page a failed fetch stopped on (a login page too), where the fetcher covers every field, CAPTCHA and QR code. With `login: true` it is a page of the login or of a code, covered the same way: the daemon holds at most 20 in memory and saves them only when the fetch fails. The fetcher sends one at each named place and one each time the page shows something new. At most 60 a fetch and 600 KB each, for the last 10 fetches of a bank. Never on disk in the clear or in a log. |
| `need_input` | `kind` (`captcha`, `text`, `oauth`), `png_b64`, `prompt?`, `url?` | Ask the user to type something. |
| `account` | `ext_ref`, `kind`, `last4`, `name`, `currency`, `network?` (`visa`, `mastercard`, `rupay`, `amex`, `diners`; cards only, `""` when the page does not show it), `quiet?` (the bank itself said there is no payment in the period read; without it an account that has payments and sends no line is not updated) | An account the bank shows. The user maps `ext_ref` to their own account once. |
| `line` | `ext_ref`, `posted_on`, `value_on?`, `text`, `amount_minor`, `balance_minor?`, `ref?`, `status_hint` (`pending`/`settled`), `ordinal`, `raw` | One bank line, exactly as shown. |
| `card_cycle` | `ext_ref`, `period_from`, `period_to`, `statement_minor`, `min_due_minor`, `due_on` | The last card statement; send what the page shows and leave the rest null. The days of the month become the card's bill days. With both dates and an amount, the daemon keeps it in the list of bills; a bill already there for the same day keeps the user's paid mark. |
| `card_state` | `ext_ref`, `as_of`, `outstanding`, `unbilled`, `purchases?`, `unsettled`, `credits`, `available`, `limit`, `status_text`, `last_payment?`, `last_payment_on?`, `statement_day?`, `estimated?` | Card page figures (minor units). `outstanding` is the bank's own total and is what the app shows. `unsettled` is the part of it that is in no `line` yet (below zero: a payment in process); leave it out when the page does not print it. `estimated`: the connector worked the total out, so it is shown but never compared with the payments. |
| `balance` | `ext_ref`, `as_of`, `amount_minor` | An account balance. |
| `window` | `ext_ref`, `from`, `to`, `complete` | The period this read covers; `complete` means every line in it was read. |
| `session_state` | `b64` | Browser state to keep for the next run (stored in the user's `blobs.db`). |
| `end` | `ok`, `counts` | Last line on success. |
| `error` | `code`, `msg` | Last line on failure. |

## Card figures and late lines

A bank can settle a spend some days after it happened and list it under the day
of the spend. So a card connector reads again some days before the last saved
day (HDFC: the whole unbilled list, and 10 days of a past statement). A line
read again is matched, not added twice.

The daemon keeps the last `card_state` of a card and compares `outstanding`
less `unsettled` with the payments. Both sides hold settled lines only, so a
difference means a missing, extra or doubled payment. The card then says how
much and since which day. The rules are in `pennywise_core::card`.

## Login QR codes (`qr`)

ICICI logs in only by QR code: the connector keeps no user id or password,
and `hello.credentials` is `{}`. HDFC can keep a login: with it the fetch types
the customer ID and password and asks for the SMS OTP (`need_otp`); without
it the fetch shows the QR code.

- `png_b64` is the bank's own QR image, as a base64 PNG (at most 512 KiB of
  base64). The fetcher does not redraw it; the web app shows it on a white tile.
- `expires_at` is RFC 3339 UTC (`2026-12-10T10:00:30Z`). The banks do not
  publish it, so it is the fetcher's estimate. The web app counts down to it
  and then says it is waiting for a new code.
- The fetcher sends a new `qr` when the image changes (compared by a hash of
  the bytes). The job status is `qr` while a code is up, and goes back to
  `running` with the fetcher's next message of any other type.
- While it waits for the scan the fetcher still reads stdin, so `cancel` stops
  it at once.

## Banks and their accounts

| `connector` | Login | Accounts (`ext_ref`) |
|---|---|---|
| `sbi` | user id, password, CAPTCHA, OTP | `sbi:savings:<last4>`, `sbi:card:<last4>` |
| `hdfc` | QR code, or customer ID + password + SMS OTP when a login is saved | `hdfc:savings:<last4>`, `hdfc:card:<last4>` (one per card) |
| `icici` | QR code (ICICI app) | `icici:card:<last4>` (one per card; no savings account is read) |
| `axis` | Customer ID + password, then the login OTP (`need_otp`); a security question Axis asks for a new browser comes as `need_input` kind `text` | `axis:savings:<last4>`, `axis:card:<last4>` (one per card) |

Axis savings lines are the detailed statement, plus the Accounts page's "last ten" rows that
the statement does not list yet (`status_hint` `pending`, `ordinal` from 100000). Axis card
lines are the card page's Transactions list: a purchase is negative, a credit positive, one
line per reference number. The card's balance is minus its Total Outstanding. A card page
Axis stops (`/link-broken`) is a warning, and the card is sent as an account with no lines.

HDFC card lines are the Unbilled > Settled table only; Unsettled lines are not
sent (they change before they settle). The card's balance is minus its Total
Outstanding, as of the day of the fetch.

ICICI card lines are the card page's list without its "Pending" rows. The
card's balance is minus (Total amount due + Total spent this cycle), as of the
day of the fetch: an estimate, since ICICI prints no single outstanding figure.

Axis lines come from the Detailed statement, read in windows of at most 364
days and accepted only when the row count and every running balance check
out. The balance is the Accounts page's figure, as of the day of the fetch.
Axis keeps its browser profile in `session_state`, as SBI does.

## `need_input` kinds

| `kind` | Fields | Answer |
|---|---|---|
| `captcha` | `png_b64` (the picture) | The text in the picture. |
| `text` | `prompt` (the bank's question, for example an Axis security question) | The answer. |
| `oauth` | `url` (`https://` only), `prompt` | The full address the browser ends on after sign-in (INDmoney). |

`prompt` and `url` are never secret. The answer is a secret and goes only to
the fetcher's stdin.

## Daemon rules

- Validate each line against the schema. Limits: 1 MB per line, 200,000 lines.
- `progress`, `need_*` and `qr` go only to the owning user's SSE stream.
- Everything else is staged into `import_run` + `observation`. Then the matcher and
  the guards run, and the run is committed, held or rejected in one transaction:
  - an empty read where the account has rows is rejected;
  - more than 20% of the window unmatched is held for review;
  - opening + lines ≠ closing is flagged;
  - two or more candidate matches go to `match_review`, never auto-merged.
- stderr is redacted and stored in the user's own `job.log`, never in the system log.
