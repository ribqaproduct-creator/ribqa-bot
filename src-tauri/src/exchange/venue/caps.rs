//! What each order venue can do, as data. The engine, the vault's key check,
//! the test-network harness and the UI all read this one table, so a venue
//! never looks more capable in one place than it is in another.
//!
//! A row here says what the CODE does on that venue. It does not say the
//! venue is safe for real money: that is `exchange::DRY_RUN_PASSED`, filled
//! only after the venue's own test-network dry run passed (a release
//! decision). Every row except Binance is "not yet verified on testnet".
//!
//! 14 venues (owner request, 22 Oct 2026; KuCoin removed 22 Dec 2026): the 9 order venues in `VENUES`
//! and the 5 price-data / paper venues in `PAPER_VENUES` (owner choice B:
//! only venues that can reach live after a testnet dry run keep an order
//! module). Hyperliquid was paper only in 0.3.22 to 0.4.0 and is back as an
//! order venue in 0.4.1 with its own signer (`venue::hyperliquid`), on the
//! testnet only (`TESTNET_ONLY`) until its dry runs pass. Two of the
//! requested names were swapped, see `SUBSTITUTIONS`.

use serde::Serialize;

/// The coin a venue's perpetuals are margined and settled in. Sentinel
/// signals are USDT pairs (`BTCUSDT`); on a USDC or USD venue the same base
/// coin's perpetual is traded, whose price differs by the USDT/USDC (or
/// USDT/USD) basis, usually well under 0.1%.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Margin {
    Usdt,
    Usdc,
    Usd,
}

impl Margin {
    pub fn code(self) -> &'static str {
        match self {
            Margin::Usdt => "USDT",
            Margin::Usdc => "USDC",
            Margin::Usd => "USD",
        }
    }
}

/// How the protective stop closes the position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StopKind {
    /// Binance `closePosition`: the venue closes whatever is open when it
    /// fires, so adds and partial closes need nothing.
    ClosesPosition,
    /// The venue has no position-closing stop the adapter can place on its
    /// own: a reduce-only stop-market for the full size. Every add or reduce
    /// the app makes re-syncs it to the new size (`resync_stops`). A position
    /// changed outside the app is not followed until the next app order.
    ReduceOnlyFullSize,
}

/// How the breakeven move reaches the venue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StopMove {
    /// Binance: a quantity stop beside the old one, then the old cancelled.
    StopBeside,
    /// The stop's level is changed in place (Bybit slot, OKX amend).
    InPlace,
    /// A new stop at the new level is placed and read back, then the old one
    /// is cancelled. There is never a moment without a stop; for a moment
    /// there are two, both reduce-only.
    PlaceThenCancel,
}

/// What the vault stores for a key on this venue. The fields reuse the
/// credential's `api_key` / `api_secret` / `passphrase` slots (all redacted
/// in Debug), so no vault format change is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyFields {
    KeySecret,
    /// OKX, Bitget, KuCoin: the key's passphrase too.
    KeySecretPassphrase,
    /// Hyperliquid: the account's wallet address (`api_key`) and an
    /// approved API wallet's private key (`api_secret`), never the main
    /// wallet's key.
    WalletAgentKey,
}

/// How isolated margin is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Isolated {
    /// One call per symbol (`set_margin_mode`).
    SetMode,
    /// Sent with every order (OKX `tdMode`, HTX, WOO X).
    PerOrder,
    /// A leverage choice makes the position isolated (Gate).
    ViaLeverage,
    /// One setting for the whole account, which would move the user's other
    /// positions too (Bybit Unified account, `/v5/account/set-margin-mode`).
    /// The app never switches it: it reads it and refuses until the user
    /// sets Isolated on the venue's site (`CcxtVenues::account_refusal`).
    AccountSetting,
    /// The venue has no per-position isolated margin (Deribit isolates by
    /// sub-account). The isolated step refuses, so a live entry is refused
    /// there even after a dry run.
    NotOffered,
}

/// The price the venue fires our stop and take-profit on (plan 4.4). Last
/// price everywhere the venue offers it (owner decision for OKX, Binance's
/// `workingType=CONTRACT_PRICE`), so a stop fires where the chart shows it.
/// Each venue's choice is sent explicitly with the order (or is the venue's
/// only one), and a test pins the params (`generic`, `ccxt`, `okx`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TriggerPrice {
    Last,
    /// The venue fires TP/SL on its mark price and offers no choice
    /// (Hyperliquid, docs "TP/SL orders": "The mark price is used to
    /// trigger TP/SL orders", checked 15 Dec 2026).
    Mark,
}

/// How a client order id is written for the venue. The engine's ids are
/// `ae` + 32 hex (entries) or short ascii; each venue stores its own form,
/// and reconcile compares against that form (`venue_client_id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientIdForm {
    /// Letters and digits, at most 32 (OKX's limit; Bybit and most others
    /// accept it unchanged).
    Alnum32,
    /// Gate: `t-` + at most 28 letters and digits.
    GatePrefixed,
    /// WOO X: an integer. 44 bits of a stable hash (well inside its field).
    Numeric44,
    /// Hyperliquid's cloid: `0x` + 32 hex (`hyperliquid::cloid_for`).
    Hex128,
}

/// One venue's row.
#[derive(Debug, Clone, Copy)]
pub struct VenueCaps {
    pub id: &'static str,
    /// Display name; the catalog carries the same one (tested).
    #[cfg_attr(not(test), allow(dead_code))]
    pub name: &'static str,
    pub margin: Margin,
    pub stop: StopKind,
    pub stop_move: StopMove,
    /// A take-profit order can be placed (the same mechanism as the stop).
    pub take_profit: bool,
    /// Stop and take-profit are ONE order (OKX: one full-position TP/SL
    /// algo per position, 51088). The entry places them together
    /// (`ExchangeManager::place_protection_pair`); a take-profit alone is
    /// never placed beside the stop.
    pub joint_tpsl: bool,
    pub key_fields: KeyFields,
    pub isolated: Isolated,
    /// Hedge (two-sided) mode is read and refused. False: the venue has
    /// one-way positions only.
    pub hedge_mode_exists: bool,
    pub client_id: ClientIdForm,
    /// What the stop and take-profit trigger on, as the code sends it.
    pub trigger: TriggerPrice,
    /// The test network ccxt reaches with `ALEPH_EDGE_VENUE_SANDBOX=1`, as a
    /// short description; None where the venue has none.
    pub testnet: Option<&'static str>,
}

const fn row(id: &'static str, name: &'static str) -> VenueCaps {
    VenueCaps {
        id,
        name,
        margin: Margin::Usdt,
        stop: StopKind::ReduceOnlyFullSize,
        stop_move: StopMove::PlaceThenCancel,
        take_profit: true,
        joint_tpsl: false,
        key_fields: KeyFields::KeySecret,
        isolated: Isolated::SetMode,
        hedge_mode_exists: true,
        client_id: ClientIdForm::Alnum32,
        trigger: TriggerPrice::Last,
        testnet: None,
    }
}

/// Every order venue, Binance first. Order = display order.
pub const VENUES: [VenueCaps; 9] = [
    VenueCaps {
        stop: StopKind::ClosesPosition,
        stop_move: StopMove::StopBeside,
        testnet: Some("Binance Futures demo (demo-fapi.binance.com)"),
        ..row("binance", "Binance")
    },
    VenueCaps {
        stop: StopKind::ClosesPosition,
        stop_move: StopMove::InPlace,
        isolated: Isolated::AccountSetting,
        testnet: Some("Bybit testnet (api-testnet.bybit.com) or Demo trading (api-demo.bybit.com, ALEPH_EDGE_BYBIT_DEMO=1)"),
        ..row("bybit", "Bybit")
    },
    VenueCaps {
        stop: StopKind::ClosesPosition,
        stop_move: StopMove::InPlace,
        joint_tpsl: true,
        key_fields: KeyFields::KeySecretPassphrase,
        isolated: Isolated::PerOrder,
        testnet: Some("OKX demo trading (same host, x-simulated-trading: 1; native client, v0.4.0)"),
        ..row("okx", "OKX")
    },
    VenueCaps {
        // ccxt places Bitget's stopLossPrice as planType=pos_loss: the whole
        // position, no size.
        stop: StopKind::ClosesPosition,
        // modify-tpsl-order changes the pos_loss trigger in place (0.4.1).
        stop_move: StopMove::InPlace,
        key_fields: KeyFields::KeySecretPassphrase,
        // triggerType fill_price (`generic::protective_params`).
        testnet: Some("Bitget demo trading (demo API key, paptrading: 1)"),
        ..row("bitget", "Bitget")
    },
    VenueCaps {
        isolated: Isolated::ViaLeverage,
        client_id: ClientIdForm::GatePrefixed,
        // trigger.price_type 0 = last deal price (`generic::protective_params`).
        testnet: Some("Gate testnet (api-testnet.gateapi.io, testnet API key)"),
        ..row("gate", "Gate")
    },
    VenueCaps {
        // closePosition=true, with the quantity BingX requires (ccxt
        // drops its own) and workingType CONTRACT_PRICE (`generic`).
        stop: StopKind::ClosesPosition,
        testnet: Some("BingX VST demo (open-api-vst.bingx.com)"),
        ..row("bingx", "BingX")
    },
    VenueCaps {
        isolated: Isolated::PerOrder,
        client_id: ClientIdForm::Numeric44,
        // The app sends no triggerPriceType (ccxt 4.5.85 neither): WOO X's
        // algo order "currently only support MARKET_PRICE (i.e. last
        // price)", developer.woox.io post_algo_order, checked 15 Dec 2026.
        testnet: Some("WOO X staging (api.staging.woox.io)"),
        ..row("woo", "WOO X")
    },
    VenueCaps {
        margin: Margin::Usdc,
        // trigger last_price (`generic::protective_params`).
        isolated: Isolated::NotOffered,
        hedge_mode_exists: false,
        testnet: Some("Deribit testnet (test.deribit.com)"),
        ..row("deribit", "Deribit")
    },
    VenueCaps {
        margin: Margin::Usdc,
        // A positionTpsl trigger of size 0: the whole position.
        stop: StopKind::ClosesPosition,
        // `modify` keeps the cloid; place-then-cancel if it does not read back.
        stop_move: StopMove::InPlace,
        key_fields: KeyFields::WalletAgentKey,
        // updateLeverage with isCross false.
        isolated: Isolated::ViaLeverage,
        hedge_mode_exists: false,
        client_id: ClientIdForm::Hex128,
        trigger: TriggerPrice::Mark,
        testnet: Some("Hyperliquid testnet (api.hyperliquid-testnet.xyz; own signer, v0.4.1)"),
        ..row("hyperliquid", "Hyperliquid")
    },
];

/// Order venues whose order path exists only against the test network
/// (TESTNET build or `ALEPH_EDGE_VENUE_SANDBOX=1`). Elsewhere they show and
/// behave as price data / paper only: no key, no account read, no order.
/// Hyperliquid until its two dry runs pass; WOO X because it is not in the
/// 0.4.1 live target (`NOT_IN_RELEASE`).
pub const TESTNET_ONLY: [&str; 2] = ["hyperliquid", "woo"];

/// `TESTNET_ONLY` venues the owner took out of this release's live target
/// (WOO X, 16 Dec 2026). Outside the test network they read
/// `LiveState::NotInRelease`, so the table does not suggest a pending check.
pub const NOT_IN_RELEASE: [&str; 1] = ["woo"];

pub fn testnet_only(id: &str) -> bool {
    TESTNET_ONLY.contains(&id)
}

/// The requested venues kept as price data and paper trading only: no order
/// module, no key. Their prices come from the plain REST tickers in
/// `providers::CATALOG`. Why each has no order path:
/// - HTX, Bitfinex: no test network, so no dry run, so never live;
/// - Phemex, CoinEx: no API answer shows that a key is trade-only;
/// - Kraken Futures: that answer is outside ccxt, and its perpetuals are
///   USD-margined.
///
/// Hyperliquid (`TESTNET_ONLY`) is shown as one of these outside the test
/// network (`view_of_in`).
pub const PAPER_VENUES: [(&str, &str, Margin); 5] = [
    ("htx", "HTX", Margin::Usdt),
    ("phemex", "Phemex", Margin::Usdt),
    ("coinex", "CoinEx", Margin::Usdt),
    ("krakenfutures", "Kraken Futures", Margin::Usd),
    ("bitfinex", "Bitfinex", Margin::Usdt),
];

pub fn paper_venue(id: &str) -> Option<(&'static str, &'static str, Margin)> {
    PAPER_VENUES.iter().copied().find(|v| v.0 == id)
}

/// Requested venues that were swapped, and why (README, report).
#[cfg_attr(not(test), allow(dead_code))]
pub const SUBSTITUTIONS: [(&str, &str, &str); 2] = [
    (
        "mexc",
        "deribit",
        "MEXC opens futures order placement by API only after KYB review (institutions); retail keys cannot place futures orders",
    ),
    ("bitmart", "bitfinex", "BitMart is not in the ccxt 4.5.85 Rust crate (no feature flag to enable)"),
];

/// Bybit: the position has ONE stop slot. A new stop overwrites it and a
/// cancel of any id writes "0" into it, so a superseded stop id must never
/// be cancelled: that would delete the stop that replaced it. Which id
/// wrote the slot is kept in the app database (`venue::bybit_slots`, 0.4.1)
/// and a cancel clears the slot only while it reads at that id's trigger;
/// the live mirror still moves the slot in place and drops a superseded id
/// without a call (`strategy_live::keep_stop`).
pub fn one_stop_slot(id: &str) -> bool {
    id == "bybit"
}

pub fn caps(id: &str) -> Option<&'static VenueCaps> {
    VENUES.iter().find(|v| v.id == id)
}

/// `BTCUSDT` → the venue's unified perpetual symbol (`BTC/USDT:USDT`,
/// `BTC/USDC:USDC`, `BTC/USD:USD`). None for anything not a USDT pair.
pub fn unified_symbol_for(margin: Margin, id: &str) -> Option<String> {
    let base = id.strip_suffix("USDT")?;
    let m = margin.code();
    (!base.is_empty()).then(|| format!("{base}/{m}:{m}"))
}

/// FNV-1a 64 of `s` (stable across runs and builds).
fn fnv64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// The client id `id` is stored under on a venue of this form. Stable, and
/// idempotent (`f(f(x)) == f(x)`): ccxt or reconcile may map an id twice.
pub fn client_id_for(form: ClientIdForm, id: &str) -> String {
    let alnum = |n: usize| -> String { id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { 'x' }).take(n).collect() };
    match form {
        ClientIdForm::Alnum32 => alnum(32),
        ClientIdForm::GatePrefixed => {
            if let Some(rest) = id.strip_prefix("t-") {
                return format!("t-{}", rest.chars().filter(char::is_ascii_alphanumeric).take(28).collect::<String>());
            }
            format!("t-{}", alnum(28))
        }
        ClientIdForm::Hex128 => super::hyperliquid::cloid_for(id),
        ClientIdForm::Numeric44 => {
            if !id.is_empty() && id.len() <= 14 && id.chars().all(|c| c.is_ascii_digit()) {
                return id.to_string();
            }
            ((fnv64(id) >> 20) % (1u64 << 44)).max(1).to_string()
        }
    }
}

/// Where a venue stands for real money, for the UI and README.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LiveState {
    /// The order path passed the venue's test-network dry run.
    Verified,
    /// Order path and key check exist; the dry run has not run yet. Paper,
    /// account read and closing work; live entries are refused.
    NotVerified,
    /// No order path (`PAPER_VENUES`): price data and paper trading only.
    PaperOnly,
    /// Price data and paper only because the venue has no test network to
    /// run the dry run on (`NO_TEST_NETWORK`), so no order path can be
    /// verified there.
    NoTestNetwork,
    /// Price data and paper only in this release (`NOT_IN_RELEASE`): the
    /// order code exists on the TESTNET build, but the venue is not planned
    /// for live in this release.
    NotInRelease,
}

/// Paper venues whose missing order path is the missing test network
/// (plan 0.4.1, section 3): Kraken shut its futures demo (UAT only through
/// an account manager).
pub const NO_TEST_NETWORK: [&str; 1] = ["krakenfutures"];

/// What an order venue can do, for the UI (None on a paper venue).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderView {
    pub key_fields: KeyFields,
    pub stop: StopKind,
    pub stop_move: StopMove,
    pub isolated: Isolated,
    pub trigger: TriggerPrice,
    pub testnet: bool,
}

/// The secret-free venue view sent to the UI with the catalog.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VenueView {
    pub margin: &'static str,
    pub live: LiveState,
    pub orders: Option<OrderView>,
}

pub fn live_state(c: &VenueCaps, dry_run_passed: &[&str]) -> LiveState {
    if dry_run_passed.contains(&c.id) {
        LiveState::Verified
    } else {
        LiveState::NotVerified
    }
}

/// The view of venue `id`: an order venue, a paper venue, or None for an
/// exchange outside the 15 (MEXC, the regional spot exchanges).
pub fn view_of(id: &str, dry_run_passed: &[&str]) -> Option<VenueView> {
    view_of_in(id, dry_run_passed, super::ccxt::sandbox_from_env())
}

/// `view_of` with the sandbox switch passed in (pure): a `TESTNET_ONLY`
/// venue reads paper only outside the test network.
pub fn view_of_in(id: &str, dry_run_passed: &[&str], sandbox: bool) -> Option<VenueView> {
    if let Some(c) = caps(id) {
        if testnet_only(id) && !sandbox {
            let live = if NOT_IN_RELEASE.contains(&id) { LiveState::NotInRelease } else { LiveState::PaperOnly };
            return Some(VenueView { margin: c.margin.code(), live, orders: None });
        }
        return Some(VenueView {
            margin: c.margin.code(),
            live: live_state(c, dry_run_passed),
            orders: Some(OrderView {
                key_fields: c.key_fields,
                stop: c.stop,
                stop_move: c.stop_move,
                isolated: c.isolated,
                trigger: c.trigger,
                testnet: c.testnet.is_some(),
            }),
        });
    }
    paper_venue(id).map(|(id, _, margin)| VenueView {
        margin: margin.code(),
        live: if NO_TEST_NETWORK.contains(&id) { LiveState::NoTestNetwork } else { LiveState::PaperOnly },
        orders: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fourteen_venues_nine_with_an_order_path() {
        assert_eq!(VENUES.len(), 9);
        assert_eq!(VENUES[0].id, "binance");
        let mut ids: Vec<_> = VENUES.iter().map(|v| v.id).chain(PAPER_VENUES.iter().map(|v| v.0)).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 14, "no venue is both");
        for (from, to, why) in SUBSTITUTIONS {
            assert!(caps(from).is_none() && paper_venue(from).is_none(), "{from} was swapped out");
            assert!(caps(to).is_some() || paper_venue(to).is_some(), "{to} is in");
            assert!(!why.is_empty());
        }
        // Every order venue can reach live: it has a test network for its dry run.
        for v in VENUES {
            assert!(v.testnet.is_some(), "{}", v.id);
        }
    }

    #[test]
    fn only_binance_reads_verified_today() {
        let passed = crate::exchange::DRY_RUN_PASSED;
        for sandbox in [false, true] {
            for v in VENUES {
                let view = view_of_in(v.id, &passed, sandbox).unwrap();
                if v.id == "hyperliquid" && !sandbox {
                    assert_eq!((view.live, view.orders.is_none()), (LiveState::PaperOnly, true));
                    continue;
                }
                if v.id == "woo" && !sandbox {
                    assert_eq!((view.live, view.orders.is_none()), (LiveState::NotInRelease, true));
                    continue;
                }
                let want = if v.id == "binance" { LiveState::Verified } else { LiveState::NotVerified };
                assert_eq!(view.live, want, "{}", v.id);
                assert!(view.orders.is_some());
            }
            for (id, _, _) in PAPER_VENUES {
                let p = view_of_in(id, &passed, sandbox).unwrap();
                let want = if id == "krakenfutures" { LiveState::NoTestNetwork } else { LiveState::PaperOnly };
                assert_eq!((p.live, p.orders.is_none()), (want, true), "{id}");
            }
        }
        assert!(view_of("mexc", &passed).is_none());
        assert_eq!(view_of("krakenfutures", &passed).unwrap().margin, "USD");
        // 0.4.1: Hyperliquid has its own signer, on the testnet only. WOO X
        // is out of the 0.4.1 live target: its order path is the test
        // network's alone, and the release build says so.
        assert_eq!(TESTNET_ONLY, ["hyperliquid", "woo"]);
        assert_eq!(NOT_IN_RELEASE, ["woo"]);
        assert!(NOT_IN_RELEASE.iter().all(|id| testnet_only(id)));
        assert_eq!(view_of_in("woo", &passed, true).unwrap().live, LiveState::NotVerified);
        let hl = view_of_in("hyperliquid", &passed, true).unwrap();
        assert_eq!((hl.live, hl.margin), (LiveState::NotVerified, "USDC"));
        let o = hl.orders.unwrap();
        assert_eq!((o.key_fields, o.trigger, o.isolated), (KeyFields::WalletAgentKey, TriggerPrice::Mark, Isolated::ViaLeverage));
        assert_eq!(view_of_in("hyperliquid", &passed, false).unwrap().margin, "USDC");
    }

    #[test]
    fn symbols_follow_the_margin_coin() {
        assert_eq!(unified_symbol_for(Margin::Usdt, "BTCUSDT").as_deref(), Some("BTC/USDT:USDT"));
        assert_eq!(unified_symbol_for(Margin::Usdc, "ETHUSDT").as_deref(), Some("ETH/USDC:USDC"));
        assert_eq!(unified_symbol_for(Margin::Usd, "BTCUSDT").as_deref(), Some("BTC/USD:USD"));
        assert_eq!(unified_symbol_for(Margin::Usdc, "BTCUSDC"), None);
        assert_eq!(unified_symbol_for(Margin::Usdt, "USDT"), None);
    }

    #[test]
    fn client_ids_fit_each_form_and_are_idempotent() {
        let entry = "ae5ded71932335436cba179bd2b5f8e87e";
        let ids = [entry, "aa1759700000123", "astest71759700000", "as12345678-3-2", "ap17597000001230"];
        for form in [ClientIdForm::Alnum32, ClientIdForm::GatePrefixed, ClientIdForm::Numeric44, ClientIdForm::Hex128] {
            for id in ids {
                let once = client_id_for(form, id);
                assert_eq!(client_id_for(form, &once), once, "{form:?} {id}");
                match form {
                    ClientIdForm::Alnum32 => assert!(once.len() <= 32 && once.chars().all(|c| c.is_ascii_alphanumeric())),
                    ClientIdForm::GatePrefixed => assert!(once.starts_with("t-") && once.len() <= 30),
                    ClientIdForm::Numeric44 => {
                        let n: u64 = once.parse().unwrap();
                        assert!(n > 0 && n < (1 << 44));
                    }
                    ClientIdForm::Hex128 => {
                        assert!(once.len() == 34 && once.starts_with("0x") && once[2..].chars().all(|c| c.is_ascii_hexdigit()));
                        // Never the stop (0xa7) or close (0xa8) tag.
                        assert!(once.as_bytes()[2] < b'8', "{once}");
                    }
                }
            }
        }
        // Only OKX places its stop and take-profit as one order.
        let joint: Vec<&str> = VENUES.iter().filter(|v| v.joint_tpsl).map(|v| v.id).collect();
        assert_eq!(joint, ["okx"]);
        // Plan 4.4: last price wherever the venue offers it; Hyperliquid
        // offers mark only.
        let last: Vec<&str> = VENUES.iter().filter(|v| v.trigger == TriggerPrice::Last).map(|v| v.id).collect();
        assert_eq!(last, ["binance", "bybit", "okx", "bitget", "gate", "bingx", "woo", "deribit"]);
        let mark: Vec<&str> = VENUES.iter().filter(|v| v.trigger == TriggerPrice::Mark).map(|v| v.id).collect();
        assert_eq!(mark, ["hyperliquid"]);
        // Bybit's margin mode is the user's account setting, never switched.
        assert_eq!(caps("bybit").unwrap().isolated, Isolated::AccountSetting);
        // Different ids stay different.
        assert_ne!(client_id_for(ClientIdForm::Numeric44, "aa1"), client_id_for(ClientIdForm::Numeric44, "aa2"));
    }
}
