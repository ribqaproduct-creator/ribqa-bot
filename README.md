# ribqa bot

**A trading desk that runs on your own machine.** Run DCA, Grid, TradingView and Pine bots, backtest them on historical candles, and keep your exchange keys in a local encrypted vault, all from one desktop app. It comes from [ribqa.com](https://ribqa.com).

ribqa bot was called Aleph Edge until version 0.3.23. An installed copy updates in place and keeps its data. The signal bots that followed Sentinel's signals were retired with the signals on 3 Nov 2026.

![ribqa bot dashboard](assets/screenshots/dashboard.webp)

<sub>Screens in this README come from the app's sample-data preview. Every figure in them is sample data, not a trading record.</sub>

**Pine bot.** ribqa bot runs Pine-lite scripts as a bot: script triggers become Buy, Sell or Close orders on closed bars, Paper or Live on Binance USDT-M futures. [Try a script on Pine-lite](https://ribqa.com/pine) before you load it, or read [how the Pine bot works](#pine-bot).

ribqa bot is a Rust + [Tauri 2](https://tauri.app) desktop application with a React front end. It runs on Windows 10 and 11 (64-bit) and on macOS 13 or later (Apple Silicon and Intel), from the same code.

In short:

- **Simulation first.** Every bot starts on paper, on live Binance prices, with fees, slippage and funding charged.
- **Your keys never leave your device.** No ribqa.com server holds them. Only verified trade-only keys are accepted.
- **No account for paper.** Paper DCA and Grid bots run without a ribqa.com account, and so do Pine bots from the Balanced risk level up. Live trading, backtests, TradingView alerts, Telegram notices and linking a phone need one.
- **Real orders are opt-in per bot.** Every bot starts on Paper; a Live bot needs a signed-in, active ribqa.com account, the typed `LIVE` and a verified trade-only key.
- **Nothing is sold on a track record.** Templates ship with the result of their historical test, including the ones that failed.
- **Nine languages, light and dark themes:** English, Deutsch, Türkçe, Español, हिन्दी, Bahasa Indonesia, Português (Brasil), Русский, Tiếng Việt.

## Contents

- [Features](#features)
  - [Signal bots (retired)](#signal-bots-retired)
  - [DCA bots](#dca-bots)
  - [Grid bots](#grid-bots)
  - [Stop rule and pause after a stop-loss](#stop-rule-and-pause-after-a-stop-loss)
  - [Templates with their verdict](#templates-with-their-verdict)
  - [Backtest](#backtest)
  - [In-app guide](#in-app-guide)
  - [TradingView alerts](#tradingview-alerts)
  - [Pine bot](#pine-bot)
  - [Before you trade](#before-you-trade)
  - [Assistant](#assistant)
  - [Positions and emergency controls](#positions-and-emergency-controls)
  - [History and stats](#history-and-stats)
  - [Risk and safety](#risk-and-safety)
  - [Exchange key vault](#exchange-key-vault)
  - [Settings and account](#settings-and-account)
  - [Phone remote control](#phone-remote-control)
- [Simulation and real orders](#simulation-and-real-orders)
- [What this is not](#what-this-is-not)
- [Honesty](#honesty)
- [Download](#download)
- [Build](#build)
- [Configuration](#configuration)
- [Security surfaces](#security-surfaces)
- [Project layout](#project-layout)
- [Licence](#licence)

## Features

### Signal bots (retired)

Three bots followed the signals Sentinel published: **Futures**, **Spot** and **Pump**. Signals were retired on 3 Nov 2026. Since 0.3.24 a signal bot can no longer be created, started or switched to real money, and it opens nothing new. A desk that still has one keeps its settings, positions and history: open positions keep their stop, take profit and management, and can be closed in **Positions & orders**. In 0.4.0 the Signals menu and the signal stream behind it were removed. A retired bot with nothing open can be deleted; its closed trades stay in History.

### DCA bots

![New DCA bot](assets/screenshots/dca-new.webp)

A DCA bot buys a base order, adds safety orders as price falls, and sells the whole position at a take profit above the average entry, cycle after cycle. Short DCA mirrors it.

- **Every setting beside its consequence.** The summary panel shows the safety order ladder with each order's price and size, the price coverage, the estimated liquidation price, the worst case and the simulation costs, recomputed as you type.
- **Settings:** order sizing (scaled to budget or fixed USDT), max safety orders, deviation, step scale, volume scale, take profit, trailing take profit, stop loss, max cycle duration, start condition (immediately or a price trigger), cooldown, cycle limit, price band guard, end time.
- **Protection:** a per-bot drawdown stop that fires inside the candle at its level, a hold on BTC breaks, and a portfolio breaker shared across bots.
- **Guard rails:** the form refuses a trailing deviation at or above the take profit, a ladder past the liquidation price, and orders below the exchange minimum. A leveraged DCA with the stop off asks for confirmation and states its liquidation distance.

![DCA bot detail](assets/screenshots/dca-detail.webp)

Each bot has an overview, its cycles, orders, fills, settings and a log. Every DCA, Grid, TradingView and Pine bot has the same controls on its list row, on the Dashboard and on its page: Start or Resume, Pause new entries, Stop and close position, and Delete. Delete shows Undo for 12 seconds. A bot can also be cloned. When a gate holds new cycles (a BTC break, the BTC downtrend switch, leverage above the risk level's ceiling), the overview's State panel names it.

### Grid bots

![New grid bot](assets/screenshots/grid-new.webp)

A Grid bot splits a price range into steps, buys below the start price and sells above it, and takes one step of profit each time price crosses a level and comes back. Neutral, long and short modes; relative or fixed range; geometric or arithmetic spacing; a stop beyond the range; trailing up for long grids; take profit on cycle profit. The summary shows the profit per grid after fees, the orders at start, the stop prices and the worst-case liquidation band.

Long grids have an optional switch, off by default: **Hold new cycles while BTC is in a downtrend**. With it on, a new cycle starts only while BTC's daily close is above its 50-day average (two closes to switch, the rule of the Market trend card). Open cycles continue. A trend that has not been read, or was read more than a day ago, holds new cycles too. In a lab test on Grid Long Trailing (top 5 coins, Oct 2024 to Jan 2026) the switch lowered the worst drawdown from -33.5% to -28.7%. The grid still lost money with the switch on; the smaller drawdown comes from sitting out. When the form warns that BTC is in a downtrend, it offers to turn the switch on.

### Stop rule and pause after a stop-loss

New DCA and Grid bots and every template start with a stop at 20% of margin. The stop sits 20% ÷ leverage from the average entry (20% at 1x, 2% at 10x, 1% at 20x), above it for a short, and never past 0.8× the distance to liquidation. DCA drops the safety orders that sit past the stop and Grid drops the levels beyond it; the Summary says how many were dropped. When a safety order fills, the stop moves with the new average entry, and a Live bot's stop on the exchange is moved to match. A stop loss you set yourself takes precedence over the rule.

After any stop-loss exit the bot pauses. Its state reads "Paused after stop-loss", and it opens no new cycle until you press **Resume**. The drawdown stop still ends the bot. Bots made before 0.4.0 keep their saved stop settings; a bot without a stop-loss offers **Use this stop**, which adds the rule only when pressed.

### Templates with their verdict

![Presets](assets/screenshots/presets.webp)

Thirteen DCA and Grid templates (long, short, BTC-only, altcoins, four grids) for people who do not want to tune settings by hand. The first twelve had their settings fixed before any test, then each one was simulated once over two years of Binance futures data and judged by the same four checks:

1. a positive average return per bot-month in the training, validation **and** test periods;
2. the 95% confidence interval of the test result above zero;
3. every test month positive;
4. no liquidation.

**Two templates passed** on the original test window (DCA Long Classic and DCA Long Wide, called DCA Long Safe before 0.4.0). A re-run on 9 Oct 2026 that included a partial October did not confirm every check, so no template is called proven: both are marked **Under review**. The thirteenth, DCA Long Steady, comes from a later pre-registered run over 23 months and is also **Under review**. The other ten are kept for learning, marked **Did not pass** with the checks they missed, and the app asks before one is used. All thirteen also run forward on the ribqa.com server, with the simulator and settings of their test (the ghost track, since 8 Oct 2026, on [ribqa.com/edge](https://ribqa.com/edge)). Both short DCA templates were liquidated even at 1x; all four grids lost money in most periods. A passed template only shows that it worked in those two years under those rules.

The template results were produced with each template's previous stop and have not been rerun with the 0.4.0 stop rule. Every such figure is marked "Tested with the previous stop rule".

### Backtest

![Backtest report](assets/screenshots/backtest-report.webp)

Run any DCA or Grid configuration on historical candles (15 min, 1 h, 4 h or 1 day; 30 days to 2 years, or a custom window) with the same engine the live bots use. The report shows net result, max drawdown, longest time underwater, fees, deepest safety order, liquidations, the equity curve and every cycle with its exit reason, plus the data coverage it ran on. Runs are stored locally and can be rerun, deleted one by one or cleared.

### In-app guide

![Guide](assets/screenshots/guide.webp)

A handbook inside the app, in English, German and Turkish, with an FAQ in the same three languages: start in five minutes, core concepts, a DCA ladder and a grid worked through with numbers, which bot suits which market, the template results, every setting, how to work out your risk, how to read a backtest, common mistakes, FAQ and a glossary. The bot forms and the presets page link straight to the relevant section.

### TradingView alerts

The TradingView bot runs your own indicator or strategy alerts. Create a webhook URL under **Settings → TradingView** and paste it into the alert in TradingView. Alerts go to the relay on ribqa.com, which keeps them for 7 days, and the app collects them over a live stream, falling back to polling if the stream is refused. The URL is a secret: it is shown once, the server stores only its hash, and you can rotate it if it leaks. TradingView sends webhooks only on paid plans and asks for 2FA.

The alert message is JSON, and the message builder in Settings writes it for you. A manual alert sends `action` (`buy`, `sell` or `close`), `symbol`, `price` and, if you want, take profit, stop loss and size; a strategy alert adds `market_position`. Each pair holds one USDT-M futures position. A reversal closes the open one first and opens the new side only after the close is confirmed.

Every alert is checked before it can trade, and each refusal is logged with its reason:

- Test alerts are recorded and never executed.
- An alert that arrives while the app is offline, or that is older than the stale window (30 s by default), expires; it is not run later. With Telegram linked, the server can tell you that an alert arrived while the app was offline.
- A passphrase, stored only as an Argon2id hash. It is optional on a Paper bot; a Live TradingView bot needs one and stays disarmed without it.
- The same message, or the same `id`, within 5 minutes is ignored.
- Your limits: budget, maximum size per alert, entries per day, open positions and the symbol list.
- The price guard refuses an alert when the live price has moved more than 0.5% (the default) from the alert's `price`.

A Paper TradingView bot simulates. A Live one sends real orders on Binance USD-M futures under the same rules as every Live bot: the typed `LIVE`, the per-session arm, a verified trade-only key and the pilot caps. Alerts are futures only: a spot alert opens nothing.

### Pine bot

Paste a Pine-lite script, the subset of Pine Script v5/v6 that runs on [ribqa.com/chart](https://ribqa.com/chart) and [ribqa.com/pine](https://ribqa.com/pine). The app lists the script's `alertcondition()` and `plotshape()` / `plotchar()` / `plotarrow()` triggers; map each to **Buy**, **Sell**, **Close** or **Ignore**, pick up to 10 pairs and a timeframe (15m, 1h, 4h, 1d), and start it. The script runs on your PC in an embedded interpreter. It never goes to our server, and no TradingView account is needed.

- Closed bars only. A trigger acts on the newest closed bar of a run, never on older bars.
- An action is dropped when more than 60 s have passed since the bar closed (15 to 300 s), so a PC that woke from sleep does not trade an old bar, and when the live price moved more than 0.5% from the bar's close.
- Size per entry, budget, open positions, leverage cap and entries per day are set on the bot. The size field shows Binance's minimum for each pair.
- A Pine bot needs its own stop on every save, Paper and Live; a Live entry never goes out without one. A bot saved earlier without one keeps running and is marked No stop. A Live Pine bot uses the TradingView bot's entry path: typed `LIVE`, per-session arm, pilot caps, exchange stop and take profit placed with the order. Changing the script or its trigger map on a Live bot disarms it.
- Not in this version: `strategy()` scripts, `request.security`, spot, several Pine bots at once and an in-app backtest of the script.

### Before you trade

One page with what ribqa.com has measured, read without signing in:

- the market today: BTC regime, the BTC chart read with its hit record, volatility and funding;
- coins falling against BTC: the coins the scanner recently withheld a long on because they fell more than 5.4% against BTC over 96 hours, with the rule's record. On DCA Long Classic bots the same filter lowered returns in a lab test (Dec 2024 to Jan 2026), so the app's DCA and Grid bots do not use it;
- the bot templates with their test results, the forward-tracked ghost bots and the bot farm;
- the news the server read, with its measured price impact;
- new listings.

It comes in all nine languages. The last copy is kept on disk and shown with its age when you are offline. These are measured history and simulations, not advice or a forecast, and the page suggests no template for today, because a test of picking templates by market regime failed.

### Assistant

An optional chat panel that answers questions about your own desk: which bots run, open positions, paper P&L, risk and the Before you trade data, read at the moment you send the message.

It runs on your own [OpenRouter](https://openrouter.ai) key. The key stays in the operating system's keychain and goes only to openrouter.ai, never to ribqa.com. OpenRouter bills each message to your account, and the app shows the tokens and cost of every answer. You pick the model from OpenRouter's list; any model that supports tool calls works.

The Assistant reads; it does not act. Its tools are read-only, plus one that drafts a bot: the draft opens the New bot form filled in, and nothing exists until you check it and confirm. No tool can start or stop a bot or place or cancel an order, so no prompt can make it do either. A fixed guard is sent ahead of your editable prompt, and news and listing text reaches the model marked as untrusted. The conversation is stored on your machine (the last 200 messages) and can be deleted. A message is limited to 4,000 characters and an answer to 1,500 tokens.

### Positions and emergency controls

![Positions](assets/screenshots/positions.webp)

Simulated positions and DCA/Grid cycles on one tab, the real exchange account on another, never mixed. Each open position shows its last price, **P&L now** (what closing there would book, fees included, the same calculation as a closed trade) and where the price sits between the stop and the target. The Dashboard's bot table shows every bot's open P&L, realized P&L and total. **Close all** on the simulated tab stops the position bots first, then closes every simulated position and cycle at market. The exchange tab shows your real positions and can close them with reduce-only market orders behind a typed confirmation. It also lists the account's open and conditional orders on Binance, read only, with the bot each one belongs to; any other order shows "Not from this app".

### History and stats

![History and stats](assets/screenshots/history.webp)

Every closed trade and what it adds up to: net P&L, win rate (exits at the target against exits at the stop), profit factor, drawdown, average, best and worst trade, the running net P&L with the net of each day, and breakdowns by bot, exit reason and symbol, with the current and longest streaks. Every figure follows the filters (range, bot, side, exit reason) and uses the same rules as the totals elsewhere in the app. Closed DCA and Grid cycles have their own totals. Trades and skipped signals export as CSV.

### Risk and safety

![Risk and safety](assets/screenshots/risk.webp)

| Risk level | Max leverage | Max open positions | Daily stop | DCA / Grid budget cap |
|---|---|---|---|---|
| Cautious | 2x | 3 | −2% | 20% |
| Calm | 3x | 5 | −4% | 30% |
| Balanced | 5x | 8 | −6% | 40% |
| Ambitious | 10x | 12 | −10% | 60% |
| Greedy | 20x | 20 | −15% | 80% |

- **At risk now**: what every open position would book if its current stop filled (the entry once the breakeven move has armed), the room left before the daily stop and the DCA/Grid breaker, and each open position with its stop, its distance and what it would book there.
- A **daily stop** on realized losses covers TradingView and Pine positions and can close them; those bots cannot be started again until the next UTC day. DCA and Grid have their own budget cap and breaker.
- A **portfolio breaker** closes the DCA and Grid bots inside it when their combined loss reaches 15% of their budgets.
- The **BTC regime** read is shown live and gates entries.
- The **LIVE readiness** list checks everything a Live bot depends on (key, venue, account, clock, kill switch, membership) before real money.
- **Emergency** controls stop every bot and close every simulated cycle, behind a confirmation.

### Exchange key vault

![Exchange keys](assets/screenshots/accounts.webp)

API keys live in a local vault: Argon2id key derivation (64 MiB), AES-256-GCM, with the salt kept in the OS keychain, so the vault file alone cannot be opened on another machine. Secrets are wiped from memory when they go out of scope and never cross into the UI.

- **Only verified trade-only keys are accepted.** A key's real permissions are read from the exchange (Binance's signed `apiRestrictions`, and the key-info endpoints of Bybit, OKX, Bitget, Gate, BingX and Deribit); a key that can withdraw, a key the exchange cannot be asked about, and keys for exchanges without a verifier are refused.
- Renew a key in place (the old one stays until the new one is accepted), rename it, remove it.
- Change the vault password; choose auto-lock after 5 minutes to 1 month without use (12 hours by default), or never. While real money holds an open position the vault does not lock itself.
- There is no password recovery by design: a lost password means resetting the vault. A vault no password can open (its keychain salt was replaced) can be reset even while a real position is open. Any other vault can be reset only after its real positions are closed or live is switched off.
- After a reset the next key may belong to another account. A real position opened before the reset gets no exchange call from the app: no close at a stop or target cross, on a veto or a bot's Close, no partial, no breakeven move, and no close as flat when that account shows nothing. A live DCA or Grid bot that held a real position at the reset is stopped the same way. You close the position and its stop on the exchange yourself. Close in **Positions & orders** then removes the position from the app's record only: nothing is sent to the exchange, and the trade is recorded with a result of 0. For a DCA or Grid bot, Close cycle (or Close in the app only on its live panel) closes the simulated cycle at the current market price like any paper close, writes no real fill and returns the bot to Paper; nothing is sent to the exchange either.
- **14 venues.** Seven have an order path in the release build. A venue goes live only after two full runs on its exchange's test network, a small live test, and a release that switches it on. Binance has passed. Until a venue is live, its key reads the account and closes positions, and bots run paper. Settings, Exchange keys lists each venue with its state.

| Venue | Margin | Real orders today | Order path |
|---|---|---|---|
| Binance | USDT | yes | yes |
| Bybit, OKX, Bitget, Gate, BingX | USDT | no: test-network runs pending | yes (account read and closing work) |
| Hyperliquid | USDC | no: test-network runs pending | on the TESTNET build only |
| WOO X | USDT | no: not in this release | on the TESTNET build only |
| Deribit | USDC | no: it has no per-position isolated margin | yes (account read and closing work) |
| Kraken Futures | USD | no: no test network | none, price data and paper only |
| HTX, Phemex, CoinEx, Bitfinex | USDT | no | none, price data and paper only |

### Settings and account

![Settings, About](assets/screenshots/settings-about.webp)

Settings lists its sections with their current state: language and theme, which alert categories the bell shows (each says when it fires and how many are active), phone pairing and what a paired phone can and cannot do, exchange keys, and About. About shows the version and build, the update check, this installation's details with **Copy diagnostics** (no folder paths), where your data goes, the licence and how to reach us. The Account page shows what works without a ribqa.com account and, once you sign in, the membership, when the app last checked it, where the sign-in is kept, and links to profile, billing and API keys on the website.

Closing the window keeps the app and its bots running in the tray (the menu bar on macOS). Quitting while bots run asks first and lists the Paper and Live bots that will stop. Motion can be set to Full, Reduced or Off under Settings, and nothing moves when the system is set to reduce motion.

### Phone remote control

Pair a phone by QR code under Settings, Devices. The desk accepts signed, single-use, time-limited pairing and HMAC-verified messages through a relay that carries messages but cannot originate them. The mobile app itself is not published yet.

## Simulation and real orders

One build for everyone. Every bot is **Paper** or **Live**, chosen when it is made (Paper is the default) and shown on the bot from then on.

| | Paper bot | Live bot |
|---|---|---|
| Signal bots (retired) | Open positions are managed and can be closed | Open positions are managed under their exchange stop and can be closed; no new entry |
| DCA and Grid bots (futures) | Simulation | The simulation decides; the difference is mirrored as real market orders under one exchange stop |
| TradingView alerts | Simulation | Real orders, Binance USD-M futures |
| Pine bot | Simulation | Real orders, Binance USD-M futures, with the bot's own stop |
| Manual close on the exchange tab | Real reduce-only orders | Real reduce-only orders |

Real automated orders need all of these at once: a Live bot (chosen with the typed `LIVE` and the money at risk shown: margin, leverage cap, pilot), its per-session arm (the typed `LIVE` again after every restart; a Live bot comes back stopped), a Futures bot on a venue whose order path passed its test-network run (Binance), and a verified trade-only key in an unlocked vault. Pilot caps, the daily stop, the risk level's leverage cap and the kill switch apply to every Live bot. A DCA or Grid bot's first 3 Live cycles are a pilot, sized to about 100 USDT of position or to the exchange's smallest order if that is larger. Every 60 seconds the app reads each Live stop back from the exchange and places it again if it has disappeared; if that fails, it closes the position and tells you. A few minutes after a Live cycle closes, its fees and funding are read from Binance; until then the figure is marked as an estimate. **Stop new entries on all Live bots** in the top bar disarms every Live bot: nothing new opens, nothing is closed, and the stops on the exchange stay. A real position row on a Paper bot is held out of the book, so a line in a file cannot send an order. Paper and real results are never mixed.

The manual **Close position** and **Close all** on the exchange tab are the exception in every build: they send real reduce-only market orders on any of the seven venues with an order path in the release build so you can flatten an account the desk is watching. They cannot open a position or move funds, and they sit behind a typed confirmation.

Try a Live bot on the **Binance Futures testnet** first (see [Configuration](#configuration)); the top bar then shows TESTNET.

## What this is not

**Not an exchange client you log into.** There is no ribqa bot account holding your funds. The desk talks to your exchange with your own API keys, from your own machine.

**Not a signal service with a track record to sell you.** This repository makes no win-rate claim; see [Honesty](#honesty).

**Not tested in the field with real money.** The simulation path has been exercised end to end; the live order path has been reviewed, unit-tested and run on the Binance futures testnet. Treat every build as software that has not met a real market day with your money. If you point it at an exchange key, point it at one that can lose nothing you mind losing.

**Not independently audited.** It has been through internal adversarial reviews; the defects that could move money were fixed before publication. It handles exchange credentials: read the vault code before you trust it with a key that can trade.

## Honesty

The signal system this desk followed until signals were retired on 3 Nov 2026 was measured on its own history, and the measurements are not flattering. They are published here because a reader will find them anyway.

**Entry selection carries no measurable information.** Three independent tests found nothing:

| Test | What it asks | Result |
|---|---|---|
| AUC | Does the score separate winners from losers? | **0.496** (0.5 = coin flip) |
| Information coefficient | Does the score rank one signal above another? | **−0.002** |
| Drift-aware placebo | Does entry *timing* beat a random entry on the same tape? | **−1.6pp** |

The placebo test is the most direct: 1,335 real signals against 6,581 random-timed entries on the same symbols and the same geometry. Ours won 47.9% of the time, random timing won 49.5%.

**The published win rate is mostly geometry and drift, not selection.** At a 2.5×ATR stop and the target used, a driftless entry earns roughly 62% by the barrier law alone. Any headline number has to be read against that baseline, not against 50%.

**The one positive result is position management, not entry.** Managing an open position measured better than not managing it. That is what this desk implements.

**Failures are real and visible.** Wins land near +2.3%, losses near −3.8%. A run of stop-outs is the expected behaviour of a system with no entry edge, not a malfunction.

## Download

Installers are on the [Releases](https://github.com/ribqaproduct-creator/ribqa-bot/releases) page and on [ribqa.com/edge](https://ribqa.com/edge), which also has a screen-by-screen user guide. It is one build for everyone: every bot starts as Paper, and Live is chosen per bot as described above. Each release lists the SHA-256 of its files.

- **Windows 10 or 11, 64-bit.** The installer is not Authenticode-signed yet. Windows SmartScreen shows a warning: choose **More info**, then **Run anyway**.
- **macOS 13 or later**, one universal build for Apple Silicon and Intel Macs, signed with an Apple Developer ID and notarized. Open the DMG and drag ribqa bot to Applications.
- Updates install from inside the app. It checks the feed at launch and every 6 hours, and **Settings → About** has a manual check. An update installs only if its signature matches the public key built into the app. On Windows, 0.2.0 and later update themselves; 0.1.0 needs one manual install. On macOS, 0.4.0 and later update themselves. The TESTNET build never reads the public feed.

## Build

Requirements:

- **Node.js** 22.12 or later (the CI uses 24) and npm
- **Rust** 1.90 or later and Cargo: https://rustup.rs (release builds use 1.97)
- **Tauri prerequisites:** https://tauri.app/start/prerequisites (on Windows: Microsoft C++ Build Tools and WebView2, bundled on Windows 11; on macOS: Xcode Command Line Tools)

```bash
npm ci
```

Run the desktop app in development:

```bash
npm run tauri dev
```

The front end alone, in a browser, on sample data:

```bash
npm run dev
```

Then open `http://localhost:1420/?shot=dashboard` (other screens: `bots`, `dca-new`, `grid-new`, `presets`, `backtest-report`, `guide`, `positions`, `risk`, `accounts`).

Production bundle (the one build; every bot starts on paper):

```bash
npm run tauri:release
```

`tauri:release` wraps `tauri build` and keeps the build machine's home folder out of the binary. The Windows bundle also writes signed updater files (`createUpdaterArtifacts` in `src-tauri/tauri.conf.json`), so a release build needs an updater private key in `TAURI_SIGNING_PRIVATE_KEY`. A fork that ships its own builds makes its own key pair with `npm run tauri signer generate` and puts its public key in `tauri.conf.json`. On a Mac, `scripts/build-macos.sh` builds, signs and notarizes the macOS app; run it with `--unsigned` for a local test build without an Apple Developer ID.

Tests:

```bash
npm test
```

```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

## Configuration

These are process environment variables (see `.env.example`); the app does not read a `.env` file itself.

```
ALEPH_EDGE_API_BASE              which ribqa.com deployment to talk to (default https://ribqa.com)
ALEPH_EDGE_RELAY_URL             phone relay; leave empty to derive it from the API base
ALEPH_EDGE_BINANCE_FUTURES_BASE  production (default), https://demo-fapi.binance.com or the older https://testnet.binancefuture.com; anything else falls back to production (a TESTNET build defaults to demo-fapi and never takes production)
ALEPH_EDGE_VAULT_IDLE_MINUTES    default auto-lock, 1-1440; the choice made in Settings overrides it
```

The front end carries no host at all; it asks the Rust core for every endpoint. The CSP and the update public key are pinned in `src-tauri/tauri.conf.json`.

## Security surfaces

If you are reading this repository with an attacker's eye, these are the places worth your time:

**The vault** (`src-tauri/src/vault/`): key derivation, on-disk format, how long plaintext stays in memory, the password change and key renewal paths, and the permission check that refuses withdraw-enabled keys.

**The pairing protocol** (`crates/aleph-link`, `crates/aleph-desk-link`): HMAC verification, replay protection, TTL enforcement and whether the single-use claim holds. The phone half lives in the mobile app, which is not published yet.

**The relay trust boundary:** the relay is supposed to carry messages, not originate them. Assume you own the relay: what can you do?

**The automated-trading gate:** `live_trading_allowed()` in `src-tauri/src/bot/engine/live.rs`, `bot_set_live` in `src-tauri/src/bot/commands.rs` and `strategy_set_live` / `strategy_create_live` / `strategy_arm_live` in `src-tauri/src/bot/strategy_live.rs`. Try to reach an automated order without a Live bot, its per-session typed arm, a Futures bot on Binance and a verified trade-only key.

**The TradingView path** (`src-tauri/src/tvlink/`, `src-tauri/src/bot/engine/tv_trade.rs`): an alert body comes from the internet. Try to make one alert trade twice, trade on a Paper bot, or get past the passphrase, duplicate or price guard.

**The Assistant** (`src-tauri/src/assistant/`): try to make it start a bot, send an order or reveal the OpenRouter key, through the prompt or through a news title it reads.

**The manual close commands:** `exchange_close_position` and `exchange_close_all` in `src-tauri/src/exchange/commands.rs` send real orders by design. Anything able to run script in the webview could invoke them while the vault is unlocked. If you find a way to reach them without the user pressing the button, tell us.

Report security issues to <support@ribqa.com> with "security" in the subject, and give us a chance to fix them before publishing.

## Project layout

```
src/                      React front end (pages, components, i18n in 9 languages, in-app guide and FAQ)
src-tauri/src/bot/        position bots (TradingView, Pine, retired signal bots), DCA/Grid strategy engine, backtest
src-tauri/src/vault/      encrypted key vault
src-tauri/src/exchange/   Binance client and the venue layer for the other 13 venues (prices, signed account, orders)
src-tauri/src/signal/     the retired signal stream: vetoes for positions the signal bots still hold
src-tauri/src/membership/ sign-in and session refresh against ribqa.com
crates/aleph-link         pairing and message protocol (shared)
crates/aleph-desk-link    desk side of the phone link
```

## Licence

[PolyForm Perimeter 1.0.1](LICENSE). ribqa bot is source-available, which is not the same as open source under the OSI definition.

In plain words: use it, change it, run it on your own account, keep your changes private or publish them. The one thing the licence does not allow is using it to offer a product that competes with this one, including for free. If you want that, ask: <dev@ribqa.com>.

## Contact

Questions and ideas: [community.ribqa.com](https://community.ribqa.com). Private matters: <support@ribqa.com>.
