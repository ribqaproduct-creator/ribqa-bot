# Venue dry run

This page covers the ten venues in the 0.4.1 plan, plus Deribit, which keeps its order code but cannot go live. Facts about the exchanges were checked against their own docs on 15 and 16 Dec 2026; each row says where an answer is still open.

## The rule for real money

A venue reaches real money in four steps:

1. The owner makes a demo or testnet account and a trade-only key on it (no withdraw, no transfer).
2. Two runs of the testnet check pass with 10/10 steps, on two different days. The check is the "Run testnet check" button in Settings, Exchange keys, Venues, on the TESTNET build; the developer harness below runs the same venues from `cargo`. Keep both `.txt` summaries.
3. The owner places a small live test on the real account: minimum size, 1x, isolated, with the stop visible on the exchange's website.
4. The venue id is added to `DRY_RUN_PASSED` in `src-tauri/src/exchange/orders.rs`, in its own commit. Today the list holds `binance` alone.

Until then the release build refuses to switch real money on for that venue (`liveVenueNotDryRun`). Its key still reads the account and closes positions, and bots run paper. Hyperliquid and WOO X go further: their order path exists only on the TESTNET build or with `ALEPH_EDGE_VENUE_SANDBOX=1` (`caps::TESTNET_ONLY`). The release build shows them as paper venues and takes no key for them.

## Status

| Venue | Margin coin | Stop triggers on | 0.4.1 status |
|---|---|---|---|
| Binance | USDT | last price | live (passed 5 Oct 2026) |
| Bybit | USDT | last price | testnet runs pending |
| OKX | USDT | last price | demo runs pending |
| Bitget | USDT | last price | demo runs pending |
| Gate | USDT | last price | testnet runs pending |
| BingX | USDT | last price | VST demo runs pending |
| Hyperliquid | USDC | mark price (the only trigger Hyperliquid offers) | testnet runs pending; order path on the TESTNET build only |
| WOO X | USDT | last price (the only trigger WOO X offers) | not in this release: paper only on the release build; order code kept for the TESTNET build |
| Kraken Futures | USD | none (no order path) | paper only: no test network |
| Deribit (not one of the ten) | USDC | last price | cannot go live: no per-position isolated margin |

The stop trigger column comes from `caps.rs` (`TriggerPrice`). The live state in the app's Venues table comes from the same file (`LiveState`), so the table and this page should agree. If they do not, the code is right and this page is stale.

Kraken Futures. The public futures demo is gone: demo-futures.kraken.com redirects to a marketing page, and Kraken's docs say derivatives share the UAT test environment with spot, given on request through an account manager. The owner has asked Kraken for access. Until a test environment exists, Kraken Futures has no order path and takes no key.

## Developer harness (one run per venue)

The harness is the ignored test `testnet_dry_run` in `src-tauri/src/exchange/testnet_tests.rs`. Binance sends to its futures demo; every other venue runs with `ALEPH_EDGE_VENUE_SANDBOX=1`, which the test sets itself before the first client exists. Any other host is refused, so nothing goes to production. `cargo test --lib dry_run_plan -- --nocapture` prints the in-app check's plan from the code.

Run from `src-tauri/`. Use a bash shell (Git Bash):

```bash
ALEPH_TESTNET_VENUE=<venue id> ALEPH_TESTNET_KEY=... ALEPH_TESTNET_SECRET=... [ALEPH_TESTNET_PASSPHRASE=...] \
  cargo test --lib testnet_dry_run -- --ignored --nocapture
```

| Variable | Needed for | Value |
|---|---|---|
| `ALEPH_TESTNET_VENUE` | all | a venue id from the table below |
| `ALEPH_TESTNET_KEY` | all | test-network API key |
| `ALEPH_TESTNET_SECRET` | all | test-network API secret |
| `ALEPH_TESTNET_PASSPHRASE` | OKX, Bitget | the passphrase set when the key was created |

On Hyperliquid, `ALEPH_TESTNET_KEY` is the testnet account's wallet address and `ALEPH_TESTNET_SECRET` is the private key of an API wallet that account authorized on the testnet site.

Never put these values in a file in the repository or in shell history that is synced. Without a key the test prints `skipped` and passes.

## Test networks and keys

| Venue id | Test network | How to get the account and key | Key permissions |
|---|---|---|---|
| `binance` | Futures demo (demo-fapi.binance.com; the older testnet.binancefuture.com is still accepted) | already verified | n/a |
| `bybit` | testnet (api-testnet.bybit.com), or Demo trading (api-demo.bybit.com) with `ALEPH_EDGE_BYBIT_DEMO=1` | testnet.bybit.com is a separate account with test USDT from its faucet. Demo trading uses the bybit.com login: switch to Demo and make the key there. KYC for either: not stated in Bybit's docs | under Contract, Orders and Positions only; every Wallet permission off. A key with no IP bound expires after 90 days |
| `okx` | demo trading (openapi.okx.com or www.okx.com with `x-simulated-trading: 1`, native client) | okx.com (global), or my.okx.com (EEA; TESTNET build only, requests go to eea.okx.com, pick "my.okx.com (EEA)" in the key form) → Trade → Demo trading → Personal center → Demo Trading API. Demo is exempt from the KYC 2 rule; live needs KYC 2 | Read and Trade; Withdraw off. Note the passphrase exactly as typed. Trade permission also allows transfers between the user's own OKX accounts. Demo keys do not expire; a live trade key with no IP expires after 14 days unused |
| `bitget` | demo trading (demo API key, `paptrading: 1` header, product type USDT-FUTURES) | bitget.com → switch to Demo mode → Personal Center → API Key Management → create a Demo API Key. Bitget's demo page says KYC is needed | Read and Trade for futures; Transfer and Withdraw off. Passphrase required |
| `gate` | testnet (api-testnet.gateapi.io) | gate.com → API Management → new APIv4 key with account type "Testnet". Making any key needs account verification, 2FA and a fund password. Real keys do not work on the testnet | read and write on perpetual futures; Wallet and Withdrawal off; sub-accounts off. A key with no IP bound is valid for 90 days |
| `bingx` | VST demo (open-api-vst.bingx.com) | the same bingx.com account; virtual USDT from the VST faucet. KYC: not stated | Read and Perpetual Futures Trading; Withdraw, Universal Transfer and sub-account internal transfer off |
| `hyperliquid` | testnet (api.hyperliquid-testnet.xyz) | the testnet faucet (app.hyperliquid-testnet.xyz/drip) pays 1,000 mock USDC only to an address that has already deposited on mainnet from the same wallet. An email login gets different addresses on mainnet and testnet, so use a wallet extension. Then authorize an API wallet on the testnet site, named, with an expiry. No KYC | the API wallet's private key and the account's wallet address. Never the main wallet's key: the app refuses it |
| `woo` | staging (api.staging.woox.io) | staging site, separate account. Where staging keys are made is not documented. Out of the 0.4.1 target | Read and Trade; Withdraw and transfer off |
| `deribit` | testnet (test.deribit.com) | test.deribit.com, separate account → Account → API → add key | trade read-write, wallet read only (wallet read-write can withdraw and is refused) |
| `krakenfutures` | none (UAT on request through an account manager) | n/a in 0.4.1 | n/a |

Give each test account about 1,000 in test margin (USDT; USDC on Hyperliquid and Deribit).

## How the code protects a position, per venue

| Venue id | Protective stop | Breakeven move |
|---|---|---|
| `binance` | closePosition stop | quantity stop beside, old one cancelled |
| `bybit` | position stop (trading-stop, Full, last price) | in place |
| `okx` | algo, `closeFraction=1`, joint with the take-profit (one oco per position) | in place (amend-algos) |
| `bitget` | position stop-loss (`pos_loss`, last price) | in place (`modify-tpsl-order`), read back |
| `gate` | reduce-only price-triggered stop, full size, re-synced, last price (`price_type` 0) | new stop, read back, old cancelled |
| `bingx` | `STOP_MARKET` with `closePosition` and the position's `quantity` (BingX requires it), last price | new stop, read back, old cancelled |
| `hyperliquid` | `positionTpsl` market trigger of size 0, mark price | in place (`modify`, same cloid); if that does not read back, new stop, read back, old cancelled |
| `woo` | reduce-only STOP algo, full size, re-synced, last price (WOO X offers only `MARKET_PRICE`) | new stop, read back, old cancelled |
| `deribit` | reduce-only stop, full size, re-synced, last price (`trigger` last_price) | new stop, read back, old cancelled |

A "re-synced" stop is placed for the position's full size and replaced at the same level after every add or reduce the app makes. A position changed outside the app is not followed until the app's next order on that symbol.

Expected failure that is not a bug: Deribit has no per-position isolated margin, so its "isolated margin" row fails and the venue cannot go live; account read and closing still work there.

## Before a run

On the test account:

- one-way position mode (OKX "Net mode", Bitget "one-way", Gate "single", BingX one-way, WOO X ONE_WAY);
- OKX: the demo account in Futures mode;
- Bitget: a classic account. The app reads `GET /api/v3/account/settings` and refuses a Unified Trading Account (its orders use the classic v2 API);
- Bybit: the Unified account's margin mode set to Isolated by hand. It is one setting for the whole account, so the app reads it (`GET /v5/account/info`) and refuses until it is set; it never switches it;
- Gate: after each leverage call the app reads the position back and refuses one left on cross margin;
- no position and no open order on BTCUSDT and ETHUSDT (the run refuses to start otherwise and touches nothing);
- enough free margin: OKX and Gate trade whole contracts, so a leg can be larger than the 130 USDT used elsewhere.

## What each run must settle

These are the open questions the docs did not answer. Write the answer next to the run's summary.

Bybit
- Whether testnet market orders fill on the thin book. Bybit's FAQ warns they can fail or fill partly; if step 2 fails for that reason, rerun on Demo trading.
- That the Full-mode position stop counts as an open order in the gap check.
- KYC needs for testnet or Demo trading.

OKX
- Isolated SWAP in Futures mode: the docs contradict each other. A fill that reads back cross is closed and Live is refused (`okxIsolatedRefused`), so the run decides it.
- That amend-algos moves a `closeFraction=1` algo.
- Funding is read from OKX's bills but not written into the trade record yet (open decision, see `docs/okx.md`).

Bitget
- That demo orders take the normal symbol with product type USDT-FUTURES and the `paptrading` header.
- That `modify-tpsl-order` moves the `pos_loss` stop in place and keeps its id.
- Whether the owner's account is classic or Unified (UTA). A UTA account is refused.

Gate
- The answer of `GET /account/main_keys` for a testnet key: the key check reads one AccountKeyInfo object and refuses a writable wallet, sub-accounts or withdraw permission.
- `pos_margin_mode` after the leverage call (isolated read-back).
- Testnet sign-up steps.

BingX
- Whether a main-site key works on the VST host (the run's first row shows it).
- The permission names on the site, which come from BingX's API docs.
- That a `STOP_MARKET` with `closePosition` and `quantity` is accepted and closes the whole position.

Hyperliquid
- The exact `userRole` and `extraAgents` answers for an authorized API wallet, and whether an unnamed API wallet appears in `extraAgents`.
- The minimum order value ($10 comes from an error example in the docs, not a stated rule).
- That a `positionTpsl` trigger of size `0` closes the whole position and follows adds and reduces, and whether Hyperliquid cancels it when the position goes flat.
- Whether `modify` of a trigger keeps the `positionTpsl` grouping and the cloid, and whether it needs `always_place`.
- The `activeAssetData` answer and the isolated read-back after `updateLeverage`.
- That `expiresAfter` rejects a late order, and the text of a nonce rejection.
- The status of an accepted trigger order (`resting` or `waitingForTrigger`).
- Error texts beyond the docs' examples: tick size, minimum value, margin, reduce-only, IOC without a match.
- That an API wallet cannot withdraw. The docs do not state it.
- That TP/SL fire on the mark price.

More detail on Hyperliquid is in `docs/hyperliquid.md`, on OKX in `docs/okx.md`.

WOO X is out of the 0.4.1 target. If it comes back: the staging host refused TLS from the dev machine on 15 Dec, where staging keys are made is unknown, the key check's answer shape (`v3/account/credentials`) is unconfirmed, and the STOP algo sent as `triggerPrice` has not run on staging.

## What the harness checks

It prints one line per step as it goes, then a table. Every row must read PASS:

1. account read, flat start on both symbols, one-way mode
2. symbol rules (trading, lot step, tick, minimum notional), isolated margin, leverage 2x
3. market entry with the signal bot's client id, position read back
4. entry found by client id; a lost entry recognised as ours from the closed-order history (reconcile)
5. stop placed and read back live
6. breakeven move as the engine makes it on this venue (the table's last column), with the new level read back
7. market add and reduce (on re-synced venues the stop follows the new size)
8. stop cancelled by id, then reads CANCELED
9. confirmed close: account reads flat
10. cancel sweep, then no orders left
11. closed-order history holds our entry client id (FILLED) and reduce-only closes
12. Close all over BTCUSDT and ETHUSDT, each with a stop: both flat, no orders left

Whatever fails, it then flattens and sweeps both symbols. If the cleanup line reads FAIL, close what is left on the exchange's website.

The line `INFO open orders after the move` is not a pass/fail row. Write down what it says (whether a position stop counts as an open order on that venue).

## After two passing runs and the live test

Add the venue to `DRY_RUN_PASSED` (orders.rs) and to the fallback in `src/lib/venues.ts`. For Hyperliquid, also take it out of `caps::TESTNET_ONLY`. Update the tests that pin the list (`the_dry_run_list_is_binance_alone_today`, `only_binance_reads_verified_today`, `venues.test.ts`), the status table above, the README venue table and the FAQ line "Which exchanges can place real orders?" in `src/faq/`. That is a release decision: keep both runs' summaries with the release notes.
