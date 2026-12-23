//! Perpetual orders on every venue except Binance, through the official
//! ccxt crate. Binance keeps its own, testnet-verified layer
//! (`exchange/live_orders.rs`); this module answers the same questions with
//! the same types so the engine does not care which venue it talks to.
//! What each venue can do is data in `caps.rs`; the pure halves of the
//! generic path are in `generic.rs`, the key checks in `keycheck.rs`.
//!
//! Bybit keeps its own endpoint-level code below (the position-level stop
//! slot). OKX left ccxt in 0.4.1: its orders go to the native signed
//! client (`venue/okx`). The five other venues
//! (Bitget, Gate, BingX, WOO X, Deribit) run through ccxt's
//! unified methods: `generic.rs` explains the stop, its read-back and the
//! size re-sync. None of them has run on a test network yet; the live gate
//! (`exchange::DRY_RUN_PASSED`) keeps real-money entries off until each does.
//! The six price-data / paper venues (`caps::PAPER_VENUES`) have no module
//! here and no ccxt feature; Hyperliquid has its own client (0.4.1).
//!
//! Conventions shared with the Binance layer:
//! - symbols are exchange ids like `BTCUSDT`; the ccxt symbol is the
//!   venue's perpetual in its margin coin (`BTC/USDT:USDT`, `BTC/USDC:USDC`
//!   on Deribit);
//! - quantities are in the BASE coin. Venues that trade contracts
//!   (Gate…) convert every amount with the market's
//!   `contractSize` on the way in and out;
//! - order ids are i64. ccxt venues use string ids, so ids handed back are
//!   ours: a stable hash for market orders (informational) and, for the
//!   protective stop, `placed_ms * 10 + kind`, which carries what `cancel`
//!   and `status` need;
//! - a protective stop closes the WHOLE position where the venue offers it
//!   (`StopKind::ClosesPosition`), else it is a reduce-only stop for the full
//!   size, re-synced after every add or reduce the app makes.
//!   Every placement is read back; a stop the venue does not show as live is
//!   an error, so the engine never believes a position is protected when it
//!   is not;
//! - the breakeven move changes that stop IN PLACE on Bybit
//!   (`move_stop`); elsewhere a new stop is placed and read back before the
//!   old one is cancelled.
//!
//! Errors map onto `BinanceKeyCheckError` so the engine's retry / refuse
//! logic stays one code path: OrderNotFound → Rejected{-2013},
//! AuthenticationError → InvalidCredentials, rate limit → RateLimited. A
//! network failure on a read → NetworkUnavailable; on a request that changes
//! something (order, stop, cancel, leverage, margin mode) → Unknown, since
//! ccxt cannot tell "never sent" from "reply lost" (`map_sent_err`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ccxt::exchange::ExchangeRuntime;
use ccxt::exchange_generated::ExchangeBase;
use ccxt::exchanges::{
    bingx::BingxCore, bitget::BitgetCore, bybit::BybitCore, deribit::DeribitCore, gate::GateCore, woo::WooCore,
};
use ccxt::runtime::{call_typed, catch_typed};
use ccxt::types::{Market, Order, Position, Trade};
use ccxt::{Config, ExchangeError, Params, Value};

use super::bybit_slots::{self, slot_key, CancelPlan, Slot};
use super::caps::{self, client_id_for, ClientIdForm, Isolated, StopKind, VenueCaps};
use super::generic::{self, Held, Resting};
use super::keycheck::{self, KeyPerms};
use crate::exchange::model::{BinanceKeyCheckError as E, FuturesAccount, FuturesPosition};
use crate::exchange::providers::binance_fills::UserTrade;
use crate::exchange::providers::binance_requests::Side;
use crate::exchange::providers::binance_parse::{OrderFill, OrderState, RecentOrder};
use crate::exchange::providers::binance_requests::Protective;
use crate::exchange::providers::binance_rules::{close_parts, LotStep, SymbolRules};
use crate::vault::model::ExchangeCredential;

/// Venues served here (every `caps::VENUES` row but Binance and OKX, which
/// have native clients). The list is the allowlist;
/// `caps_cover_every_ccxt_venue` keeps the two in step.
pub const CCXT_VENUES: [&str; 6] = ["bybit", "bitget", "gate", "bingx", "woo", "deribit"];

pub fn is_ccxt_venue(exchange_id: &str) -> bool {
    CCXT_VENUES.contains(&exchange_id)
}

/// An RSA private key pasted as the secret. ccxt switches Bybit from HMAC to
/// RSA signing on exactly this test (`secret` contains "PRIVATE KEY"), and its
/// `rsa` crate has an unfixed timing side channel (RUSTSEC-2023-0071). Such a
/// secret is refused on every venue, so ccxt only ever signs with HMAC here.
pub fn is_rsa_secret(secret: &str) -> bool {
    secret.contains("PRIVATE KEY")
}

/// Testnet / demo endpoints for every ccxt venue: always in the TESTNET build
/// (0.4.1: before, only `ALEPH_EDGE_VENUE_SANDBOX=1` switched them, so a
/// TESTNET build started without it reached the venues' production hosts),
/// and in any build started with that variable.
pub(crate) fn sandbox_from_env() -> bool {
    crate::app::endpoints::is_testnet_build() || std::env::var("ALEPH_EDGE_VENUE_SANDBOX").is_ok_and(|v| v.trim() == "1")
}

/// Where a ccxt client sends its requests, read from the client itself after
/// the sandbox switch: every REST host it can reach, and the demo switches
/// some venues add to the same host (OKX `x-simulated-trading: 1`, Bitget
/// `PAPTRADING: 1` from `options.sandboxMode`). Secret-free.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedEndpoint {
    pub hosts: Vec<String>,
    pub simulated_header: bool,
    pub sandbox_option: bool,
    pub sandbox_flag: bool,
}

/// The test-network hosts each venue's sandbox resolves to through ccxt
/// 4.5.85 (read from the crate's `urls.test` and checked by
/// `sandbox_clients_resolve_to_test_hosts_only`), and the demo switch a
/// venue needs on top of a shared host.
fn testnet_hosts(id: &str) -> Option<(&'static [&'static str], DemoSwitch)> {
    Some(match id {
        // Testnet, or Demo trading (`ALEPH_EDGE_BYBIT_DEMO=1`): api-demo
        // with a Demo-trading key made on the mainnet site,
        // https://bybit-exchange.github.io/docs/v5/demo
        "bybit" => (&["api-testnet.bybit.com", "api-demo.bybit.com"], DemoSwitch::None),
        // OKX (native client, `venue/okx`; no ccxt client since 0.4.1): demo
        // trading is the production host with x-simulated-trading. The two
        // hosts `app::endpoints::okx_rest_base` allows, openapi.okx.com and
        // www.okx.com (ALEPH_EDGE_OKX_BASE); `OkxCore::endpoint` resolves.
        // The TESTNET build also uses the EEA host for EEA keys.
        "okx" if crate::app::endpoints::testnet_identity() => (&["openapi.okx.com", "www.okx.com", "eea.okx.com"], DemoSwitch::SimulatedHeader),
        "okx" => (&["openapi.okx.com", "www.okx.com"], DemoSwitch::SimulatedHeader),
        // Bitget demo trading is the production host with PAPTRADING: 1,
        // which ccxt adds while options.sandboxMode is on.
        "bitget" => (&["api.bitget.com"], DemoSwitch::SandboxOption),
        "gate" => (&["api-testnet.gateapi.io"], DemoSwitch::None),
        "bingx" => (&["open-api-vst.bingx.com"], DemoSwitch::None),
        "woo" => (&["api.staging.woox.io", "api-pub.staging.woox.io"], DemoSwitch::None),
        "deribit" => (&["test.deribit.com"], DemoSwitch::None),
        // Hyperliquid (native client, `venue/hyperliquid`): its own testnet
        // host; `HlCore::endpoint` resolves.
        "hyperliquid" => (&["api.hyperliquid-testnet.xyz"], DemoSwitch::None),
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DemoSwitch {
    None,
    SimulatedHeader,
    SandboxOption,
}

/// Pure: whether `e` is venue `id`'s test network and nothing else. Every
/// host must be one of its test hosts; a venue whose demo shares the
/// production host must also carry its demo switch. Err names what is wrong.
pub fn testnet_endpoint_check(id: &str, e: &ResolvedEndpoint) -> Result<(), String> {
    let (hosts, switch) = testnet_hosts(id).ok_or_else(|| format!("{id}: no test network"))?;
    if e.hosts.is_empty() {
        return Err(format!("{id}: no endpoint resolved"));
    }
    if let Some(h) = e.hosts.iter().find(|h| !hosts.contains(&h.as_str())) {
        return Err(format!("{id}: {h} is not its test network"));
    }
    if !e.sandbox_flag {
        return Err(format!("{id}: sandbox mode is off"));
    }
    match switch {
        DemoSwitch::SimulatedHeader if !e.simulated_header => Err(format!("{id}: demo header x-simulated-trading missing")),
        DemoSwitch::SandboxOption if !e.sandbox_option => Err(format!("{id}: demo switch (PAPTRADING) off")),
        _ => Ok(()),
    }
}

/// Every URL string under `v` (nested dicts of `urls.api`).
fn url_strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Str(s) => out.push(s.to_string()),
        Value::Dict(d) => d.values().for_each(|x| url_strings(x, out)),
        Value::Arr(a) => a.iter().for_each(|x| url_strings(x, out)),
        _ => {}
    }
}

/// The host of `url` with ccxt's `{hostname}` filled in.
fn host_of(url: &str, hostname: &str) -> Option<String> {
    let url = url.replace("{hostname}", hostname);
    let rest = url.split_once("://").map_or(url.as_str(), |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next()?.split(':').next()?.to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}


enum Core {
    Bybit(BybitCore),
    Bitget(BitgetCore),
    Gate(GateCore),
    Bingx(BingxCore),
    Woo(WooCore),
    Deribit(DeribitCore),
}

/// Runs the same expression on whichever core this is.
macro_rules! on {
    ($core:expr, $c:ident => $body:expr) => {
        match $core {
            Core::Bybit($c) => $body,
            Core::Bitget($c) => $body,
            Core::Gate($c) => $body,
            Core::Bingx($c) => $body,
            Core::Woo($c) => $body,
            Core::Deribit($c) => $body,
        }
    };
}

fn resolved_endpoint(core: &Core) -> ResolvedEndpoint {
    on!(core, c => {
        let x = &c.exchange;
        let hostname = text(&x.hostname).unwrap_or_default();
        let mut urls = Vec::new();
        url_strings(get(&x.urls, "api"), &mut urls);
        let mut hosts: Vec<String> = urls.iter().filter_map(|u| host_of(u, &hostname)).collect();
        hosts.sort();
        hosts.dedup();
        ResolvedEndpoint {
            hosts,
            simulated_header: text(get(&x.headers, "x-simulated-trading")).as_deref() == Some("1"),
            sandbox_option: matches!(get(&x.options, "sandboxMode"), Value::Bool(true)),
            // Bybit Demo trading is its own switch (ccxt `enableDemoTrading`).
            sandbox_flag: matches!(x.isSandboxModeEnabled, Value::Bool(true))
                || matches!(get(&x.options, "sandboxMode"), Value::Bool(true))
                || matches!(get(&x.options, "enableDemoTrading"), Value::Bool(true)),
        }
    })
}

struct Venue {
    id: &'static str,
    caps: &'static VenueCaps,
    core: Core,
    markets_loaded: bool,
}

impl Venue {
    /// The generic (ccxt unified) path: every venue but Bybit.
    fn generic(&self) -> bool {
        !matches!(self.core, Core::Bybit(_))
    }
}

/// One authenticated client per (venue, key), reused across calls so
/// markets load once and ccxt's rate limiter sees every request.
#[derive(Default)]
pub struct CcxtVenues {
    pool: Mutex<HashMap<String, Arc<tokio::sync::Mutex<Venue>>>>,
    /// Bybit: the protective id that last wrote each position stop slot,
    /// and its trigger (`bybit_slots`). Bybit has ONE stop slot per
    /// position, so a new stop overwrites the old one; the old id is gone
    /// from then on. Kept in the app database since 0.4.1 (plan 4.2).
    bybit_slots: bybit_slots::SlotStore,
    /// Generic venues: stops whose placement reply was lost, per key and
    /// symbol (`unconfirmed_key`). Settled before the next stop there is
    /// sent (`g_protect`). Memory only: an app restart forgets them, and
    /// the close sweep (`cancel_symbol_orders`) clears whatever rests.
    unconfirmed: Mutex<HashMap<String, Vec<Unconfirmed>>>,
}

/// A protective placement that was sent and whose reply was lost: it may
/// rest on the venue under our client id.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Unconfirmed {
    id: i64,
    kind: Protective,
    trigger: f64,
}

fn unconfirmed_key(api_key: &str, symbol: &str) -> String {
    format!("{api_key}:{symbol}")
}

/// Pure: protective `id` was overwritten in its Bybit slot by a later stop
/// (`current`). Cancelling it must not touch the slot: on Bybit a cancel
/// writes "0" into the slot, which would delete the NEWER stop. The live
/// mirror's move (place new, then cancel old: `keep_stop`) did exactly that
/// until 0.4.1 and left a Bybit position without a stop until the next
/// 60 s read-back.
pub fn bybit_superseded(current: Option<i64>, id: i64) -> bool {
    current.is_some_and(|c| c != id)
}

fn venue_id(id: &str) -> Option<&'static str> {
    CCXT_VENUES.iter().copied().find(|v| *v == id)
}

/// The ccxt client config for `cred`.
fn config(cred: &ExchangeCredential) -> Option<Value> {
    let mut cfg = Config::new().api_key(&cred.api_key).secret(&cred.api_secret);
    if let Some(p) = cred.passphrase.as_deref() {
        cfg = cfg.password(p);
    }
    cfg.into_option()
}

fn new_core(id: &str, cred: &ExchangeCredential) -> Option<Core> {
    if is_rsa_secret(&cred.api_secret) {
        return None;
    }
    let cfg = config(cred);
    let mut core = match id {
        "bybit" => Core::Bybit(BybitCore::new(cfg)),
        "bitget" => Core::Bitget(BitgetCore::new(cfg)),
        "gate" => Core::Gate(GateCore::new(cfg)),
        "bingx" => Core::Bingx(BingxCore::new(cfg)),
        "woo" => Core::Woo(WooCore::new(cfg)),
        "deribit" => Core::Deribit(DeribitCore::new(cfg)),
        _ => return None,
    };
    if sandbox_from_env() {
        // A venue without a test network refuses here: nothing is ever sent
        // to its production endpoints from a sandbox run.
        if caps::caps(id).is_none_or(|c| c.testnet.is_none()) {
            return None;
        }
        let switched = if id == "bybit" && bybit_demo_from_env() { enable_bybit_demo(&mut core) } else { enable_sandbox(&mut core) };
        if switched.is_err() {
            return None;
        }
        // Never a client that could reach production from a sandbox run.
        testnet_endpoint_check(id, &resolved_endpoint(&core)).ok()?;
    }
    Some(core)
}

/// Switches a client to its test network through the VENUE's own
/// `setSandboxMode` (method-call syntax picks the core's inherent override
/// before the `ExchangeBase` default). Until 0.4.1 the default was called
/// directly (`ExchangeBase::set_sandbox_mode`), which skips the overrides:
/// OKX (then still on ccxt) never got its `x-simulated-trading: 1` header
/// and Bitget never got PAPTRADING (its `urls`
/// have no test entry, so the client had no host at all).
fn enable_sandbox(core: &mut Core) -> Result<(), ExchangeError> {
    on!(core, c => catch_typed(|| c.set_sandbox_mode(Value::Bool(true))))
}

/// Bybit: Demo trading (api-demo.bybit.com) instead of testnet, in a sandbox
/// run only. The FAQ warns that testnet market orders can fail or fill
/// partly on a thin book; Demo trading mirrors the mainnet book.
fn bybit_demo_from_env() -> bool {
    std::env::var("ALEPH_EDGE_BYBIT_DEMO").is_ok_and(|v| v.trim() == "1")
}

/// ccxt's own switch (`enableDemoTrading`: `urls.api` becomes
/// `urls.demotrading`). Never together with the sandbox, which ccxt refuses.
fn enable_bybit_demo(core: &mut Core) -> Result<(), ExchangeError> {
    match core {
        Core::Bybit(c) => catch_typed(|| c.enable_demo_trading(Value::Bool(true))),
        _ => Err(ExchangeError::new("NotSupported", "demo trading is Bybit only".to_string())),
    }
}

/// The engine error venue `venue` produces for its own error `code` (a
/// numeric code or a label like Gate's `ORDER_NOT_FOUND`), classified by
/// the crate's own `exceptions` table: what a dry-run fake answers with is
/// what ccxt would hand the engine, not a guess.
#[cfg(test)]
pub(crate) fn venue_error(venue: &str, code: &str, msg: &str) -> E {
    let cred = ExchangeCredential {
        exchange_id: venue.into(),
        label: "t".into(),
        api_key: "k".into(),
        api_secret: "s".into(),
        passphrase: Some("p".into()),
        permission: crate::vault::model::CredentialPermission::TradeOnly,
        added_at: 0,
        updated_at: None,
        key_type: Default::default(),
        exchange_created_at: None,
        ip_restricted: None,
        region: None,
    };
    let core = new_core(venue, &cred).expect("client");
    let kind = on!(&core, c => {
        let ex = &c.exchange.exceptions;
        text(get(get(ex, "exact"), code)).or_else(|| text(get(get(ex, "broad"), code)))
    })
    .unwrap_or_else(|| "ExchangeError".into());
    map_err(ExchangeError::new(&kind, format!("{venue} {code} {msg}")))
}

/// ccxt error → the engine's error vocabulary.
fn map_err(e: ExchangeError) -> E {
    let kind = e.kind.as_str();
    let msg = format!("{}: {}", e.kind, e.message);
    if e.is("OrderNotFound") {
        E::Rejected { code: -2013, msg }
    } else if e.is("AuthenticationError") || e.is("PermissionDenied") || e.is("AccountSuspended") {
        E::InvalidCredentials { code: 0, msg }
    } else if e.is("RateLimitExceeded") || e.is("DDoSProtection") {
        E::RateLimited
    } else if e.is("RequestTimeout") || kind == "ExchangeNotAvailable" || kind == "OnMaintenance" {
        // A timeout may have reached the venue: the outcome is unknown.
        E::Unknown
    } else if e.is("NetworkError") {
        E::NetworkUnavailable
    } else {
        E::Rejected { code: 0, msg }
    }
}

/// ccxt error from a request that changes something on the venue: an
/// order, a stop, a cancel, the leverage or the margin mode. ccxt reports
/// every transport failure as NetworkError, so it cannot tell "never
/// connected" from "the venue got it and the reply was lost". Here any
/// such failure, and any reply that could not be read, is "outcome unknown"
/// (`E::Unknown`), never "not sent". A rate limit is still the venue's own
/// refusal. Reads keep `map_err`: a failed read changed nothing.
fn map_sent_err(e: ExchangeError) -> E {
    if e.is("RateLimitExceeded") || e.is("DDoSProtection") || e.is("InvalidNonce") {
        map_err(e)
    } else if e.is("OperationFailed") {
        E::Unknown
    } else {
        map_err(e)
    }
}

fn s(v: &str) -> Value {
    Value::from(v)
}

fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    match v {
        Value::Dict(d) => d.get(key).unwrap_or(&Value::Null),
        _ => &Value::Null,
    }
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        Value::Str(s) => s.parse().ok(),
        _ => None,
    }
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::Str(s) => Some(s.to_string()),
        Value::Int(i) => Some(i.to_string()),
        _ => None,
    }
}

/// `BTCUSDT` → `BTC/USDT:USDT` (a USDT-margined venue's perpetual).
#[cfg(test)]
pub fn unified_symbol(id: &str) -> Option<String> {
    caps::unified_symbol_for(caps::Margin::Usdt, id)
}

/// `BTC/USDT:USDT` (or `BTC/USDC:USDC`, `BTC/USD:USD`) → `BTCUSDT`: the
/// engine keys every position by the USDT signal symbol of its base coin.
pub fn exchange_symbol(unified: &str) -> String {
    match unified.split_once('/') {
        Some((base, _)) => format!("{base}USDT"),
        None => unified.to_string(),
    }
}

/// Client ids the venues accept: OKX allows letters and digits only (max
/// 32), Bybit up to 36. Deterministic, so a lookup by the
/// engine's id finds the order it sent; the `ae`/`as` prefix survives.
pub fn venue_client_id(id: &str) -> String {
    client_id_for(ClientIdForm::Alnum32, id)
}

/// The client id `id` is stored under on `venue` (its own form, `caps.rs`).
pub fn venue_client_id_on(venue: &str, id: &str) -> String {
    match caps::caps(venue) {
        Some(c) => client_id_for(c.client_id, id),
        None => venue_client_id(id),
    }
}

/// Bybit v5 position list → hedge mode: any row on positionIdx 1 or 2.
/// None when the answer has no list to judge from.
pub fn bybit_hedged(r: &Value) -> Option<bool> {
    match get(get(r, "result"), "list") {
        Value::Arr(rows) if !rows.is_empty() => Some(rows.iter().any(|row| num(get(row, "positionIdx")).is_some_and(|i| i != 0.0))),
        _ => None,
    }
}

/// The app's own code (not a venue's) for an account that fails a
/// read-only setup check; `msg` is the i18n key the user sees
/// (`errors.<key>`), which says what to change on the venue's site.
pub const CODE_ACCOUNT_SETUP: i64 = -9201;

/// Every key `account_refusal` can give (all in `errors.*`,
/// `strategy.notes.*` and `preflight.codes.*`, nine locales).
pub const ACCOUNT_SETUP_KEYS: [&str; 5] =
    ["bybitNeedsIsolatedMargin", "bybitClassicAccount", "bitgetUnifiedAccount", "bitgetAccountSwitching", "gateNotIsolated"];

pub fn account_setup_refused(key: &str) -> E {
    E::Rejected { code: CODE_ACCOUNT_SETUP, msg: key.to_string() }
}

/// Pure: Bybit `GET /v5/account/info` -> the refusal for an account the app
/// cannot trade on with isolated margin, None when it can. `marginMode`:
/// ISOLATED_MARGIN, REGULAR_MARGIN (cross) or PORTFOLIO_MARGIN, set for the
/// whole Unified account; `unifiedMarginStatus` 1 = classic account,
/// https://bybit-exchange.github.io/docs/v5/account/account-info .
/// Err: the answer carries no margin mode (unreadable, never "ready").
pub fn bybit_account_refusal(r: &Value) -> Result<Option<&'static str>, ()> {
    let res = get(r, "result");
    if num(get(res, "unifiedMarginStatus")) == Some(1.0) {
        return Ok(Some("bybitClassicAccount"));
    }
    match text(get(res, "marginMode")).as_deref() {
        Some("ISOLATED_MARGIN") => Ok(None),
        Some("REGULAR_MARGIN" | "PORTFOLIO_MARGIN") => Ok(Some("bybitNeedsIsolatedMargin")),
        _ => Err(()),
    }
}

/// Pure: Bitget `GET /api/v3/account/settings` -> the refusal for an
/// account the app cannot trade on. The app (through ccxt 4.5.85) uses
/// Bitget's classic v2 futures API; Bitget calls the classic account
/// "maintenance mode" and recommends the Unified Trading Account, whose
/// `accountMode` is unified, hybrid, upgrading or switching,
/// https://www.bitget.com/docs/catalog/account/account-settings .
/// Err: no account mode in the answer (unreadable, never "ready").
pub fn bitget_account_refusal(r: &Value) -> Result<Option<&'static str>, ()> {
    match text(get(get(r, "data"), "accountMode")).map(|m| m.to_ascii_lowercase()).as_deref() {
        Some("classic") => Ok(None),
        Some("unified" | "hybrid") => Ok(Some("bitgetUnifiedAccount")),
        Some("upgrading" | "switching") => Ok(Some("bitgetAccountSwitching")),
        _ => Err(()),
    }
}

/// Pure: Gate's answer to `POST /futures/usdt/positions/{contract}/leverage`
/// (the Position; a list in dual mode) -> whether the position is now
/// isolated. Gate isolates through a leverage above 0 (0 = cross); newer
/// answers also carry `pos_margin_mode` isolated / cross, which decides when
/// present. None: neither field readable.
/// https://www.gate.com/docs/developers/apiv4/en/#update-position-leverage
pub fn gate_leverage_isolated(r: &Value) -> Option<bool> {
    let pos = match r {
        Value::Arr(a) => a.first()?,
        v => v,
    };
    match text(get(pos, "pos_margin_mode")).map(|m| m.to_ascii_lowercase()).as_deref() {
        Some("isolated") => return Some(true),
        Some("cross") => return Some(false),
        _ => {}
    }
    num(get(pos, "leverage")).map(|l| l > 0.0)
}

/// Bitget's answer to a Unified-account call from a classic account:
/// 25245 "not the unified account mode",
/// https://www.bitget.com/docs/uta/error-code/restapi
pub fn bitget_not_unified(message: &str) -> bool {
    message.contains("25245")
}

/// A price as the venue reads it: printed at the tick's decimals, so a
/// quantized float (0.30000000000000004) is sent as the exact decimal.
pub fn price_text(price: f64, tick: f64) -> String {
    if tick > 0.0 {
        format!("{price:.*}", step_decimals(tick))
    } else {
        price.to_string()
    }
}

/// The price Bybit triggers our stop and take-profit on: last price, like
/// Binance (`workingType=CONTRACT_PRICE`) and native OKX (plan 4.4;
/// `caps::TriggerPrice`). `slTriggerBy` / `tpTriggerBy` take LastPrice,
/// IndexPrice or MarkPrice,
/// https://bybit-exchange.github.io/docs/v5/position/trading-stop
pub const BYBIT_TRIGGER_BY: &str = "LastPrice";

/// Bybit v5 trading-stop body that writes the one-way position's stop
/// (`stop`) or take-profit slot at `px`, printed at the tick (`price_text`):
/// tpslMode Full (whole position, market on trigger), positionIdx 0.
/// A second call in Full mode modifies the slot in place; "0" cancels it.
/// https://bybit-exchange.github.io/docs/v5/position/trading-stop
pub fn bybit_slot_params(venue_symbol: &str, stop: bool, px: &str) -> Params {
    let p = Params::new()
        .with_str("category", "linear")
        .with_str("symbol", venue_symbol)
        .with_str("tpslMode", "Full")
        .with_int("positionIdx", 0);
    if stop {
        p.with_str("stopLoss", px).with_str("slTriggerBy", BYBIT_TRIGGER_BY)
    } else {
        p.with_str("takeProfit", px).with_str("tpTriggerBy", BYBIT_TRIGGER_BY)
    }
}

/// Bybit v5 trading-stop body that moves the one-way position's stop slot to
/// `px` (last price trigger, whole position).
pub fn bybit_move_stop_params(venue_symbol: &str, px: &str) -> Params {
    bybit_slot_params(venue_symbol, true, px)
}

/// Pure: Bybit's open-order count for the gap check (plan 4.3). The
/// position's own stop and take-profit (`/v5/position/trading-stop`, Full)
/// sit on the position (`/v5/position/list` stopLoss / takeProfit); whether
/// they also list as conditional orders (`/v5/order/realtime`,
/// orderFilter=StopOrder) is not stated in the docs, so the larger of the
/// two is counted: a protected position never reads as "no open order".
pub fn bybit_order_count(regular: usize, conditional: usize, position_levels: usize) -> usize {
    regular + conditional.max(position_levels)
}

/// Bybit position list -> how many of the open row's stop and take-profit
/// slots hold a level (0 while flat).
fn bybit_position_levels(r: &Value) -> usize {
    [true, false].into_iter().filter(|stop| bybit_open_level(r, *stop).is_some()).count()
}

/// Bybit's "nothing changed" answer to a trading-stop update.
fn bybit_not_modified(message: &str) -> bool {
    message.contains("34040") || message.to_ascii_lowercase().contains("not modified")
}

/// Bybit v5 position list -> the stop level of the open one-way row (None:
/// no open row, or no stop on it).
pub fn bybit_open_stop(r: &Value) -> Option<f64> {
    bybit_open_level(r, true)
}

/// Bybit position list -> the position's stop (`stop`) or take-profit level
/// while a position is open.
fn bybit_open_level(r: &Value, stop: bool) -> Option<f64> {
    let Value::Arr(rows) = get(get(r, "result"), "list") else { return None };
    rows.iter()
        .find(|row| num(get(row, "size")).is_some_and(|s| s > 0.0))
        .and_then(|row| num(get(row, if stop { "stopLoss" } else { "takeProfit" })))
        .filter(|l| *l > 0.0)
}

/// Whether a read-back stop level is `trigger` (within half a tick).
pub fn stop_reads_at(read: Option<f64>, trigger: f64, tick: f64) -> bool {
    let tol = if tick > 0.0 { tick / 2.0 } else { trigger.abs() * 1e-9 };
    read.is_some_and(|l| (l - trigger).abs() <= tol)
}

/// Stable i64 for a venue's string order id (informational only).
fn id_hash(id: &str) -> i64 {
    if let Ok(n) = id.parse::<i64>() {
        return n;
    }
    // FNV-1a, positive.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in id.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    (h >> 1) as i64
}

/// Protective id: placement time and kind, so cancel/status need no lookup.
pub fn protective_id(placed_ms: u64, kind: Protective) -> i64 {
    (placed_ms as i64) * 10 + matches!(kind, Protective::TakeProfit) as i64
}

pub fn protective_parts(id: i64) -> (u64, Protective) {
    let kind = if id % 10 == 1 { Protective::TakeProfit } else { Protective::Stop };
    ((id / 10).max(0) as u64, kind)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// What one market needs for sizing: contract size and rules in BASE units.
struct MarketInfo {
    unified: String,
    venue_id: String,
    contract_size: f64,
    /// The amount step in the venue's own unit (contracts on OKX, base coin
    /// on Bybit); 0 when the venue did not say.
    lot_contracts: f64,
    rules: SymbolRules,
}

/// Decimal places of a step like 0.01 (2) or 1 (0).
fn step_decimals(step: f64) -> usize {
    let s = format!("{step:.12}");
    s.trim_end_matches('0').split_once('.').map_or(0, |(_, frac)| frac.len())
}

/// The order amount in the venue's unit for `qty` in BASE coin: a whole
/// number of `lot` steps. A float division lands just under a whole step
/// (0.3 / 0.1 = 2.9999999999999996) and ccxt TRUNCATES the amount, which
/// sent OKX orders and closes one contract short. Within 1e-6 of a whole
/// step rounds to it; anything else floors (never more than asked).
pub fn contracts_for(qty: f64, contract_size: f64, lot: f64) -> f64 {
    let cs = if contract_size > 0.0 { contract_size } else { 1.0 };
    let raw = qty / cs;
    if lot.is_nan() || lot <= 0.0 || !raw.is_finite() {
        return raw;
    }
    let steps = raw / lot;
    let whole = if (steps - steps.round()).abs() < 1e-6 { steps.round() } else { steps.floor() };
    let amount = whole.max(0.0) * lot;
    // Printed at the step's decimals, so the float ccxt formats reads as the
    // exact decimal (2.99, not 2.9899999999999998, which truncates to 2.98).
    format!("{amount:.*}", step_decimals(lot)).parse().unwrap_or(amount)
}

fn market_info(m: &Market) -> MarketInfo {
    let cs = num(get(&m.raw, "contractSize")).filter(|c| *c > 0.0).unwrap_or(1.0);
    let step = m.precision.amount.unwrap_or(0.0) * cs;
    let min_qty = m.limits.amount.min.unwrap_or(0.0) * cs;
    MarketInfo {
        unified: m.symbol.clone(),
        venue_id: m.id.clone(),
        contract_size: cs,
        lot_contracts: m.precision.amount.unwrap_or(0.0),
        rules: SymbolRules {
            lot: LotStep { step: if step > 0.0 { step } else { min_qty }, min_qty },
            tick: m.precision.price.unwrap_or(0.0),
            market_max_qty: m.limits.amount.max.map(|x| x * cs),
            min_notional: m.limits.cost.min.unwrap_or(0.0),
            trading: m.active && m.swap && m.linear != Some(false),
        },
    }
}

fn fill_of(o: &Order, cs: f64) -> Option<OrderFill> {
    let avg = o.average.or(o.price).filter(|p| *p > 0.0)?;
    let filled = o.filled.filter(|f| *f > 0.0)? * cs;
    Some(OrderFill { order_id: id_hash(o.id.as_deref().unwrap_or("")), avg_price: avg, executed_qty: filled })
}

/// ccxt order status → the Binance words the engine reads.
fn binance_status(o: &Order) -> String {
    let filled = o.filled.unwrap_or(0.0) > 0.0;
    match o.status.as_deref() {
        Some("closed") => "FILLED",
        Some("open") if filled => "PARTIALLY_FILLED",
        Some("open") => "NEW",
        Some("canceled") if filled => "PARTIALLY_FILLED",
        Some("canceled") => "CANCELED",
        Some("expired") => "EXPIRED",
        Some("rejected") => "REJECTED",
        _ => "NEW",
    }
    .to_string()
}

/// `symbols` for ccxt's `fetch_positions`.
fn one_symbol(unified: &str) -> Value {
    Value::Arr(Arc::new(vec![s(unified)]))
}

/// The open position on `unified` among ccxt positions: signed BASE size
/// and entry. None when flat.
fn held_in(list: &Value, unified: &str) -> Option<Held> {
    let Value::Arr(rows) = list else { return None };
    rows.iter().find_map(|raw| {
        let p = Position::from_value(raw.clone());
        let contracts = p.contracts.unwrap_or(0.0);
        if p.symbol != unified || contracts == 0.0 {
            return None;
        }
        let cs = p.contract_size.filter(|c| *c > 0.0).unwrap_or(1.0);
        let short = p.side.as_deref() == Some("short") || contracts < 0.0;
        let amt = contracts.abs() * cs * if short { -1.0 } else { 1.0 };
        Some(Held { amt, entry: p.entry_price.unwrap_or(0.0) })
    })
}

/// Errors that mean "this venue has no such listing", not a failure.
fn unsupported_listing(e: &ExchangeError) -> bool {
    e.is("NotSupported") || e.is("ArgumentsRequired") || e.is("BadRequest")
}

/// Params that list (and cancel) a venue's stop orders.
fn trigger_params(caps: &VenueCaps) -> Params {
    match caps.id {
        // Position tp/sl (pos_loss / pos_profit) list under profit_loss.
        "bitget" => Params::new().with_bool("trigger", true).with_str("planType", "profit_loss"),
        _ => Params::new().with_bool("trigger", true),
    }
}

/// Params that LIST a venue's stop orders (plan 4.3: a protected position
/// never reads as "no open order").
/// - Bitget: position tp/sl (pos_loss / pos_profit) list under profit_loss.
/// - Gate: ccxt's `trigger` reads `/futures/usdt/price_orders`.
/// - WOO X: ccxt's `trigger` reads `/v3/trade/algoOrders` (the STOP algo).
/// - Deribit: `type=trigger_all`; the default `all` is not documented to
///   include untriggered stops (docs.deribit.com
///   private-get_open_orders_by_instrument, checked 15 Dec 2026).
/// - BingX: its stops are regular orders (`openOrders` lists STOP_MARKET as
///   NEW), so the first list already holds them.
fn trigger_list_params(caps: &VenueCaps) -> Params {
    match caps.id {
        "deribit" => Params::new().with_str("type", "trigger_all"),
        _ => trigger_params(caps),
    }
}

/// The venue lists its stops among the regular open orders (BingX), so a
/// trigger listing it refuses loses nothing. Everywhere else the trigger
/// list is the only place the stop shows: a refusal there is an error,
/// never "no stop".
fn stops_in_regular_list(caps: &VenueCaps) -> bool {
    caps.id == "bingx"
}

/// An open position as the venue reports it (`CcxtVenues::position_detail`).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionDetail {
    /// Size in the venue's own unit (contracts on OKX / Gate), unsigned.
    pub contracts: f64,
    /// Contract size the position carries.
    pub contract_size: f64,
    /// Contract size of the market (what every order is converted with).
    pub market_contract_size: f64,
    /// Signed size in base coin (`contracts x contract_size`).
    pub base: f64,
    pub entry: f64,
}

/// A resting protective order as the venue reports it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopDetail {
    pub venue_order_id: String,
    pub trigger: f64,
    /// Its size in base coin; None where the venue closes the position and
    /// sends no size.
    pub amount_base: Option<f64>,
    /// The venue closes whatever is open when it fires.
    pub closes_position: bool,
    pub reduce_only: bool,
}

/// Pure: the position on `unified` in `list` (ccxt positions).
pub fn position_detail_in(list: &Value, unified: &str, market_cs: f64) -> Option<PositionDetail> {
    let Value::Arr(rows) = list else { return None };
    rows.iter().find_map(|raw| {
        let p = Position::from_value(raw.clone());
        let contracts = p.contracts.unwrap_or(0.0);
        if p.symbol != unified || contracts == 0.0 {
            return None;
        }
        let cs = p.contract_size.filter(|c| *c > 0.0).unwrap_or(1.0);
        let short = p.side.as_deref() == Some("short") || contracts < 0.0;
        Some(PositionDetail {
            contracts: contracts.abs(),
            contract_size: cs,
            market_contract_size: market_cs,
            base: contracts.abs() * cs * if short { -1.0 } else { 1.0 },
            entry: p.entry_price.unwrap_or(0.0),
        })
    })
}

/// Pure: a generic venue's resting stop closes the whole position (its raw
/// answer says so): BingX `closePosition`, Bitget `planType: pos_loss` /
/// `pos_profit`.
pub fn generic_closes_position(venue: &str, info: &Value) -> bool {
    match venue {
        "bingx" => matches!(get(info, "closePosition"), Value::Bool(true)) || text(get(info, "closePosition")).as_deref() == Some("true"),
        "bitget" => matches!(text(get(info, "planType")).as_deref(), Some("pos_loss" | "pos_profit")),
        _ => false,
    }
}

/// `p` plus the params every order on this venue carries.
fn with_order_params(caps: &VenueCaps, p: Params) -> Params {
    match caps.isolated {
        // Isolated margin is chosen per order on these venues.
        Isolated::PerOrder => p.with_str("marginMode", "isolated"),
        _ => p,
    }
}

// ---- the generic order path (ccxt unified) ----------------------------------
//
// Free functions over `Unified`, so a test can stand in for the venue and
// drop a reply after the venue took the request (`ccxt_m8_tests`).

/// The ccxt unified calls the generic order path makes: the venue's ccxt
/// client (`Core`) in the app, a scripted book in the tests.
trait Unified {
    async fn create_order(&mut self, symbol: &str, kind: &str, side: &str, amount: f64, params: Value) -> ccxt::Result<Value>;
    async fn fetch_order(&mut self, id: &str, symbol: &str) -> ccxt::Result<Value>;
    async fn fetch_order_by_client_id(&mut self, client_id: &str, symbol: &str) -> ccxt::Result<Value>;
    async fn fetch_open_orders(&mut self, symbol: &str, params: Value) -> ccxt::Result<Value>;
    /// The last 50 closed orders.
    async fn fetch_closed_orders(&mut self, symbol: &str) -> ccxt::Result<Value>;
    async fn fetch_positions(&mut self, symbol: &str) -> ccxt::Result<Value>;
    async fn cancel_order(&mut self, id: &str, symbol: &str, params: Value) -> ccxt::Result<Value>;
}

impl Unified for Core {
    async fn create_order(&mut self, symbol: &str, kind: &str, side: &str, amount: f64, params: Value) -> ccxt::Result<Value> {
        on!(self, c => call_typed(c.create_order(s(symbol), s(kind), s(side), Value::Float(amount), &[Value::Null, params])).await)
    }
    async fn fetch_order(&mut self, id: &str, symbol: &str) -> ccxt::Result<Value> {
        on!(self, c => call_typed(c.fetch_order(s(id), &[s(symbol), Value::Null])).await)
    }
    async fn fetch_order_by_client_id(&mut self, client_id: &str, symbol: &str) -> ccxt::Result<Value> {
        on!(self, c => call_typed(c.fetch_order_with_client_order_id(s(client_id), &[s(symbol), Value::Null])).await)
    }
    async fn fetch_open_orders(&mut self, symbol: &str, params: Value) -> ccxt::Result<Value> {
        on!(self, c => call_typed(c.fetch_open_orders(&[s(symbol), Value::Null, Value::Null, params])).await)
    }
    async fn fetch_closed_orders(&mut self, symbol: &str) -> ccxt::Result<Value> {
        on!(self, c => call_typed(c.fetch_closed_orders(&[s(symbol), Value::Null, Value::Int(50), Value::Null])).await)
    }
    async fn fetch_positions(&mut self, symbol: &str) -> ccxt::Result<Value> {
        on!(self, c => call_typed(c.fetch_positions(&[one_symbol(symbol), Value::Null])).await)
    }
    async fn cancel_order(&mut self, id: &str, symbol: &str, params: Value) -> ccxt::Result<Value> {
        on!(self, c => call_typed(c.cancel_order(s(id), &[s(symbol), params])).await)
    }
}

async fn g_held<U: Unified>(c: &mut U, m: &MarketInfo) -> Result<Option<Held>, E> {
    let r = c.fetch_positions(&m.unified).await.map_err(map_err)?;
    Ok(held_in(&r, &m.unified))
}

/// Every open order on the symbol: regular and trigger listings, with
/// duplicates (venues that list stops in both) left to the caller.
async fn g_open_orders<U: Unified>(caps: &VenueCaps, c: &mut U, m: &MarketInfo) -> Result<Vec<Order>, E> {
    let regular = c.fetch_open_orders(&m.unified, Params::none().into_value()).await.map_err(map_err)?;
    let mut out: Vec<Order> = match regular {
        Value::Arr(a) => a.iter().map(|o| Order::from_value(o.clone())).collect(),
        _ => return Err(E::Unknown),
    };
    match c.fetch_open_orders(&m.unified, trigger_list_params(caps).into_value()).await {
        Ok(Value::Arr(a)) => out.extend(a.iter().map(|o| Order::from_value(o.clone()))),
        Ok(_) if stops_in_regular_list(caps) => {}
        Ok(_) => return Err(E::Unknown),
        Err(e) if stops_in_regular_list(caps) && unsupported_listing(&e) => {}
        Err(e) => return Err(map_err(e)),
    }
    Ok(out)
}

/// Every resting order on the symbol, regular and trigger, counted once.
async fn g_open_order_count<U: Unified>(caps: &VenueCaps, c: &mut U, m: &MarketInfo) -> Result<usize, E> {
    let mut ids: Vec<String> = g_open_orders(caps, c, m).await?.into_iter().filter_map(|o| o.id).collect();
    ids.sort();
    ids.dedup();
    Ok(ids.len())
}

/// Our resting protective orders on the symbol.
async fn g_resting<U: Unified>(caps: &VenueCaps, c: &mut U, m: &MarketInfo, held: Option<Held>, id_hint: Option<i64>) -> Result<Vec<Resting>, E> {
    let orders = g_open_orders(caps, c, m).await?;
    Ok(generic::resting(caps, &orders, held, id_hint))
}

/// Cancels `r`. A cancel whose reply was lost is decided by the venue's
/// list: gone from it is done; still listed, or a list that cannot be
/// read, is `Unknown`.
async fn g_cancel<U: Unified>(caps: &VenueCaps, c: &mut U, m: &MarketInfo, r: &Resting) -> Result<(), E> {
    let first = c.cancel_order(&r.venue_id, &m.unified, trigger_params(caps).into_value()).await;
    let e = match first {
        Ok(_) => return Ok(()),
        Err(e) => e,
    };
    // Venues that keep stops among regular orders (BingX STOP_MARKET).
    let failed = if e.is("OrderNotFound") || unsupported_listing(&e) {
        match c.cancel_order(&r.venue_id, &m.unified, Value::Null).await {
            Ok(_) => return Ok(()),
            Err(e2) if e2.is("OrderNotFound") => return Ok(()),
            Err(e2) => map_sent_err(e2),
        }
    } else {
        map_sent_err(e)
    };
    if failed != E::Unknown {
        return Err(failed);
    }
    match g_open_orders(caps, c, m).await {
        Ok(list) if !list.iter().any(|o| o.id.as_deref() == Some(r.venue_id.as_str())) => Ok(()),
        _ => Err(E::Unknown),
    }
}

/// Places protective `id` generation `gen` of `kind` at `trigger` for a
/// position of `held`, then reads it back. Ok(()) only once the venue
/// lists it resting at that level. After the request went out, nothing is
/// "not sent": a lost reply, or a read-back that fails, is `Unknown`.
#[allow(clippy::too_many_arguments)]
async fn g_place<U: Unified>(caps: &VenueCaps, c: &mut U, m: &MarketInfo, held: Held, kind: Protective, trigger: f64, id: i64, gen: u32) -> Result<(), E> {
    let long = held.amt > 0.0;
    let amount = contracts_for(held.amt.abs(), m.contract_size, m.lot_contracts);
    if amount.is_nan() || amount <= 0.0 {
        return Err(E::Rejected { code: 0, msg: "position below one contract".into() });
    }
    let cid = generic::protective_client_id(caps, id, gen);
    let p = with_order_params(caps, generic::protective_params(caps, kind, trigger, &cid, &price_text(amount, m.lot_contracts)));
    let side = if long { "sell" } else { "buy" };
    let lost = match c.create_order(&m.unified, "market", side, amount, p.into_value()).await {
        Ok(_) => false,
        Err(e) => match map_sent_err(e) {
            E::Unknown => true,
            refused => return Err(refused),
        },
    };
    let list = g_resting(caps, c, m, Some(held), Some(id)).await.map_err(|_| E::Unknown)?;
    let found = list.iter().filter(|r| r.kind == kind).any(|r| {
        stop_reads_at(Some(r.trigger), trigger, m.rules.tick) && (r.generation == Some(gen) || (r.generation.is_none() && !r.foreign))
    });
    if found {
        Ok(())
    } else if lost {
        Err(E::Unknown)
    } else {
        Err(E::Rejected { code: 0, msg: format!("protective not live after placement ({} resting)", list.len()) })
    }
}

/// The resting order that is the unconfirmed placement `p`: by its client
/// id, or on venues that echo none, an order of ours of that kind at its
/// level.
fn unconfirmed_in<'a>(list: &'a [Resting], p: &Unconfirmed, tick: f64) -> Option<&'a Resting> {
    list.iter().filter(|r| r.kind == p.kind).find(|r| r.generation.is_some()).or_else(|| {
        list.iter().find(|r| r.kind == p.kind && r.generation.is_none() && !r.foreign && stop_reads_at(Some(r.trigger), p.trigger, tick))
    })
}

/// `g_place` for a new protective `id`, after settling the placements on
/// this symbol whose reply was lost (`pending`). One resting at `trigger`
/// is adopted: its id comes back and nothing is sent. One resting at
/// another level is cancelled once the new one reads back. One that does
/// not rest is dropped. When the venue's list cannot be read nothing is
/// sent (`Unknown`). A placement whose own reply is lost joins `pending`.
/// So a retry after a lost reply never leaves a second stop behind.
#[allow(clippy::too_many_arguments)]
async fn g_protect<U: Unified>(
    caps: &VenueCaps,
    c: &mut U,
    m: &MarketInfo,
    held: Held,
    kind: Protective,
    trigger: f64,
    id: i64,
    pending: &mut Vec<Unconfirmed>,
) -> Result<i64, E> {
    let mut stale: Vec<(Unconfirmed, Resting)> = Vec::new();
    let mut adopted: Option<i64> = None;
    if pending.iter().any(|p| p.kind == kind) {
        let orders = g_open_orders(caps, c, m).await.map_err(|_| E::Unknown)?;
        let mut keep = Vec::new();
        for p in pending.drain(..) {
            if p.kind != kind {
                keep.push(p);
                continue;
            }
            let list = generic::resting(caps, &orders, Some(held), Some(p.id));
            match unconfirmed_in(&list, &p, m.rules.tick) {
                Some(r) if adopted.is_none() && stop_reads_at(Some(r.trigger), trigger, m.rules.tick) => adopted = Some(p.id),
                Some(r) => stale.push((p, r.clone())),
                None => {}
            }
        }
        *pending = keep;
    }
    let placed = match adopted {
        Some(found) => Ok(found),
        None => g_place(caps, c, m, held, kind, trigger, id, 0).await.map(|()| id),
    };
    match placed {
        Ok(_) => {
            for (p, r) in stale {
                if g_cancel(caps, c, m, &r).await.is_err() {
                    pending.push(p);
                }
            }
        }
        Err(E::Unknown) => {
            pending.extend(stale.into_iter().map(|(p, _)| p));
            pending.push(Unconfirmed { id, kind, trigger });
        }
        Err(_) => pending.extend(stale.into_iter().map(|(p, _)| p)),
    }
    placed
}

/// `PlaceThenCancel` move of stop `id` to `trigger`: a new stop is placed
/// and read back (`g_protect`), then the old one cancelled; the new id. An
/// error before the new stop reads back leaves the old stop alone.
async fn g_move<U: Unified>(caps: &VenueCaps, c: &mut U, m: &MarketInfo, id: i64, trigger: f64, new_id: i64, pending: &mut Vec<Unconfirmed>) -> Result<i64, E> {
    let held = g_held(c, m).await?.ok_or(E::Rejected { code: 0, msg: "no open position".into() })?;
    let old = g_resting(caps, c, m, Some(held), Some(id)).await?;
    let old = generic::find_ours(&old, Protective::Stop).cloned();
    let new_id = g_protect(caps, c, m, held, Protective::Stop, trigger, new_id, pending).await?;
    if let Some(old) = old.filter(|o| !stop_reads_at(Some(o.trigger), trigger, m.rules.tick)) {
        // Two reduce-only stops for a moment; the old one goes now.
        // A failed cancel leaves both (the sweep on close clears it).
        if g_cancel(caps, c, m, &old).await.is_err() {
            let _ = g_cancel(caps, c, m, &old).await;
        }
    }
    Ok(new_id)
}

/// Brings every full-size stop of ours on the symbol to the position's
/// size after an add or reduce (`StopKind::ReduceOnlyFullSize`): a
/// replacement at the same level is placed and read back first, then
/// the old one cancelled. Flat: they are cancelled.
async fn g_resync<U: Unified>(caps: &VenueCaps, c: &mut U, m: &MarketInfo) -> Result<(), E> {
    if caps.stop != StopKind::ReduceOnlyFullSize {
        return Ok(());
    }
    let held = g_held(c, m).await?;
    let list = g_resting(caps, c, m, held, None).await?;
    let size = held.map_or(0.0, |h| contracts_for(h.amt.abs(), m.contract_size, m.lot_contracts));
    for r in list.iter().filter(|r| !r.foreign) {
        if !generic::needs_resync(r.amount, size, m.lot_contracts) {
            continue;
        }
        if let Some(h) = held {
            // The protective id is not known here; the replacement keeps
            // the level and kind under a fresh id whose generation 1
            // marks it as a re-sync.
            let id = protective_id(now_ms(), r.kind);
            g_place(caps, c, m, h, r.kind, r.trigger, id, 1).await?;
        }
        g_cancel(caps, c, m, r).await?;
    }
    Ok(())
}

/// Generic sweep: every open order on the symbol (regular and stop
/// listings) cancelled one by one.
async fn g_cancel_symbol_orders<U: Unified>(caps: &VenueCaps, c: &mut U, m: &MarketInfo) -> Result<(), E> {
    let mut first: Option<E> = None;
    let orders = g_open_orders(caps, c, m).await?;
    let mut seen: Vec<String> = Vec::new();
    for o in orders {
        let Some(id) = o.id.clone().filter(|i| !i.is_empty() && !seen.contains(i)) else { continue };
        seen.push(id.clone());
        let r = Resting { venue_id: id, kind: Protective::Stop, trigger: 0.0, amount: 0.0, generation: None, foreign: false };
        if let Err(e) = g_cancel(caps, c, m, &r).await {
            if !matches!(e, E::Rejected { code: -2013, .. }) && first.is_none() {
                first = Some(e);
            }
        }
    }
    first.map_or(Ok(()), Err)
}

/// A market order of `amount` (venue unit), read back until it shows a
/// fill. Sent and not answered: `Unknown`, never "not sent"; the caller
/// looks it up by `client_id` (`g_order_by_client_id`), never re-sends.
#[allow(clippy::too_many_arguments)]
/// Bitget: the resting pos_loss stop `id` moved to `trigger` in place,
/// `POST /api/v2/mix/order/modify-tpsl-order` (orderId, triggerPrice; size
/// "" for pos_loss / pos_profit), then read back. The same id is returned,
/// as native OKX's amend does: there is never a second stop.
/// https://www.bitget.com/docs/catalog/classic-contract-plan/classic-contract-plan
async fn bitget_move(caps: &VenueCaps, core: &mut Core, m: &MarketInfo, id: i64, trigger: f64) -> Result<i64, E> {
    let held = g_held(core, m).await?.ok_or(E::Rejected { code: 0, msg: "no open position".into() })?;
    let list = g_resting(caps, core, m, Some(held), Some(id)).await?;
    // Not resting (fired, cancelled): the gone class, so the mirror places anew.
    let ours = generic::find_ours(&list, Protective::Stop).cloned().ok_or(E::Rejected { code: -2013, msg: "stop not resting".into() })?;
    let px = price_text(trigger, m.rules.tick);
    let body = bitget_modify_tpsl_params(&m.venue_id, &ours.venue_id, &px).into_value();
    let sent = match core {
        Core::Bitget(c) => call_typed(c.private_mix_post_v2_mix_order_modify_tpsl_order(&[body])).await,
        _ => return Err(E::Rejected { code: 0, msg: "not Bitget".into() }),
    };
    let lost = match sent {
        Ok(_) => false,
        Err(e) => match map_sent_err(e) {
            E::Unknown => true,
            refused => return Err(refused),
        },
    };
    let after = g_resting(caps, core, m, Some(held), Some(id)).await.map_err(|_| E::Unknown)?;
    let read = generic::find_ours(&after, Protective::Stop).map(|r| r.trigger);
    if stop_reads_at(read, trigger, m.rules.tick) {
        Ok(id)
    } else if lost {
        Err(E::Unknown)
    } else {
        Err(E::Rejected { code: 0, msg: format!("stop not at {px} after the move (reads {read:?})") })
    }
}

/// The modify-tpsl-order body for a USDT perpetual's position stop
/// (productType USDT-FUTURES live and on demo trading, with the paptrading
/// header ccxt adds: https://www.bitget.com/docs/uta/quick-start#demo-trading).
pub fn bitget_modify_tpsl_params(venue_symbol: &str, order_id: &str, px: &str) -> Params {
    Params::new()
        .with_str("marginCoin", "USDT")
        .with_str("productType", BITGET_PRODUCT_TYPE)
        .with_str("symbol", venue_symbol)
        .with_str("orderId", order_id)
        .with_str("triggerPrice", px)
        .with_str("triggerType", "fill_price")
        .with_str("size", "")
}

/// Bitget's product type for USDT perpetuals, on demo trading too (ccxt
/// 4.5.85 derives the same from the market's settle coin; the S-prefixed
/// demo products are not in the current docs).
pub const BITGET_PRODUCT_TYPE: &str = "USDT-FUTURES";

async fn g_market<U: Unified>(caps: &VenueCaps, c: &mut U, m: &MarketInfo, buy: bool, amount: f64, reduce: bool, client_id: Option<&str>) -> Result<OrderFill, E> {
    let mut p = with_order_params(caps, Params::new()).with_bool("reduceOnly", reduce);
    if let Some(cid) = client_id {
        p = p.with_str("clientOrderId", &client_id_for(caps.client_id, cid));
    }
    let side = if buy { "buy" } else { "sell" };
    let placed = c.create_order(&m.unified, "market", side, amount, p.into_value()).await.map_err(map_sent_err)?;
    let o = Order::from_value(placed);
    let mut fill = fill_of(&o, m.contract_size);
    if fill.is_none() {
        // Most venues answer a market order with its id only: read it back.
        let id = o.id.clone().ok_or(E::Unknown)?;
        for attempt in 0..4u64 {
            if attempt > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(300 * attempt)).await;
            }
            let Ok(r) = c.fetch_order(&id, &m.unified).await else { continue };
            if let Some(f) = fill_of(&Order::from_value(r), m.contract_size) {
                fill = Some(f);
                break;
            }
        }
    }
    fill.ok_or(E::Unknown)
}

/// The order sent with `client_id`. `history`: the venue may not look
/// orders up by client id, so its recent history (closed, then open) is
/// searched instead.
async fn g_order_by_client_id<U: Unified>(caps: &VenueCaps, c: &mut U, m: &MarketInfo, history: bool, client_id: &str) -> Result<OrderState, E> {
    let cid = client_id_for(caps.client_id, client_id);
    let o = match c.fetch_order_by_client_id(&cid, &m.unified).await {
        Ok(r) => Order::from_value(r),
        Err(e) if history && (unsupported_listing(&e) || e.is("OrderNotFound")) => {
            let closed = c.fetch_closed_orders(&m.unified).await.map_err(map_err)?;
            let open = g_open_orders(caps, c, m).await?;
            let mut all: Vec<Order> = match closed {
                Value::Arr(a) => a.iter().map(|o| Order::from_value(o.clone())).collect(),
                _ => Vec::new(),
            };
            all.extend(open);
            all.into_iter()
                .find(|o| o.client_order_id.as_deref() == Some(cid.as_str()))
                .ok_or(E::Rejected { code: -2013, msg: "order not found by client id".into() })?
        }
        Err(e) => return Err(map_err(e)),
    };
    Ok(OrderState { status: binance_status(&o), fill: fill_of(&o, m.contract_size) })
}

impl CcxtVenues {
    fn take_unconfirmed(&self, cred: &ExchangeCredential, symbol: &str) -> Vec<Unconfirmed> {
        self.unconfirmed.lock().expect("unconfirmed stops").remove(&unconfirmed_key(&cred.api_key, symbol)).unwrap_or_default()
    }

    fn put_unconfirmed(&self, cred: &ExchangeCredential, symbol: &str, list: Vec<Unconfirmed>) {
        let key = unconfirmed_key(&cred.api_key, symbol);
        let mut m = self.unconfirmed.lock().expect("unconfirmed stops");
        if list.is_empty() {
            m.remove(&key);
        } else {
            m.insert(key, list);
        }
    }

    fn slot(&self, cred: &ExchangeCredential, symbol: &str, kind: Protective) -> Option<Slot> {
        self.bybit_slots.get(&slot_key(&cred.api_key, symbol, kind == Protective::TakeProfit))
    }

    fn slot_id(&self, cred: &ExchangeCredential, symbol: &str, kind: Protective) -> Option<i64> {
        self.slot(cred, symbol, kind).map(|s| s.id)
    }

    fn set_slot(&self, cred: &ExchangeCredential, symbol: &str, kind: Protective, slot: Option<Slot>) {
        self.bybit_slots.set(&slot_key(&cred.api_key, symbol, kind == Protective::TakeProfit), slot);
    }

    /// Where the Bybit slot records are kept between runs (app startup).
    pub fn open_stop_records(&self, persist: Box<dyn bybit_slots::Persist>) {
        self.bybit_slots.open(persist);
    }

    /// What an app restart does to the Bybit slot records of this key: memory
    /// dropped, the saved records read again. The venue dry run calls it to
    /// prove a stop move after a restart (`venue_dryrun`, step "restartMove").
    pub fn forget_stop_slots(&self, cred: &ExchangeCredential) {
        self.bybit_slots.reload(&cred.api_key);
    }

    fn venue(&self, cred: &ExchangeCredential) -> Result<Arc<tokio::sync::Mutex<Venue>>, E> {
        let id = venue_id(&cred.exchange_id).ok_or(E::Rejected { code: 0, msg: "unsupported exchange".into() })?;
        let caps = caps::caps(id).ok_or(E::Rejected { code: 0, msg: "unsupported exchange".into() })?;
        // Key the pool by venue + api key (never the secret).
        let pool_key = format!("{id}:{}", cred.api_key);
        let mut pool = self.pool.lock().expect("venue pool");
        if let Some(v) = pool.get(&pool_key) {
            return Ok(v.clone());
        }
        let core = new_core(id, cred).ok_or(E::Rejected { code: 0, msg: "venue setup failed".into() })?;
        let v = Arc::new(tokio::sync::Mutex::new(Venue { id, caps, core, markets_loaded: false }));
        pool.insert(pool_key, v.clone());
        Ok(v)
    }

    async fn loaded(v: &mut Venue) -> Result<(), E> {
        if !v.markets_loaded {
            on!(&mut v.core, c => call_typed(c.load_markets(&[Value::Bool(false), Value::Null])).await).map_err(map_err)?;
            v.markets_loaded = true;
        }
        Ok(())
    }

    async fn info(v: &mut Venue, symbol: &str) -> Result<MarketInfo, E> {
        Self::loaded(v).await?;
        let unified = caps::unified_symbol_for(v.caps.margin, symbol)
            .ok_or(E::Rejected { code: -1121, msg: format!("{symbol}: not a USDT signal symbol") })?;
        let raw = on!(&v.core, c => catch_typed(|| ExchangeBase::market(c, s(&unified))))
            .map_err(|_| E::Rejected { code: -1121, msg: format!("{symbol}: unknown on {}", v.id) })?;
        Ok(market_info(&Market::from_value(raw)))
    }

    // ---- read side ------------------------------------------------------

    pub async fn symbol_rules(&self, cred: &ExchangeCredential, symbol: &str) -> Result<SymbolRules, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        Ok(Self::info(&mut v, symbol).await?.rules)
    }

    /// Hedge mode for `symbol`. Bybit sets the mode per symbol and ccxt
    /// 4.5.85 has no fetchPositionMode for it (every read was NotSupported),
    /// so its position list is read directly: hedge mode lists the symbol
    /// under positionIdx 1 and 2, one-way under 0. Venues without hedge mode
    /// (Deribit) answer false.
    pub async fn hedge_mode(&self, cred: &ExchangeCredential, symbol: &str) -> Result<bool, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        if !v.caps.hedge_mode_exists {
            return Ok(false);
        }
        let raw = |name: &'static str, p: Params| (name, p);
        let read = match &v.core {
            Core::Bybit(_) => None,
            Core::Bitget(_) => Some(raw(
                "private_mix_get_v2_mix_account_account",
                Params::new().with_str("symbol", &m.venue_id).with_str("productType", "USDT-FUTURES").with_str("marginCoin", "USDT"),
            )),
            Core::Gate(_) => Some(raw("private_futures_get_settle_accounts", Params::new().with_str("settle", "usdt"))),
            Core::Woo(_) => Some(raw("v3_private_get_account_info", Params::new())),
            _ => None,
        };
        if let Core::Bybit(c) = &mut v.core {
            let p = Params::new().with_str("category", "linear").with_str("symbol", &m.venue_id);
            let r = call_typed(c.private_get_v5_position_list(&[p.into_value()])).await.map_err(map_err)?;
            return bybit_hedged(&r).ok_or(E::Unknown);
        }
        if let Some((name, p)) = read {
            let r = on!(&mut v.core, c => call_typed(c.call_method(s(name), &[p.into_value_object()])).await).map_err(map_err)?;
            return raw_hedged(v.id, &r).ok_or(E::Unknown);
        }
        let r = on!(&mut v.core, c => call_typed(c.fetch_position_mode(&[s(&m.unified), Value::Null])).await).map_err(map_err)?;
        Ok(matches!(get(&r, "hedged"), Value::Bool(true)))
    }

    pub async fn futures_account(&self, cred: &ExchangeCredential) -> Result<FuturesAccount, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        Self::loaded(&mut v).await?;
        let params = Params::new().with_str("type", "swap");
        let bal = on!(&mut v.core, c => call_typed(c.fetch_balance(&[params.into_value()])).await).map_err(map_err)?;
        let coin = get(&bal, v.caps.margin.code());
        let total = num(get(coin, "total")).unwrap_or(0.0);
        let free = num(get(coin, "free")).unwrap_or(0.0);
        let raw = on!(&mut v.core, c => call_typed(c.fetch_positions(&[Value::Null, Value::Null])).await).map_err(map_err)?;
        let mut positions = Vec::new();
        let mut upnl = 0.0;
        if let Value::Arr(list) = raw {
            for p in list.iter() {
                let contracts = num(get(p, "contracts")).unwrap_or(0.0);
                if contracts == 0.0 {
                    continue;
                }
                let cs = num(get(p, "contractSize")).filter(|c| *c > 0.0).unwrap_or(1.0);
                let short = text(get(p, "side")).as_deref() == Some("short") || contracts < 0.0;
                let amt = contracts.abs() * cs * if short { -1.0 } else { 1.0 };
                let unreal = num(get(p, "unrealizedPnl")).unwrap_or(0.0);
                upnl += unreal;
                positions.push(FuturesPosition {
                    symbol: exchange_symbol(&text(get(p, "symbol")).unwrap_or_default()),
                    position_amt: amt,
                    entry_price: num(get(p, "entryPrice")).unwrap_or(0.0),
                    unrealized_pnl: unreal,
                });
            }
        }
        Ok(FuturesAccount { total_wallet_balance: total, available_balance: free, total_unrealized_pnl: upnl, positions })
    }

    pub async fn open_order_count(&self, cred: &ExchangeCredential, symbol: &str) -> Result<usize, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        if v.generic() {
            return g_open_order_count(v.caps, &mut v.core, &m).await;
        }
        let mut counts = [0usize; 2];
        for (n, trigger) in [false, true].into_iter().enumerate() {
            let p = if trigger { Params::new().with_bool("trigger", true) } else { Params::none() };
            let r = on!(&mut v.core, c => call_typed(c.fetch_open_orders(&[s(&m.unified), Value::Null, Value::Null, p.into_value()])).await)
                .map_err(map_err)?;
            if let Value::Arr(a) = r {
                counts[n] = a.len();
            }
        }
        let levels = match &mut v.core {
            Core::Bybit(c) => {
                let q = Params::new().with_str("category", "linear").with_str("symbol", &m.venue_id);
                let pos = call_typed(c.private_get_v5_position_list(&[q.into_value()])).await.map_err(map_err)?;
                bybit_position_levels(&pos)
            }
            _ => unreachable!("generic venues returned above"),
        };
        Ok(bybit_order_count(counts[0], counts[1], levels))
    }

    pub async fn order_by_client_id(&self, cred: &ExchangeCredential, symbol: &str, client_id: &str) -> Result<OrderState, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        let history = v.generic();
        g_order_by_client_id(v.caps, &mut v.core, &m, history, client_id).await
    }

    pub async fn recent_orders(&self, cred: &ExchangeCredential, symbol: &str) -> Result<Vec<RecentOrder>, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        let r = on!(&mut v.core, c => call_typed(c.fetch_closed_orders(&[s(&m.unified), Value::Null, Value::Int(50), Value::Null])).await)
            .map_err(map_err)?;
        let Value::Arr(list) = r else { return Err(E::Unknown) };
        Ok(list
            .iter()
            .map(|raw| {
                let o = Order::from_value(raw.clone());
                RecentOrder {
                    order_id: id_hash(o.id.as_deref().unwrap_or("")),
                    client_order_id: o.client_order_id.clone().unwrap_or_default(),
                    buy: o.side.as_deref() == Some("buy"),
                    status: binance_status(&o),
                    avg_price: o.average.or(o.price).unwrap_or(0.0),
                    executed_qty: o.filled.unwrap_or(0.0) * m.contract_size,
                    reducing: o.reduce_only.unwrap_or(false),
                    update_time: o.last_update_timestamp.or(o.timestamp).unwrap_or(0).max(0) as u64,
                }
            })
            .collect())
    }

    pub async fn user_trades(&self, cred: &ExchangeCredential, symbol: &str, start_ms: u64) -> Result<Vec<UserTrade>, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        let mut out = Vec::new();
        let mut since = start_ms as i64;
        for _ in 0..20 {
            let r = on!(&mut v.core, c => call_typed(c.fetch_my_trades(&[s(&m.unified), Value::Int(since), Value::Int(100), Value::Null])).await)
                .map_err(map_err)?;
            let Value::Arr(list) = r else { return Err(E::Unknown) };
            let n = list.len();
            let mut last = since;
            for raw in list.iter() {
                let t = Trade::from_value(raw.clone());
                let ts = t.timestamp.unwrap_or(0);
                last = last.max(ts + 1);
                let (fee, asset) = t
                    .fee
                    .as_ref()
                    .map(|f| (f.cost.unwrap_or(0.0), f.currency.clone().unwrap_or_default()))
                    .unwrap_or((0.0, String::new()));
                out.push(UserTrade {
                    id: id_hash(t.id.as_deref().unwrap_or("")),
                    order_id: id_hash(t.order.as_deref().unwrap_or("")),
                    side: if t.side.as_deref() == Some("buy") { Side::Buy } else { Side::Sell },
                    price: t.price.unwrap_or(0.0),
                    qty: t.amount.unwrap_or(0.0) * m.contract_size,
                    commission: fee,
                    commission_asset: asset,
                    time: ts.max(0) as u64,
                });
            }
            if n < 100 || last <= since {
                break;
            }
            since = last;
        }
        Ok(out)
    }

    // ---- write side -----------------------------------------------------

    pub async fn set_leverage(&self, cred: &ExchangeCredential, symbol: &str, leverage: u8) -> Result<(), E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        if v.id == "deribit" {
            // No per-symbol leverage on Deribit (and the isolated step
            // refuses, so no entry is made there).
            return Ok(());
        }
        let p = with_order_params(v.caps, Params::new());
        let r = on!(&mut v.core, c => call_typed(c.set_leverage(Value::Int(leverage as i64), &[s(&m.unified), p.into_value()])).await);
        match r {
            // Gate: the leverage is the isolated switch, so the answer is
            // read back; a position left on cross is the user's account
            // setting (no entry is made).
            Ok(r) if v.id == "gate" => match gate_leverage_isolated(&r) {
                Some(true) => Ok(()),
                Some(false) => Err(account_setup_refused("gateNotIsolated")),
                None => Err(E::Unknown),
            },
            Ok(_) => Ok(()),
            // Bybit 110043 "leverage not modified": already at that value.
            Err(e) if e.message.contains("110043") || e.message.to_ascii_lowercase().contains("not modified") => Ok(()),
            // A setting change: sent and unanswered is unknown, and the
            // entry that needed it is not made.
            Err(e) => Err(map_sent_err(e)),
        }
    }

    pub async fn set_isolated(&self, cred: &ExchangeCredential, symbol: &str) -> Result<(), E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        match v.caps.isolated {
            // WOO X marginMode on every order; Gate isolates
            // through the leverage.
            Isolated::PerOrder | Isolated::ViaLeverage => return Ok(()),
            Isolated::NotOffered => {
                return Err(E::Rejected { code: 0, msg: format!("{}: no per-position isolated margin", v.id) });
            }
            // Bybit: never switched by the app (an account-wide setting that
            // moves the user's other positions too); read, and refused
            // unless the user set it.
            Isolated::AccountSetting => {
                drop(v);
                return match self.account_refusal(cred).await? {
                    None => Ok(()),
                    Some(key) => Err(account_setup_refused(key)),
                };
            }
            Isolated::SetMode => {}
        }
        let r = on!(&mut v.core, c => call_typed(c.set_margin_mode(s("isolated"), &[s(&m.unified), Value::Null])).await);
        match r {
            Ok(_) => Ok(()),
            Err(e) => {
                let low = e.message.to_ascii_lowercase();
                // Already isolated / nothing to change.
                if low.contains("not modified") || low.contains("same") || e.message.contains("110026") || e.message.contains("100028") {
                    Ok(())
                } else {
                    Err(map_sent_err(e))
                }
            }
        }
    }

    /// Read-only: why this key's account cannot take the app's orders (an
    /// i18n key the user sees, with what to change on the venue's site), or
    /// None when it can. Nothing is switched: the user changes the setting.
    /// Bybit: the Unified account's margin mode must be Isolated. Bitget: a
    /// classic account (the app's orders use the classic v2 API).
    pub async fn account_refusal(&self, cred: &ExchangeCredential) -> Result<Option<&'static str>, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        match &mut v.core {
            Core::Bybit(c) => {
                let r = call_typed(c.private_get_v5_account_info(&[])).await.map_err(map_err)?;
                bybit_account_refusal(&r).map_err(|_| E::Unknown)
            }
            // Bitget: Classic vs Unified. A classic account answers the
            // Unified settings call with 25245: that is the account we trade.
            Core::Bitget(c) => match call_typed(c.private_uta_get_v3_account_settings(&[])).await {
                Ok(r) => bitget_account_refusal(&r).map_err(|_| E::Unknown),
                Err(e) if bitget_not_unified(&e.message) => Ok(None),
                Err(e) => Err(map_err(e)),
            },
            _ => Ok(None),
        }
    }

    async fn market_order(&self, cred: &ExchangeCredential, symbol: &str, buy: bool, qty: f64, reduce: bool, client_id: Option<&str>) -> Result<OrderFill, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        let amount = contracts_for(qty, m.contract_size, m.lot_contracts);
        if amount.is_nan() || amount <= 0.0 {
            return Err(E::Rejected { code: 0, msg: format!("{symbol}: {qty} is below one contract") });
        }
        let fill = g_market(v.caps, &mut v.core, &m, buy, amount, reduce, client_id).await?;
        // A full-size stop follows the new size. The fill stands either way:
        // a failed re-sync leaves the old stop (never none), and the next
        // order or the close sweep tries again.
        let _ = g_resync(v.caps, &mut v.core, &m).await;
        Ok(fill)
    }

    pub async fn open_market(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64, client_id: &str) -> Result<OrderFill, E> {
        self.market_order(cred, symbol, long, qty, false, Some(client_id)).await
    }

    pub async fn reduce_market(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, E> {
        self.market_order(cred, symbol, !long, qty, true, None).await
    }

    pub async fn reduce_market_all(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, E> {
        let parts = match self.symbol_rules(cred, symbol).await {
            Ok(rules) => close_parts(qty, rules.market_max_qty, rules.lot),
            Err(_) => vec![qty],
        };
        let (mut filled, mut value, mut order_id) = (0.0, 0.0, 0);
        for part in parts {
            let fill = self.reduce_market(cred, symbol, long, part).await?;
            filled += fill.executed_qty;
            value += fill.executed_qty * fill.avg_price;
            order_id = fill.order_id;
        }
        if filled <= 0.0 {
            return Err(E::Unknown);
        }
        Ok(OrderFill { order_id, avg_price: value / filled, executed_qty: filled })
    }

    /// Whole-position stop or take-profit; read back before it counts.
    pub async fn place_protective(&self, cred: &ExchangeCredential, symbol: &str, long: bool, kind: Protective, trigger: f64) -> Result<i64, E> {
        let placed = now_ms();
        let id = protective_id(placed, kind);
        {
            let v = self.venue(cred)?;
            let mut v = v.lock().await;
            let m = Self::info(&mut v, symbol).await?;
            if v.generic() {
                if kind == Protective::TakeProfit && !v.caps.take_profit {
                    return Err(E::Rejected { code: 0, msg: "no take-profit order on this venue".into() });
                }
                let held = g_held(&mut v.core, &m).await?.filter(|h| (h.amt > 0.0) == long).ok_or(E::Rejected {
                    code: 0,
                    msg: "no open position on that side to protect".into(),
                })?;
                let mut pending = self.take_unconfirmed(cred, symbol);
                let placed = g_protect(v.caps, &mut v.core, &m, held, kind, trigger, id, &mut pending).await;
                self.put_unconfirmed(cred, symbol, pending);
                return placed;
            }
            let px = price_text(trigger, m.rules.tick);
            let stop = matches!(kind, Protective::Stop);
            match &mut v.core {
                Core::Bybit(c) => {
                    let p = bybit_slot_params(&m.venue_id, stop, &px);
                    if let Err(e) = call_typed(c.private_post_v5_position_trading_stop(&[p.into_value()])).await {
                        let failed = map_sent_err(e);
                        if failed != E::Unknown {
                            return Err(failed);
                        }
                        // The reply was lost. Bybit's one slot per position
                        // cannot hold two stops: the position read decides.
                        let p = Params::new().with_str("category", "linear").with_str("symbol", &m.venue_id);
                        let r = call_typed(c.private_get_v5_position_list(&[p.into_value()])).await.map_err(|_| E::Unknown)?;
                        if !stop_reads_at(bybit_open_level(&r, stop), trigger, m.rules.tick) {
                            return Err(E::Unknown);
                        }
                    }
                    self.set_slot(cred, symbol, kind, Some(Slot { id, trigger }));
                }
                _ => unreachable!("generic venues returned above"),
            }
        }
        // Read back: a stop the venue does not show as live is not a stop.
        match self.algo_status(cred, symbol, id).await {
            Ok(st) if st == "NEW" => Ok(id),
            Ok(st) => Err(E::Rejected { code: 0, msg: format!("protective not live after placement ({st})") }),
            // Sent and accepted, then the read failed: the stop may rest.
            Err(_) => Err(E::Unknown),
        }
    }

    /// Moves the whole-position stop `id` to `trigger` (the breakeven move)
    /// and reads it back. Bybit: one trading-stop update of the position's
    /// stop slot, a new id (placed now, so a later fire is found in the
    /// order history). Nothing is cancelled: on Bybit a
    /// cancel writes "0" into the very slot just moved. Every other venue
    /// (`StopMove::PlaceThenCancel`): a new stop at `trigger` is placed and
    /// read back, then the old one is cancelled; the new id is returned. An
    /// error before the new stop reads back leaves the old stop alone.
    pub async fn move_stop(&self, cred: &ExchangeCredential, symbol: &str, id: i64, trigger: f64) -> Result<i64, E> {
        if !matches!(protective_parts(id).1, Protective::Stop) {
            return Err(E::Rejected { code: 0, msg: "not a stop id".into() });
        }
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        if matches!(v.core, Core::Bitget(_)) {
            return bitget_move(v.caps, &mut v.core, &m, id, trigger).await;
        }
        if v.generic() {
            let mut pending = self.take_unconfirmed(cred, symbol);
            let moved = g_move(v.caps, &mut v.core, &m, id, trigger, protective_id(now_ms(), Protective::Stop), &mut pending).await;
            self.put_unconfirmed(cred, symbol, pending);
            return moved;
        }
        let px = price_text(trigger, m.rules.tick);
        let mut lost = false;
        let (new_id, read) = match &mut v.core {
            Core::Bybit(c) => {
                let sent = call_typed(c.private_post_v5_position_trading_stop(&[bybit_move_stop_params(&m.venue_id, &px).into_value()])).await;
                match sent {
                    Ok(_) => {}
                    // 34040 "not modified": the slot already holds this level
                    // (a retry after a lost answer). The read-back decides.
                    Err(e) if bybit_not_modified(&e.message) => {}
                    Err(e) => match map_sent_err(e) {
                        // Lost reply: the read-back decides.
                        E::Unknown => lost = true,
                        refused => return Err(refused),
                    },
                }
                let p = Params::new().with_str("category", "linear").with_str("symbol", &m.venue_id);
                let r = call_typed(c.private_get_v5_position_list(&[p.into_value()])).await.map_err(|_| E::Unknown)?;
                let new_id = protective_id(now_ms(), Protective::Stop);
                self.set_slot(cred, symbol, Protective::Stop, Some(Slot { id: new_id, trigger }));
                (new_id, bybit_open_stop(&r))
            }
            _ => unreachable!("generic venues returned above"),
        };
        if stop_reads_at(read, trigger, m.rules.tick) {
            Ok(new_id)
        } else if lost {
            Err(E::Unknown)
        } else {
            Err(E::Rejected { code: 0, msg: format!("stop not at {px} after the move (reads {read:?})") })
        }
    }

    pub async fn cancel_protective(&self, cred: &ExchangeCredential, symbol: &str, id: i64) -> Result<(), E> {
        let (_, kind) = protective_parts(id);
        let stop = matches!(kind, Protective::Stop);
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        if v.generic() {
            let held = g_held(&mut v.core, &m).await?;
            let list = g_resting(v.caps, &mut v.core, &m, held, Some(id)).await?;
            // Gone already (fired, or the position closed): nothing to cancel.
            let Some(ours) = generic::find_ours(&list, kind).cloned() else { return Ok(()) };
            return match g_cancel(v.caps, &mut v.core, &m, &ours).await {
                Err(E::Rejected { code: -2013, .. }) => Ok(()),
                r => r,
            };
        }
        if matches!(v.core, Core::Bybit(_)) && bybit_superseded(self.slot_id(cred, symbol, kind), id) {
            // Overwritten by a later stop: already gone, and the slot is not ours to clear.
            return Ok(());
        }
        let record = self.slot(cred, symbol, kind);
        let r = match &mut v.core {
            Core::Bybit(c) => {
                // "0" clears the slot whoever wrote it: read the position
                // first and clear only the stop this id set (plan 4.2). A
                // later stop, the user's own, or one whose owner is unknown
                // (no record) stays: a stop left in place still protects.
                let q = Params::new().with_str("category", "linear").with_str("symbol", &m.venue_id);
                let pos = call_typed(c.private_get_v5_position_list(&[q.into_value()])).await.map_err(map_err)?;
                let live = bybit_open_level(&pos, stop);
                if bybit_slots::cancel_plan(record, id, live, m.rules.tick) == CancelPlan::Leave {
                    if live.is_none() || record.is_some_and(|r| r.id == id) {
                        // Nothing rests, or the user changed it: no longer ours.
                        self.set_slot(cred, symbol, kind, None);
                    }
                    return Ok(());
                }
                let p = Params::new()
                    .with_str("category", "linear")
                    .with_str("symbol", &m.venue_id)
                    .with_str("tpslMode", "Full")
                    .with_int("positionIdx", 0)
                    .with_str(if stop { "stopLoss" } else { "takeProfit" }, "0");
                call_typed(c.private_post_v5_position_trading_stop(&[p.into_value()])).await
            }
            _ => unreachable!("generic venues returned above"),
        };
        let bybit = matches!(v.core, Core::Bybit(_));
        match r {
            Ok(_) => {
                if bybit {
                    self.set_slot(cred, symbol, kind, None);
                }
                Ok(())
            }
            // Gone already (fired, or the position closed): nothing to cancel.
            Err(e) if e.is("OrderNotFound") => Ok(()),
            Err(e) => Err(map_sent_err(e)),
        }
    }

    /// "NEW" while the stop rests, "FINISHED" once it fired, "CANCELED" otherwise.
    pub async fn algo_status(&self, cred: &ExchangeCredential, symbol: &str, id: i64) -> Result<String, E> {
        self.algo_read(cred, symbol, id).await.map(|(s, _)| s)
    }

    /// `algo_status` with the level the venue holds while the protective
    /// rests: Bybit the position's own stop (take-profit) slot. None on the
    /// other venues and once it no longer rests.
    /// The live mirror's minute read-back takes the stop it shows from
    /// here, so after an app restart the level comes from the exchange, not
    /// from the app's memory.
    pub async fn algo_read(&self, cred: &ExchangeCredential, symbol: &str, id: i64) -> Result<(String, Option<f64>), E> {
        let (placed, kind) = protective_parts(id);
        let stop = matches!(kind, Protective::Stop);
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        if v.generic() {
            let held = g_held(&mut v.core, &m).await?;
            if held.is_some() {
                let list = g_resting(v.caps, &mut v.core, &m, held, Some(id)).await?;
                if generic::find_ours(&list, kind).is_some() {
                    return Ok(("NEW".into(), None));
                }
            }
            let tp = trigger_params(v.caps);
            let mut closed: Vec<Order> = Vec::new();
            for p in [tp.into_value(), Value::Null] {
                match on!(&mut v.core, c => call_typed(c.fetch_closed_orders(&[s(&m.unified), Value::Int(placed as i64), Value::Int(50), p])).await) {
                    Ok(Value::Arr(a)) => closed.extend(a.iter().map(|o| Order::from_value(o.clone()))),
                    Ok(_) => {}
                    Err(e) if unsupported_listing(&e) => {}
                    Err(e) => return Err(map_err(e)),
                }
            }
            return Ok((if generic::fired_in(v.caps, &closed, id, kind, placed) { "FINISHED" } else { "CANCELED" }.into(), None));
        }
        if matches!(v.core, Core::Bybit(_)) && bybit_superseded(self.slot_id(cred, symbol, kind), id) {
            return Ok(("CANCELED".into(), None));
        }
        match &mut v.core {
            Core::Bybit(c) => {
                // Resting: the position carries the level. Fired: a closed
                // StopLoss / TakeProfit order since placement.
                let p = Params::new().with_str("category", "linear").with_str("symbol", &m.venue_id);
                let r = call_typed(c.private_get_v5_position_list(&[p.into_value()])).await.map_err(map_err)?;
                let list = get(get(&r, "result"), "list");
                if let Value::Arr(items) = list {
                    for it in items.iter() {
                        let size = num(get(it, "size")).unwrap_or(0.0);
                        let level = num(get(it, if stop { "stopLoss" } else { "takeProfit" })).unwrap_or(0.0);
                        if size > 0.0 && level > 0.0 {
                            return Ok(("NEW".into(), Some(level)));
                        }
                    }
                }
                let h = Params::new()
                    .with_str("category", "linear")
                    .with_str("symbol", &m.venue_id)
                    .with_str("stopOrderType", if stop { "StopLoss" } else { "TakeProfit" })
                    .with_int("startTime", placed as i64)
                    .with_int("limit", 20);
                let r = call_typed(c.private_get_v5_order_history(&[h.into_value()])).await.map_err(map_err)?;
                if let Value::Arr(items) = get(get(&r, "result"), "list") {
                    if items.iter().any(|o| text(get(o, "orderStatus")).as_deref() == Some("Filled")) {
                        return Ok(("FINISHED".into(), None));
                    }
                }
                Ok(("CANCELED".into(), None))
            }
            _ => unreachable!("generic venues returned above"),
        }
    }

    pub async fn cancel_symbol_orders(&self, cred: &ExchangeCredential, symbol: &str) -> Result<(), E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        let swept = if v.generic() {
            g_cancel_symbol_orders(v.caps, &mut v.core, &m).await
        } else {
            let mut first: Option<E> = None;
            for trigger in [false, true] {
                let p = if trigger { Params::new().with_bool("trigger", true) } else { Params::none() };
                let r = on!(&mut v.core, c => call_typed(c.cancel_all_orders(&[s(&m.unified), p.into_value()])).await);
                if let Err(e) = r {
                    if !e.is("OrderNotFound") && first.is_none() {
                        first = Some(map_sent_err(e));
                    }
                }
            }
            first.map_or(Ok(()), Err)
        };
        if swept.is_ok() {
            // Nothing of ours rests on the symbol any more.
            self.put_unconfirmed(cred, symbol, Vec::new());
        }
        swept
    }

    // ---- read-backs for the venue dry run (read-only) --------------------

    /// Where this key's client sends its requests (`ResolvedEndpoint`).
    pub fn endpoint(&self, cred: &ExchangeCredential) -> Result<ResolvedEndpoint, E> {
        let v = self.venue(cred)?;
        let v = v.try_lock().map_err(|_| E::Unknown)?;
        Ok(resolved_endpoint(&v.core))
    }

    /// The venue's own price for `symbol` (its mark, else its last trade):
    /// a test network's prices are its own, not production's.
    pub async fn last_price(&self, cred: &ExchangeCredential, symbol: &str) -> Result<f64, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        let t = on!(&mut v.core, c => call_typed(c.fetch_ticker(s(&m.unified), &[Value::Null])).await).map_err(map_err)?;
        num(get(&t, "markPrice")).or_else(|| num(get(&t, "last"))).filter(|p| *p > 0.0).ok_or(E::Unknown)
    }

    /// The open position on `symbol` in the venue's own unit and in base
    /// coin, with the contract size the position and the market each give.
    pub async fn position_detail(&self, cred: &ExchangeCredential, symbol: &str) -> Result<Option<PositionDetail>, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        let r = on!(&mut v.core, c => call_typed(c.fetch_positions(&[one_symbol(&m.unified), Value::Null])).await).map_err(map_err)?;
        Ok(position_detail_in(&r, &m.unified, m.contract_size))
    }

    /// Protective stop `id` as the venue holds it now: None when it does not
    /// rest (never placed, cancelled, fired, or overwritten on Bybit).
    pub async fn stop_detail(&self, cred: &ExchangeCredential, symbol: &str, id: i64) -> Result<Option<StopDetail>, E> {
        let (_, kind) = protective_parts(id);
        let stop = matches!(kind, Protective::Stop);
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let m = Self::info(&mut v, symbol).await?;
        if v.generic() {
            let held = g_held(&mut v.core, &m).await?;
            let orders = g_open_orders(v.caps, &mut v.core, &m).await?;
            let list = generic::resting(v.caps, &orders, held, Some(id));
            let Some(r) = generic::find_ours(&list, kind) else { return Ok(None) };
            let raw = orders.iter().find(|o| o.id.as_deref() == Some(r.venue_id.as_str())).map(|o| get(&o.raw, "info").clone()).unwrap_or(Value::Null);
            let amount = (r.amount > 0.0).then_some(r.amount * m.contract_size);
            return Ok(Some(StopDetail {
                venue_order_id: r.venue_id.clone(),
                trigger: r.trigger,
                amount_base: amount,
                closes_position: generic_closes_position(v.id, &raw),
                reduce_only: true,
            }));
        }
        if matches!(v.core, Core::Bybit(_)) && bybit_superseded(self.slot_id(cred, symbol, kind), id) {
            return Ok(None);
        }
        match &mut v.core {
            Core::Bybit(c) => {
                let p = Params::new().with_str("category", "linear").with_str("symbol", &m.venue_id);
                let r = call_typed(c.private_get_v5_position_list(&[p.into_value()])).await.map_err(map_err)?;
                let Value::Arr(rows) = get(get(&r, "result"), "list") else { return Ok(None) };
                let level = rows
                    .iter()
                    .find(|row| num(get(row, "size")).is_some_and(|s| s > 0.0))
                    .and_then(|row| num(get(row, if stop { "stopLoss" } else { "takeProfit" })))
                    .filter(|l| *l > 0.0);
                // The position's own stop slot: it closes the whole position
                // (Bybit v5 trading-stop, tpslMode Full).
                Ok(level.map(|trigger| StopDetail { venue_order_id: "position slot".into(), trigger, amount_base: None, closes_position: true, reduce_only: true }))
            }
            _ => unreachable!("generic venues returned above"),
        }
    }

    // ---- key check ------------------------------------------------------

    /// What `cred` may do, as the venue reports it.
    pub async fn key_permissions(&self, cred: &ExchangeCredential) -> Result<KeyPerms, E> {
        let v = self.venue(cred)?;
        let mut v = v.lock().await;
        let vid = v.id;
        let call = |name: &'static str, p: Params| (name, p);
        let unreadable = || E::Rejected { code: 0, msg: "key permissions unreadable".into() };
        match &mut v.core {
            Core::Bybit(c) => {
                let r = call_typed(c.private_get_v5_user_query_api(&[Value::Null])).await.map_err(map_err)?;
                Ok(bybit_perms(&r))
            }
            Core::Deribit(c) => {
                let nonce = format!("{:016x}", rand::random::<u64>());
                let mut p = Params::new();
                for (k, val) in keycheck::deribit_auth_params(&cred.api_key, &cred.api_secret, now_ms(), &nonce) {
                    p = p.with_str(&k, &val);
                }
                let r = call_typed(c.call_method(s("public_get_auth"), &[p.into_value_object()])).await.map_err(map_err)?;
                keycheck::deribit(&r).ok_or_else(unreadable)
            }
            core => {
                let (name, p) = match core {
                    Core::Bitget(_) => call("private_spot_get_v2_spot_account_info", Params::new()),
                    Core::Gate(_) => call("private_account_get_main_keys", Params::new()),
                    Core::Bingx(_) => call("account_v1_private_get_account_api_permissions", Params::new()),
                    Core::Woo(_) => call("v3_private_get_account_credentials", Params::new()),
                    _ => return Err(E::Rejected { code: 0, msg: "no key verifier".into() }),
                };
                let r = on!(core, c => call_typed(c.call_method(s(name), &[p.into_value_object()])).await).map_err(map_err)?;
                let perms = match vid {
                    "bitget" => keycheck::bitget(&r),
                    "gate" => keycheck::gate(&r, &cred.api_key),
                    "bingx" => keycheck::bingx(&r),
                    "woo" => keycheck::woo(&r, &cred.api_key),
                    _ => None,
                };
                perms.ok_or_else(unreadable)
            }
        }
    }
}

/// Bybit `user/query-api` → what the key may do. `Wallet` rights:
/// `Withdraw`, and `AccountTransfer` / `SubMemberTransfer` (funds moved to
/// another account without a withdrawal).
pub fn bybit_perms(r: &Value) -> KeyPerms {
    let res = get(r, "result");
    let read_only = num(get(res, "readOnly")).unwrap_or(1.0) != 0.0;
    let perms = get(res, "permissions");
    let has = |group: &str, p: &str| match get(perms, group) {
        Value::Arr(a) => a.iter().any(|x| text(x).as_deref() == Some(p)),
        _ => false,
    };
    let trade = !read_only && (has("ContractTrade", "Order") || has("ContractTrade", "Position") || has("Derivatives", "DerivativesTrade"));
    KeyPerms {
        trade,
        withdraw: has("Wallet", "Withdraw"),
        transfer: has("Wallet", "AccountTransfer") || has("Wallet", "SubMemberTransfer"),
    }
}

/// A raw position-mode answer → hedge mode. None when unreadable.
pub fn raw_hedged(venue: &str, r: &Value) -> Option<bool> {
    let d = get(r, "data");
    match venue {
        // {"data": {"posMode": "one_way_mode" | "hedge_mode"}}
        "bitget" => text(get(d, "posMode")).map(|m| m == "hedge_mode"),
        // {"position_mode": "single" | "dual" | "split", "in_dual_mode": bool}
        "gate" => text(get(r, "position_mode"))
            .map(|m| m != "single")
            .or_else(|| match get(r, "in_dual_mode") {
                Value::Bool(b) => Some(*b),
                _ => None,
            }),
        // {"data": {"positionMode": "ONE_WAY" | "HEDGE_MODE"}}
        "woo" => text(get(d, "positionMode")).map(|m| m != "ONE_WAY"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "ccxt_m8_tests.rs"]
mod m8_tests;

#[cfg(test)]
#[path = "ccxt_gap_tests.rs"]
mod gap_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn cred(id: &str, secret: &str) -> ExchangeCredential {
        ExchangeCredential {
            exchange_id: id.into(),
            label: "t".into(),
            api_key: "k".into(),
            api_secret: secret.into(),
            passphrase: Some("p".into()),
            permission: crate::vault::model::CredentialPermission::TradeOnly,
            added_at: 0,
            updated_at: None,
            key_type: Default::default(),
            exchange_created_at: None,
            ip_restricted: None,
            region: None,
        }
    }

    #[test]
    fn an_rsa_secret_never_builds_a_client() {
        let pem = "-----BEGIN RSA PRIVATE KEY-----\nMIIB\n-----END RSA PRIVATE KEY-----";
        assert!(is_rsa_secret(pem));
        assert!(is_rsa_secret("-----BEGIN PRIVATE KEY-----"));
        assert!(!is_rsa_secret("hmacSecret123"));
        assert!(new_core("bybit", &cred("bybit", pem)).is_none());
        for id in CCXT_VENUES {
            assert!(new_core(id, &cred(id, pem)).is_none(), "{id}");
        }
        assert!(new_core("bybit", &cred("bybit", "hmacSecret123")).is_some());
    }

    #[test]
    fn symbols_round_trip() {
        assert_eq!(unified_symbol("BTCUSDT").as_deref(), Some("BTC/USDT:USDT"));
        assert_eq!(unified_symbol("1000PEPEUSDT").as_deref(), Some("1000PEPE/USDT:USDT"));
        assert_eq!(unified_symbol("BTCUSDC"), None);
        assert_eq!(unified_symbol("USDT"), None);
        assert_eq!(exchange_symbol("BTC/USDT:USDT"), "BTCUSDT");
        assert_eq!(exchange_symbol("ETH/USDT"), "ETHUSDT");
    }

    #[test]
    fn client_ids_fit_every_venue_and_stay_deterministic() {
        let id = venue_client_id("as12345678-3-2");
        assert_eq!(id, "as12345678x3x2");
        assert!(id.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_eq!(venue_client_id(&"a".repeat(60)).len(), 32);
        assert_eq!(venue_client_id("ae-x"), venue_client_id("ae-x"));
    }

    #[test]
    fn protective_ids_carry_time_and_kind() {
        let id = protective_id(1_759_700_000_123, Protective::TakeProfit);
        assert_eq!(protective_parts(id), (1_759_700_000_123, Protective::TakeProfit));
        let id = protective_id(1_759_700_000_123, Protective::Stop);
        assert!(matches!(protective_parts(id).1, Protective::Stop));
        assert!(id > 0);
    }

    #[test]
    fn okx_contracts_are_never_one_lot_short() {
        // A plain float division lands under a whole contract on these.
        assert_eq!(contracts_for(0.3, 0.1, 1.0), 3.0);
        assert_eq!(contracts_for(4.3, 0.1, 1.0), 43.0, "a size read from the account round-trips");
        assert_eq!(contracts_for(0.0003, 0.0001, 1.0), 3.0);
        assert_eq!(contracts_for(0.299, 0.1, 0.01), 2.99);
        // A real fraction still floors: never more than asked.
        assert_eq!(contracts_for(0.35, 0.1, 1.0), 3.0);
        assert_eq!(contracts_for(0.05, 0.1, 1.0), 0.0, "below one contract");
        // Every whole contract count at ctVal 0.1 survives qty = n * 0.1.
        for n in 1..=20_000u32 {
            let qty = f64::from(n) * 0.1;
            assert_eq!(contracts_for(qty, 0.1, 1.0), f64::from(n), "{n} contracts");
        }
        // Base-coin venues (Bybit: contract size 1) on a 0.001 step.
        assert_eq!(contracts_for(0.003, 1.0, 0.001), 0.003);
        assert_eq!(contracts_for(0.0039, 1.0, 0.001), 0.003);
        // No step known: the plain division, as before.
        assert_eq!(contracts_for(0.25, 1.0, 0.0), 0.25);
        assert_eq!(step_decimals(1.0), 0);
        assert_eq!(step_decimals(0.01), 2);
        assert_eq!(step_decimals(0.0001), 4);
    }

    #[test]
    fn bybit_hedge_mode_comes_from_the_position_index() {
        let rows = |idx: &[i64]| {
            let list: Vec<serde_json::Value> = idx.iter().map(|i| serde_json::json!({"symbol": "BTCUSDT", "positionIdx": i, "size": "0"})).collect();
            Value::from(serde_json::json!({"retCode": 0, "result": {"category": "linear", "list": list}}))
        };
        assert_eq!(bybit_hedged(&rows(&[0])), Some(false), "one-way");
        assert_eq!(bybit_hedged(&rows(&[1, 2])), Some(true), "hedge");
        assert_eq!(bybit_hedged(&rows(&[])), None, "nothing to judge from");
        assert_eq!(bybit_hedged(&Value::from(serde_json::json!({"retCode": 10001}))), None);
    }

    fn dict(p: Params) -> Value {
        p.into_value_object()
    }

    #[test]
    fn bybit_breakeven_is_one_stop_slot_update() {
        let p = dict(bybit_move_stop_params("BTCUSDT", "61234.5"));
        for (k, want) in [("category", "linear"), ("symbol", "BTCUSDT"), ("tpslMode", "Full"), ("stopLoss", "61234.5"), ("slTriggerBy", "LastPrice")] {
            assert_eq!(text(get(&p, k)).as_deref(), Some(want), "{k}");
        }
        assert_eq!(num(get(&p, "positionIdx")), Some(0.0), "one-way slot");
        // Never touches the take-profit slot, and never writes "0" (a cancel).
        assert!(matches!(get(&p, "takeProfit"), Value::Null));
        assert!(bybit_not_modified(r#"bybit {"retCode":34040,"retMsg":"not modified"}"#));
        assert!(!bybit_not_modified("10001 params error"));
        // Take-profit slot: its own fields, last price too; a float that is
        // not exact at the tick is printed at it.
        let tp = dict(bybit_slot_params("ETHUSDT", false, &price_text(0.1 + 0.2, 0.01)));
        assert_eq!(text(get(&tp, "takeProfit")).as_deref(), Some("0.30"));
        assert_eq!(text(get(&tp, "tpTriggerBy")).as_deref(), Some("LastPrice"));
        assert!(matches!(get(&tp, "stopLoss"), Value::Null));
    }

    #[test]
    fn bybit_margin_mode_is_read_and_never_switched() {
        let info = |v: serde_json::Value| Value::from(serde_json::json!({"retCode": 0, "result": v}));
        assert_eq!(bybit_account_refusal(&info(serde_json::json!({"marginMode": "ISOLATED_MARGIN", "unifiedMarginStatus": 5}))), Ok(None));
        assert_eq!(bybit_account_refusal(&info(serde_json::json!({"marginMode": "REGULAR_MARGIN", "unifiedMarginStatus": 6}))), Ok(Some("bybitNeedsIsolatedMargin")));
        assert_eq!(bybit_account_refusal(&info(serde_json::json!({"marginMode": "PORTFOLIO_MARGIN", "unifiedMarginStatus": 4}))), Ok(Some("bybitNeedsIsolatedMargin")));
        assert_eq!(bybit_account_refusal(&info(serde_json::json!({"marginMode": "ISOLATED_MARGIN", "unifiedMarginStatus": 1}))), Ok(Some("bybitClassicAccount")));
        assert_eq!(bybit_account_refusal(&info(serde_json::json!({"unifiedMarginStatus": 5}))), Err(()), "no margin mode: unreadable, never ready");
        assert_eq!(bybit_account_refusal(&Value::Null), Err(()));
        for key in ACCOUNT_SETUP_KEYS {
            assert!(matches!(account_setup_refused(key), E::Rejected { code: CODE_ACCOUNT_SETUP, .. }));
        }
        // The app has no call that switches Bybit's account-wide margin mode.
        let src = include_str!("ccxt.rs");
        let call = ["set_margin_mode", "("].concat();
        assert_eq!(src.matches(&call).count(), 1, "only the generic SetMode venues call it");
        assert!(!src.contains(&["private_post_v5_account_set_", "margin_mode"].concat()));
    }

    /// Every account refusal reaches the user in words: errors.*,
    /// strategy.notes.* and the readiness row's preflight.codes.*.
    #[test]
    fn every_account_refusal_key_has_its_text() {
        let en: serde_json::Value = serde_json::from_str(include_str!("../../../../src/i18n/locales/en/en.json")).unwrap();
        for key in ACCOUNT_SETUP_KEYS.iter().chain(["liveVenueAccountUnread"].iter()) {
            assert!(en["errors"][key].is_string(), "errors.{key}");
        }
        for key in ACCOUNT_SETUP_KEYS {
            assert!(en["strategy"]["notes"][key].is_string(), "strategy.notes.{key}");
            assert!(en["preflight"]["codes"][key].is_string(), "preflight.codes.{key}");
        }
        for key in ["accountReady", "accountUnread"] {
            assert!(en["preflight"]["codes"][key].is_string(), "preflight.codes.{key}");
        }
    }

    #[test]
    fn bitget_unified_accounts_are_refused_and_classic_ones_pass() {
        let r = |mode: &str| Value::from(serde_json::json!({"code": "00000", "data": {"accountMode": mode}}));
        assert_eq!(bitget_account_refusal(&r("unified")), Ok(Some("bitgetUnifiedAccount")));
        assert_eq!(bitget_account_refusal(&r("hybrid")), Ok(Some("bitgetUnifiedAccount")));
        assert_eq!(bitget_account_refusal(&r("upgrading")), Ok(Some("bitgetAccountSwitching")));
        assert_eq!(bitget_account_refusal(&r("switching")), Ok(Some("bitgetAccountSwitching")));
        assert_eq!(bitget_account_refusal(&r("classic")), Ok(None));
        assert_eq!(bitget_account_refusal(&Value::from(serde_json::json!({"code": "00000", "data": {}}))), Err(()), "unreadable, never ready");
        assert!(bitget_not_unified(r#"bitget {"code":"25245","msg":"not the unified account mode"}"#));
        assert!(!bitget_not_unified("40037 apikey does not exist"));
    }

    #[test]
    fn gate_leverage_answer_says_whether_the_position_is_isolated() {
        let j = |v: serde_json::Value| Value::from(v);
        assert_eq!(gate_leverage_isolated(&j(serde_json::json!({"contract": "BTC_USDT", "leverage": "2", "pos_margin_mode": "isolated"}))), Some(true));
        assert_eq!(gate_leverage_isolated(&j(serde_json::json!({"leverage": "2", "pos_margin_mode": "cross"}))), Some(false), "pos_margin_mode decides");
        assert_eq!(gate_leverage_isolated(&j(serde_json::json!({"leverage": "3"}))), Some(true), "older answer: leverage > 0");
        assert_eq!(gate_leverage_isolated(&j(serde_json::json!({"leverage": "0", "cross_leverage_limit": "3"}))), Some(false));
        assert_eq!(gate_leverage_isolated(&j(serde_json::json!([{"leverage": "2", "mode": "dual_long"}]))), Some(true));
        assert_eq!(gate_leverage_isolated(&j(serde_json::json!({"contract": "BTC_USDT"}))), None);
        // Position mode: single is one-way; dual and dual_plus are hedge.
        assert_eq!(raw_hedged("gate", &j(serde_json::json!({"position_mode": "dual_plus"}))), Some(true));
    }

    #[test]
    fn bitget_moves_its_stop_in_place() {
        let p = dict(bitget_modify_tpsl_params("BTCUSDT", "1234567", "61234.5"));
        for (k, want) in [
            ("marginCoin", "USDT"),
            ("productType", "USDT-FUTURES"),
            ("symbol", "BTCUSDT"),
            ("orderId", "1234567"),
            ("triggerPrice", "61234.5"),
            ("triggerType", "fill_price"),
            ("size", ""),
        ] {
            assert_eq!(text(get(&p, k)).as_deref(), Some(want), "{k}");
        }
        assert_eq!(caps::caps("bitget").unwrap().stop_move, caps::StopMove::InPlace);
        // Demo trading: ccxt derives the same product type from the market.
        let core = new_core("bitget", &cred("bitget", "hmacSecret123")).expect("client");
        let Core::Bitget(c) = core else { unreachable!() };
        let market = Value::from(serde_json::json!({"spot": false, "settle": "USDT", "linear": true}));
        let got = c.handle_product_type_and_params(&[market, Value::Null]);
        let first = match &got {
            Value::Arr(a) => a.first().cloned().unwrap_or(Value::Null),
            _ => Value::Null,
        };
        assert_eq!(text(&first).as_deref(), Some(BITGET_PRODUCT_TYPE), "{got:?}");
    }

    #[test]
    fn a_protected_bybit_position_never_reads_as_no_open_order() {
        let pos = |size: &str, sl: &str, tp: &str| {
            Value::from(serde_json::json!({"result": {"list": [{"symbol": "BTCUSDT", "size": size, "stopLoss": sl, "takeProfit": tp, "positionIdx": 0}]}}))
        };
        assert_eq!(bybit_position_levels(&pos("0.01", "60000", "")), 1);
        assert_eq!(bybit_position_levels(&pos("0.01", "60000", "70000")), 2);
        assert_eq!(bybit_position_levels(&pos("0", "", "")), 0, "flat: nothing rests");
        // The slot stop is not listed as a conditional order: still counted.
        assert_eq!(bybit_order_count(0, 0, 1), 1);
        // Listed as well: not counted twice.
        assert_eq!(bybit_order_count(0, 1, 1), 1);
        assert_eq!(bybit_order_count(2, 0, 0), 2, "a flat symbol with the user's own orders");
        assert_eq!(bybit_order_count(0, 0, 0), 0);
    }

    #[test]
    fn bybit_stop_is_read_from_the_open_row() {
        let r = |rows: serde_json::Value| Value::from(serde_json::json!({"retCode": 0, "result": {"list": rows}}));
        let moved = r(serde_json::json!([{"symbol": "BTCUSDT", "positionIdx": 0, "size": "0.01", "stopLoss": "61234.5", "takeProfit": "65000"}]));
        assert_eq!(bybit_open_stop(&moved), Some(61234.5));
        // A flat row (size 0) or an empty slot ("0" / "") is not a stop.
        assert_eq!(bybit_open_stop(&r(serde_json::json!([{"size": "0", "stopLoss": "61234.5"}]))), None);
        assert_eq!(bybit_open_stop(&r(serde_json::json!([{"size": "0.01", "stopLoss": "0"}]))), None);
        assert_eq!(bybit_open_stop(&r(serde_json::json!([{"size": "0.01", "stopLoss": ""}]))), None);
        assert_eq!(bybit_open_stop(&Value::from(serde_json::json!({"retCode": 10001}))), None);
    }

    #[test]
    fn a_move_counts_only_when_the_level_reads_back() {
        assert!(stop_reads_at(Some(61234.5), 61234.5, 0.1));
        assert!(stop_reads_at(Some(61234.54), 61234.5, 0.1), "venue rounding inside half a tick");
        assert!(!stop_reads_at(Some(60000.0), 61234.5, 0.1), "still the original stop");
        assert!(!stop_reads_at(None, 61234.5, 0.1), "no stop at all");
        assert!(stop_reads_at(Some(0.3), 0.1 + 0.2, 0.0));
        assert_eq!(price_text(0.1 + 0.2, 0.1), "0.3");
        assert_eq!(price_text(61234.5, 0.1), "61234.5");
        assert_eq!(price_text(2.0, 1.0), "2");
    }

    #[test]
    fn caps_cover_every_ccxt_venue() {
        // Binance, OKX and Hyperliquid have native clients.
        let mut from_caps: Vec<&str> = caps::VENUES.iter().map(|v| v.id).filter(|id| !matches!(*id, "binance" | "okx" | "hyperliquid")).collect();
        let mut listed = CCXT_VENUES.to_vec();
        from_caps.sort_unstable();
        listed.sort_unstable();
        assert_eq!(from_caps, listed);
        for id in CCXT_VENUES {
            assert!(new_core(id, &cred(id, "hmacSecret123")).is_some(), "{id} builds a client");
        }
    }

    /// The README's testnet column is what ccxt can actually reach.
    #[test]
    fn sandbox_endpoints_exist_exactly_where_caps_say() {
        let mut wrong = Vec::new();
        for id in CCXT_VENUES {
            let mut core = new_core(id, &cred(id, "hmacSecret123")).expect("client");
            let ok = enable_sandbox(&mut core).is_ok();
            // A test network named in caps must be reachable through ccxt.
            if caps::caps(id).unwrap().testnet.is_some() && !ok {
                wrong.push(id);
            }
        }
        assert!(wrong.is_empty(), "caps name a test network ccxt cannot reach: {wrong:?}");
    }

    /// Read from the client after the switch, not from the caps text: every
    /// host it can reach is a test host, and OKX / Bitget carry their demo
    /// switch. Before 0.4.1 OKX resolved to www.okx.com WITHOUT the demo
    /// header and Bitget to no host at all.
    #[test]
    fn sandbox_clients_resolve_to_test_hosts_only() {
        for id in CCXT_VENUES {
            let mut core = new_core(id, &cred(id, "hmacSecret123")).expect("client");
            let prod = resolved_endpoint(&core);
            assert!(testnet_endpoint_check(id, &prod).is_err(), "{id}: production must never pass: {prod:?}");
            enable_sandbox(&mut core).expect("sandbox");
            let e = resolved_endpoint(&core);
            assert_eq!(testnet_endpoint_check(id, &e), Ok(()), "{id}: {e:?}");
        }
        assert!(!CCXT_VENUES.contains(&"okx"), "OKX has no ccxt client since 0.4.1");
        // Bybit Demo trading (ALEPH_EDGE_BYBIT_DEMO=1): api-demo only, and
        // the demo switch counts as the sandbox flag.
        let mut demo = new_core("bybit", &cred("bybit", "hmacSecret123")).expect("client");
        enable_bybit_demo(&mut demo).expect("demo");
        let e = resolved_endpoint(&demo);
        assert_eq!(e.hosts, vec!["api-demo.bybit.com".to_string()], "{e:?}");
        assert_eq!(testnet_endpoint_check("bybit", &e), Ok(()));
        assert!(enable_bybit_demo(&mut new_core("gate", &cred("gate", "hmacSecret123")).unwrap()).is_err());
        let okx = |hdr| ResolvedEndpoint { hosts: vec!["www.okx.com".into()], simulated_header: hdr, sandbox_option: false, sandbox_flag: true };
        assert!(testnet_endpoint_check("okx", &okx(false)).is_err(), "the demo host without its header is production");
        assert!(testnet_endpoint_check("okx", &okx(true)).is_ok());
        // OKX orders go to the native client: the dry run checks its host.
        use crate::exchange::venue::okx::native_endpoint;
        for base in ["https://openapi.okx.com", "https://www.okx.com"] {
            assert_eq!(testnet_endpoint_check("okx", &native_endpoint(base, true)), Ok(()), "{base}");
            assert!(testnet_endpoint_check("okx", &native_endpoint(base, false)).is_err(), "{base} without demo is production");
        }
        assert_eq!(native_endpoint("https://openapi.okx.com", true).hosts, vec!["openapi.okx.com".to_string()]);
        for other in ["https://eea.okx.com", "https://tr.okx.com", "https://my.okx.com"] {
            assert!(testnet_endpoint_check("okx", &native_endpoint(other, true)).is_err(), "{other}");
        }
        let gate = |h: &str| ResolvedEndpoint { hosts: vec![h.into()], simulated_header: false, sandbox_option: true, sandbox_flag: true };
        assert!(testnet_endpoint_check("gate", &gate("api.gateio.ws")).is_err());
        assert!(testnet_endpoint_check("gate", &gate("api-testnet.gateapi.io")).is_ok());
        assert!(testnet_endpoint_check("binance", &gate("demo-fapi.binance.com")).is_err(), "not a ccxt venue");
        assert_eq!(host_of("https://api-testnet.{hostname}/v5", "bybit.com").as_deref(), Some("api-testnet.bybit.com"));
        assert_eq!(host_of("https://Test.Deribit.com:443", "x").as_deref(), Some("test.deribit.com"));
    }

    #[test]
    fn usdc_and_usd_perps_map_back_to_the_signal_symbol() {
        assert_eq!(exchange_symbol("BTC/USDC:USDC"), "BTCUSDT");
        assert_eq!(exchange_symbol("ETH/USD:USD"), "ETHUSDT");
        assert_eq!(caps::unified_symbol_for(caps::caps("deribit").unwrap().margin, "BTCUSDT").as_deref(), Some("BTC/USDC:USDC"));
        assert!(caps::caps("krakenfutures").is_none(), "price data / paper only: no order module");
    }

    #[test]
    fn positions_are_read_in_base_coin_with_their_side() {
        let list = Value::from(serde_json::json!([
            {"symbol": "ETH/USDT:USDT", "contracts": 3.0, "contractSize": 0.01, "side": "long", "entryPrice": 4000.0},
            {"symbol": "BTC/USDT:USDT", "contracts": 0.0, "contractSize": 0.001, "side": "long"},
            {"symbol": "BTC/USDT:USDT", "contracts": 7.0, "contractSize": 0.001, "side": "short", "entryPrice": 80000.0}
        ]));
        let h = held_in(&list, "BTC/USDT:USDT").unwrap();
        assert!((h.amt + 0.007).abs() < 1e-12 && h.entry == 80000.0);
        let e = held_in(&list, "ETH/USDT:USDT").unwrap();
        assert!((e.amt - 0.03).abs() < 1e-12);
        assert_eq!(held_in(&list, "SOL/USDT:USDT"), None);
        assert_eq!(held_in(&Value::Null, "BTC/USDT:USDT"), None);
    }

    #[test]
    fn hedge_mode_is_read_from_each_venues_own_answer() {
        let j = |v: serde_json::Value| Value::from(v);
        assert_eq!(raw_hedged("bitget", &j(serde_json::json!({"data": {"posMode": "hedge_mode"}}))), Some(true));
        assert_eq!(raw_hedged("bitget", &j(serde_json::json!({"data": {"posMode": "one_way_mode"}}))), Some(false));
        assert_eq!(raw_hedged("gate", &j(serde_json::json!({"position_mode": "single", "in_dual_mode": false}))), Some(false));
        assert_eq!(raw_hedged("gate", &j(serde_json::json!({"position_mode": "dual"}))), Some(true));
        assert_eq!(raw_hedged("gate", &j(serde_json::json!({"in_dual_mode": true}))), Some(true));
        assert_eq!(raw_hedged("woo", &j(serde_json::json!({"data": {"positionMode": "ONE_WAY"}}))), Some(false));
        assert_eq!(raw_hedged("woo", &j(serde_json::json!({"data": {"positionMode": "HEDGE_MODE"}}))), Some(true));
        assert_eq!(raw_hedged("woo", &j(serde_json::json!({"code": 200}))), None, "unreadable: unknown, never one-way");
        assert_eq!(raw_hedged("bitget", &Value::Null), None);
    }

    #[test]
    fn bybit_transfer_rights_count_as_transfer() {
        let r = |wallet: &[&str], read_only: i64| {
            Value::from(serde_json::json!({"retCode": 0, "result": {"readOnly": read_only, "permissions": {"ContractTrade": ["Order", "Position"], "Wallet": wallet}}}))
        };
        assert_eq!(bybit_perms(&r(&[], 0)), KeyPerms { trade: true, withdraw: false, transfer: false });
        assert!(bybit_perms(&r(&["Withdraw"], 0)).withdraw);
        assert!(bybit_perms(&r(&["AccountTransfer"], 0)).transfer);
        assert!(bybit_perms(&r(&["SubMemberTransfer"], 0)).transfer);
        assert!(!bybit_perms(&r(&[], 1)).trade, "read-only key");
    }

    #[test]
    fn errors_map_onto_the_engines_vocabulary() {
        let e = |kind: &str| map_err(ExchangeError::new(kind, "x".to_string()));
        assert!(matches!(e("OrderNotFound"), E::Rejected { code: -2013, .. }));
        assert!(matches!(e("AuthenticationError"), E::InvalidCredentials { .. }));
        assert!(matches!(e("PermissionDenied"), E::InvalidCredentials { .. }));
        assert_eq!(e("RateLimitExceeded"), E::RateLimited);
        assert_eq!(e("RequestTimeout"), E::Unknown);
        assert_eq!(e("ExchangeNotAvailable"), E::Unknown);
        assert_eq!(e("NetworkError"), E::NetworkUnavailable);
        assert!(matches!(e("InsufficientFunds"), E::Rejected { code: 0, .. }));
        assert!(unsupported_listing(&ExchangeError::new("NotSupported", String::new())));
        assert!(!unsupported_listing(&ExchangeError::new("NetworkError", String::new())));
    }

    #[test]
    fn a_bybit_stop_overwritten_by_a_newer_one_is_gone_not_cancelled() {
        let old = protective_id(1_759_700_000_000, Protective::Stop);
        let new = protective_id(1_759_700_060_000, Protective::Stop);
        // keep_stop's move: the new stop wrote the slot, then the old is cancelled.
        assert!(bybit_superseded(Some(new), old), "the old id must not clear the new stop");
        assert!(!bybit_superseded(Some(new), new), "cancelling the current stop clears the slot");
        assert!(!bybit_superseded(None, old), "no record: not superseded; the cancel then reads the position (bybit_slots::cancel_plan)");
        let v = CcxtVenues::default();
        let c = cred("bybit", "s");
        let rec = Slot { id: new, trigger: 61_000.0 };
        v.set_slot(&c, "BTCUSDT", Protective::Stop, Some(rec));
        assert_eq!(v.slot(&c, "BTCUSDT", Protective::Stop), Some(rec));
        assert_eq!(v.slot_id(&c, "BTCUSDT", Protective::Stop), Some(new));
        assert_eq!(v.slot(&c, "BTCUSDT", Protective::TakeProfit), None, "each slot on its own");
        assert_eq!(v.slot(&c, "ETHUSDT", Protective::Stop), None);
        v.set_slot(&c, "BTCUSDT", Protective::Stop, None);
        assert_eq!(v.slot(&c, "BTCUSDT", Protective::Stop), None);
    }

    #[test]
    fn dry_run_read_backs_parse_each_venues_answer() {
        let list = Value::from(serde_json::json!([
            {"symbol": "BTC/USDT:USDT", "contracts": 3.0, "contractSize": 0.01, "side": "long", "entryPrice": 90000.0}
        ]));
        let d = position_detail_in(&list, "BTC/USDT:USDT", 0.01).unwrap();
        assert_eq!((d.contracts, d.contract_size, d.market_contract_size), (3.0, 0.01, 0.01));
        assert!((d.base - 0.03).abs() < 1e-12 && d.entry == 90000.0);
        assert_eq!(position_detail_in(&list, "ETH/USDT:USDT", 1.0), None);
        let j = |v: serde_json::Value| Value::from(v);
        assert!(generic_closes_position("bingx", &j(serde_json::json!({"closePosition": "true"}))));
        assert!(generic_closes_position("bingx", &j(serde_json::json!({"closePosition": true}))));
        assert!(!generic_closes_position("bingx", &j(serde_json::json!({"closePosition": "false"}))));
        assert!(generic_closes_position("bitget", &j(serde_json::json!({"planType": "pos_loss"}))));
        assert!(!generic_closes_position("bitget", &j(serde_json::json!({"planType": "normal_plan"}))));
        assert!(!generic_closes_position("gate", &j(serde_json::json!({"planType": "pos_loss"}))));
    }

    #[test]
    fn hashed_ids_are_stable_and_positive() {
        assert_eq!(id_hash("12345"), 12345);
        let a = id_hash("1e2f-uuid-like");
        assert_eq!(a, id_hash("1e2f-uuid-like"));
        assert!(a >= 0);
    }
}

