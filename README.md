# Pennywise

Every rupee in one place, on your own computer.

Pennywise is a self-hosted personal finance app for Indian banks. It reads your
payments from the bank, reads your bills from photos, and shows where the money
went. It runs in the browser and installs on a phone as an app. Each person has
a private, encrypted vault: nobody else can read it, not even the admin.

[Watch the 30-second film](docs/media/00-overview.mp4), or [see each feature](#see-it-work) at the end of this page.

## What it does

- **Fetch.** SBI, HDFC, ICICI and Axis. You press one button and answer the
  bank's code or QR in the app. There is no manual entry: the bank is the truth.
- **Bills.** Add a photo or a screenshot. A model on your own hardware reads the
  shop, the items and the prices, and the app links the bill to its payment.
- **Credit cards.** Bills to pay, the next bill so far, every limit, and the
  limit that two cards share. A card bill counts as a transfer, not as spending.
- **Splits.** Share a payment equally, by percent, by amount, or item by item,
  and see who still owes you.
- **Trips, recurring payments, vehicles.** A budget for a trip, a reminder for
  rent, the cost of each kilometre.
- **Insights.** This month against your usual month, by category and by payee.
- **Undo for everything.** Each change is recorded. A payment keeps one id.

## Privacy

- Your vault is encrypted with a key that only your password (or your
  fingerprint) opens. It locks by itself after some idle time.
- Bank pages open in a browser on your server, inside a sandbox.
- Bills are read by a model on your server or another computer that you choose.
- Two lookups may go outside, with nothing else in them: a film's name for its
  poster, and a vehicle's model for its picture.
- [SECURITY.md](docs/SECURITY.md) has the threat model and the key hierarchy.

## Install

One line in a terminal on **Linux**:

```sh
curl -fsSL https://raw.githubusercontent.com/Thejus-M/pennywise-2/main/install.sh | sh
```

It puts everything in `~/pennywise`, builds the server, and asks for your first login. Then start it, and open
<http://localhost:8640>:

```sh
~/pennywise/start.sh
```

On **Windows** 10 or 11, one line in PowerShell:

```powershell
irm https://raw.githubusercontent.com/Thejus-M/pennywise-2/main/install.ps1 | iex
```

It runs Pennywise inside WSL, the Linux that Windows brings itself, because bank pages open in a Linux sandbox. If
WSL is off, it turns it on; Windows may then ask for one restart, after which you run the line again. At the end
"Pennywise" is in the Start menu: it starts the server and opens the page.

Run the same line again to update. Your data in `~/pennywise/data` stays as it is.

### Only a look, with made-up data

```sh
curl -fsSL https://raw.githubusercontent.com/Thejus-M/pennywise-2/main/install.sh | sh -s -- --demo
~/pennywise/start.sh --demo
```

On Windows: `$env:PENNYWISE_DEMO = 1`, then the PowerShell line above. The login page offers the demo account. Its data is built again at each start. Or open the
[demo in your browser](https://thejus-m.github.io/pennywise-2/), with nothing to install.

## Run it for yourself

To use it from a phone, give it an address and a certificate:

```sh
PW_ORIGIN=https://your.address PW_TLS_BIND=0.0.0.0:8641 \
  PW_TLS_CERT=cert.pem PW_TLS_KEY=key.pem ~/pennywise/start.sh
```

By hand, without the installer: tools come from [`mise`](https://mise.jdx.dev) (Rust, bun, just) and
[`uv`](https://docs.astral.sh/uv/) (Python).

```sh
(cd web && bun install && bun run build)      # the server holds the web app
cargo build --release
(cd fetchers && uv sync && uv run playwright install chromium && uv run patchright install chromium)
(cd readers && uv sync)
./target/release/pw --data ./data init
./target/release/pw --data ./data user add yourname --admin   # prints a recovery code: keep it
./start.sh
```

A phone installs the app only over HTTPS. Install `bubblewrap` so that the bank
browser and the bill reader run in a sandbox. All settings are listed at the top
of [`crates/server/src/main.rs`](crates/server/src/main.rs).

## Develop

```sh
just check   # types: Rust, web and Python
just test    # all tests
just lint
```

```
crates/    core · core-wasm · crypto · store · server · cli   (Rust)
web/       the app (SvelteKit), and the demo recorder in web/demo
fetchers/  bank fetchers (Python + Playwright)
readers/   bill reader (Python)
parsers/   statement parsers (Python, no network)
docs/      principles, architecture, security, protocol, decisions
```

Start with [Principles](docs/PRINCIPLES.md), [Architecture](docs/ARCHITECTURE.md),
[Data model](docs/DATA-MODEL.md), [Fetcher protocol](docs/PROTOCOL.md) and the
[decisions](docs/adr/). Never put real bank data in the repository: tests and
the demo use made-up data only.

## See it work

Everything in these films is made-up demo data. Click a picture for the film with sound.

<p align="center">
  <a href="docs/media/00-overview.mp4"><img src="docs/media/00-overview.webp" width="300" alt="Pennywise in 30 seconds"></a><br>
  <b>Pennywise in 30 seconds</b>
</p>

<table>
  <tr>
    <td width="25%" align="center" valign="top"><a href="docs/media/01-fetch.mp4"><img src="docs/media/01-fetch.webp" width="200" alt="Fetch: All your banks in one tap. You type the SMS code; the rest works alone."></a><br><b>Fetch</b><br><sub>All your banks in one tap. You type the SMS code; the rest works alone.</sub></td>
    <td width="25%" align="center" valign="top"><a href="docs/media/02-bills.mp4"><img src="docs/media/02-bills.webp" width="200" alt="Bills from a photo: A photo or a screenshot becomes a bill with items, and finds its payment."></a><br><b>Bills from a photo</b><br><sub>A photo or a screenshot becomes a bill with items, and finds its payment.</sub></td>
    <td width="25%" align="center" valign="top"><a href="docs/media/03-split.mp4"><img src="docs/media/03-split.webp" width="200" alt="Split: Share each item with the people who had it."></a><br><b>Split</b><br><sub>Share each item with the people who had it.</sub></td>
    <td width="25%" align="center" valign="top"><a href="docs/media/04-cards.mp4"><img src="docs/media/04-cards.webp" width="200" alt="Credit cards: What to pay now, the next bill, and every limit with the total."></a><br><b>Credit cards</b><br><sub>What to pay now, the next bill, and every limit with the total.</sub></td>
  </tr>
  <tr>
    <td width="25%" align="center" valign="top"><a href="docs/media/05-tickets.mp4"><img src="docs/media/05-tickets.webp" width="200" alt="Tickets and petrol: A movie ticket looks like one. Petrol shows the cost of each kilometre."></a><br><b>Tickets and petrol</b><br><sub>A movie ticket looks like one. Petrol shows the cost of each kilometre.</sub></td>
    <td width="25%" align="center" valign="top"><a href="docs/media/06-trips.mp4"><img src="docs/media/06-trips.webp" width="200" alt="Trips: A trip keeps its own payments and its own budget."></a><br><b>Trips</b><br><sub>A trip keeps its own payments and its own budget.</sub></td>
    <td width="25%" align="center" valign="top"><a href="docs/media/07-insights.mp4"><img src="docs/media/07-insights.webp" width="200" alt="Insights: This month against your usual month, day by day."></a><br><b>Insights</b><br><sub>This month against your usual month, day by day.</sub></td>
    <td width="25%" align="center" valign="top"><a href="docs/media/08-themes.mp4"><img src="docs/media/08-themes.webp" width="200" alt="Dark and light: Seven ways to change the theme."></a><br><b>Dark and light</b><br><sub>Seven ways to change the theme.</sub></td>
  </tr>
</table>

<sub>Music: Sascha Ende, [ende.app](https://ende.app) (CC BY 4.0).</sub>
