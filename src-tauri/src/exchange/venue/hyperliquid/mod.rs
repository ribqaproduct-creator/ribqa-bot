//! Hyperliquid: our own signed client (0.4.1, WP9), not ccxt. ccxt signs
//! Hyperliquid with k256 0.13 (RUSTSEC-2026-0387); ours signs with k256 0.14
//! (`sign.rs`, the Python SDK's test vectors byte for byte).
//!
//! Perpetuals on the first perp dex, USDC margined, isolated margin, one-way
//! positions. The engine's vocabulary is Binance's (quantities in base coin,
//! statuses NEW / FILLED / CANCELED, `-2013` = no such order); this module
//! converts. docs/hyperliquid.md lists what was built and what only the
//! testnet dry run can settle.
//!
//! The key: the vault keeps the account's wallet address in `api_key` and
//! the API wallet's private key in `api_secret`. An API wallet ("agent") is
//! approved on hyperliquid.xyz by the account; it can trade for the account.
//! The main wallet's own key is refused (`key_check`).
//!
//! Safety rules kept from the Binance and OKX paths:
//! - every order carries our client id (`cloid`, 0x + 32 hex): entries a
//!   stable hash of the engine's id, stops `0xa7…`, closes `0xa8…`;
//! - an entry whose reply was lost is never sent again: it carries
//!   `expiresAfter`, we wait until that has passed and look it up by cloid;
//!   `unknownOid` after the deadline = never placed. Only a connect failure
//!   before sending is "never sent" (M8);
//! - a stop counts only once it reads back resting at its level;
//! - after an entry fills, the position must read isolated; one that does
//!   not is closed and live entries stop for the session.

pub mod http;
pub mod parse;
pub mod rules;
pub mod sign;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::exchange::model::{BinanceKeyCheckError as E, FuturesAccount};
use crate::exchange::providers::binance_fills::UserTrade;
use crate::exchange::providers::binance_http::RequestClass;
use crate::exchange::providers::binance_parse::{OrderFill, OrderState, RecentOrder};
use crate::exchange::providers::binance_requests::Protective;
use crate::exchange::providers::binance_rules::SymbolRules;
use crate::exchange::venue::ccxt::{PositionDetail, ResolvedEndpoint, StopDetail};
use crate::exchange::venue::okx::http::{HttpWire, Wire};
use crate::vault::model::ExchangeCredential;

use http::{first_status, Transport};
use parse::Order;
use rules::Asset;
use sign::Mp;

/// The app's codes for refusals made here, not by Hyperliquid.
pub const CODE_PREFLIGHT: i64 = -9201;
pub const CODE_ISOLATED_REFUSED: i64 = -9202;
/// A lost entry Hyperliquid does not know once its deadline passed.
pub const CODE_EXPIRED_UNPLACED: i64 = -9203;

/// UI code: Hyperliquid would not give this account isolated margin.
pub const ISOLATED_REFUSED_CODE: &str = "hlIsolatedRefused";

/// Key-check refusals (`errors.<code>` in every locale).
pub const KEY_MALFORMED: &str = "hlKeyMalformed";
pub const WALLET_MALFORMED: &str = "hlWalletMalformed";
pub const MAIN_WALLET_KEY: &str = "hlMainWalletKey";
pub const AGENT_NOT_APPROVED: &str = "hlAgentNotApproved";
pub const AGENT_EXPIRED: &str = "hlAgentExpired";
pub const WALLET_NOT_USER: &str = "hlWalletNotUser";

/// Asset list read again after this long (and at once after a price/size
/// rejection).
const META_TTL_MS: u64 = 10 * 60_000;
const PREFLIGHT_TTL_MS: u64 = 10 * 60_000;
/// After `expiresAfter`, how long before `unknownOid` is believed. Our
/// clock against Hyperliquid's and the last hop (no server time is read;
/// docs/hyperliquid.md).
pub const EXP_GRACE_MS: u64 = 10_000;
/// The SDK's market order: a limit 5% through the mid, IOC.
pub const MARKET_SLIPPAGE: f64 = 0.05;
/// The limit of a market stop: Hyperliquid fills market TP/SL within 10%
/// of the trigger (docs, order types); ours says the same.
pub const STOP_SLIPPAGE: f64 = 0.10;
const READS: u32 = 3;
const READ_PAUSE_MS: u64 = 300;

const PROTECTIVE_TAG: &str = "a7";
const CLOSE_TAG: &str = "a8";

fn rejected(code: i64, msg: impl Into<String>) -> E {
    E::Rejected { code, msg: msg.into() }
}

/// `0x` + 40 hex, lower case; None for anything else.
pub fn parse_address(s: &str) -> Option<String> {
    let t = s.trim();
    let h = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X"))?;
    (h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("0x{}", h.to_ascii_lowercase()))
}

fn is_cloid(s: &str) -> bool {
    s.len() == 34 && s.starts_with("0x") && s[2..].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The cloid an engine id is sent as: a cloid unchanged, anything else
/// the first 16 bytes of its keccak hash with the top bit cleared (so it
/// never looks like a stop `0xa7…` or a close `0xa8…`). Stable, idempotent.
pub fn cloid_for(id: &str) -> String {
    let lower = id.to_ascii_lowercase();
    if is_cloid(&lower) {
        return lower;
    }
    let mut h = sign::keccak(id.as_bytes());
    h[0] &= 0x7f;
    format!("0x{}", sign::hex(&h[..16]))
}

/// The cloid of protective id `id`.
pub fn protective_cloid(id: i64) -> String {
    format!("0x{PROTECTIVE_TAG}{:030x}", id.max(0) as u64)
}

fn close_cloid(n: u64) -> String {
    format!("0x{CLOSE_TAG}{:030x}", n)
}

fn reads_at(read: Option<f64>, want: f64, tick: f64) -> bool {
    let tol = if tick > 0.0 { tick / 2.0 } else { want.abs() * 1e-9 };
    read.is_some_and(|l| (l - want).abs() <= tol)
}

/// One order in wire form, keys in the SDK's order (a, b, p, s, r, t, c).
pub fn order_wire(asset: u32, buy: bool, px: &str, sz: &str, reduce: bool, t: Mp, cloid: &str) -> Mp {
    Mp::Map(vec![
        ("a", Mp::UInt(asset.into())),
        ("b", Mp::Bool(buy)),
        ("p", Mp::s(px)),
        ("s", Mp::s(sz)),
        ("r", Mp::Bool(reduce)),
        ("t", t),
        ("c", Mp::s(cloid)),
    ])
}

pub fn order_action(order: Mp, grouping: &str) -> Mp {
    Mp::Map(vec![("type", Mp::s("order")), ("orders", Mp::Arr(vec![order])), ("grouping", Mp::s(grouping))])
}

pub fn ioc() -> Mp {
    Mp::Map(vec![("limit", Mp::Map(vec![("tif", Mp::s("Ioc"))]))])
}

/// A market trigger (`isMarket`, `triggerPx`, `tpsl`). Triggers fire on the
/// mark price (docs, TP/SL orders).
pub fn trigger(px: &str, stop: bool) -> Mp {
    Mp::Map(vec![(
        "trigger",
        Mp::Map(vec![("isMarket", Mp::Bool(true)), ("triggerPx", Mp::s(px)), ("tpsl", Mp::s(if stop { "sl" } else { "tp" }))]),
    )])
}

/// What the key check learned.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyFacts {
    /// The API wallet's address (derived from the key; safe to show).
    pub agent: String,
    /// Why this key may not trade, or None.
    pub refusal: Option<&'static str>,
}

struct Keys {
    wallet: String,
    key: k256::ecdsa::SigningKey,
}

fn keys(cred: &ExchangeCredential) -> Result<Keys, E> {
    let wallet = parse_address(&cred.api_key).ok_or(E::InvalidCredentials { code: 0, msg: WALLET_MALFORMED.into() })?;
    let key = sign::signing_key(&cred.api_secret).map_err(|_| E::InvalidCredentials { code: 0, msg: KEY_MALFORMED.into() })?;
    Ok(Keys { wallet, key })
}

pub struct HlCore<W: Wire> {
    pub t: Transport<W>,
    meta: Mutex<Option<(u64, Arc<Vec<Asset>>)>>,
    /// expiresAfter of every order sent in this session, by cloid.
    exps: Mutex<HashMap<String, u64>>,
    preflight: Mutex<HashMap<String, (u64, Option<&'static str>)>>,
    last_protective: AtomicI64,
    close_n: AtomicU64,
    isolated_refused: AtomicBool,
}

impl<W: Wire> HlCore<W> {
    pub fn new(t: Transport<W>) -> Self {
        Self {
            t,
            meta: Mutex::new(None),
            exps: Mutex::new(HashMap::new()),
            preflight: Mutex::new(HashMap::new()),
            last_protective: AtomicI64::new(0),
            close_n: AtomicU64::new(0),
            isolated_refused: AtomicBool::new(false),
        }
    }

    // ---- plumbing -------------------------------------------------------

    async fn info(&self, body: Value, class: RequestClass) -> Result<Value, E> {
        self.t.info(&body, class).await
    }

    async fn act(&self, k: &Keys, action: &Mp, class: RequestClass, expires: Option<u64>) -> Result<Value, E> {
        let r = self.t.exchange(&k.key, action, class, expires).await;
        if let Err(E::Rejected { msg, .. }) = &r {
            let m = msg.to_ascii_lowercase();
            if m.contains("tick size") || m.contains("invalid size") || m.contains("asset") {
                self.invalidate();
            }
        }
        r
    }

    pub fn isolated_refused(&self) -> bool {
        self.isolated_refused.load(Ordering::Relaxed)
    }

    /// Where this client sends its requests (the dry run's test-network
    /// check). Hyperliquid's testnet is its own host; no switch beside it.
    pub fn endpoint(&self) -> ResolvedEndpoint {
        let rest = self.t.base.split_once("://").map_or(self.t.base.as_str(), |(_, r)| r);
        let host = rest.split(['/', '?', '#', ':']).next().unwrap_or_default().to_ascii_lowercase();
        ResolvedEndpoint {
            hosts: if host.is_empty() { Vec::new() } else { vec![host] },
            simulated_header: false,
            sandbox_option: false,
            sandbox_flag: !self.t.mainnet,
        }
    }

    pub fn invalidate(&self) {
        *self.meta.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }

    pub async fn assets(&self) -> Result<Arc<Vec<Asset>>, E> {
        let now = self.t.now();
        if let Some((at, list)) = self.meta.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
            if now.saturating_sub(*at) < META_TTL_MS {
                return Ok(list.clone());
            }
        }
        let v = self.info(json!({"type": "metaAndAssetCtxs"}), RequestClass::Other).await?;
        let list = Arc::new(rules::parse_assets(&v));
        if list.is_empty() {
            return Err(E::Unknown);
        }
        *self.meta.lock().unwrap_or_else(|p| p.into_inner()) = Some((now, list.clone()));
        Ok(list)
    }

    pub async fn asset(&self, symbol: &str) -> Result<Asset, E> {
        let list = self.assets().await?;
        rules::find(&list, symbol).cloned().ok_or_else(|| rejected(-1121, format!("{symbol} is not a Hyperliquid perpetual")))
    }

    fn next_protective_id(&self) -> i64 {
        let base = self.t.now() as i64 * 10;
        let mut cur = self.last_protective.load(Ordering::Relaxed);
        loop {
            let next = base.max(cur + 10);
            match self.last_protective.compare_exchange(cur, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => return next,
                Err(seen) => cur = seen,
            }
        }
    }

    fn next_close_cloid(&self) -> String {
        let n = self.close_n.fetch_add(1, Ordering::Relaxed) % 1000;
        close_cloid(self.t.now() * 1000 + n)
    }

    fn remember_exp(&self, cl: &str, exp: u64) {
        let mut m = self.exps.lock().unwrap_or_else(|p| p.into_inner());
        if m.len() > 10_000 {
            m.clear();
        }
        m.insert(cl.to_string(), exp);
    }

    fn past_deadline(&self, cl: &str) -> bool {
        let exp = self.exps.lock().unwrap_or_else(|p| p.into_inner()).get(cl).copied();
        exp.is_some_and(|e| self.t.now() > e + EXP_GRACE_MS)
    }

    // ---- reads -------------------------------------------------------------

    async fn order(&self, wallet: &str, cloid: &str, class: RequestClass) -> Result<Option<Order>, E> {
        let v = self.info(json!({"type": "orderStatus", "user": wallet, "oid": cloid}), class).await?;
        match v.get("status").and_then(Value::as_str) {
            Some("unknownOid") => Ok(None),
            Some("order") => parse::order_status_reply(&v).map(Some).ok_or(E::Unknown),
            _ => Err(E::Unknown),
        }
    }

    async fn fills(&self, wallet: &str) -> Result<HashMap<u64, parse::FillSum>, E> {
        let v = self.info(json!({"type": "userFills", "user": wallet}), RequestClass::Protective).await?;
        Ok(parse::fills_by_oid(&v))
    }

    async fn state(&self, wallet: &str) -> Result<Value, E> {
        self.info(json!({"type": "clearinghouseState", "user": wallet}), RequestClass::Other).await
    }

    async fn position(&self, wallet: &str, coin: &str) -> Result<Option<parse::Position>, E> {
        Ok(parse::positions(&self.state(wallet).await?).into_iter().find(|p| p.coin == coin))
    }

    async fn open_orders_of(&self, wallet: &str, coin: &str) -> Result<Vec<Order>, E> {
        let v = self.info(json!({"type": "frontendOpenOrders", "user": wallet}), RequestClass::Protective).await?;
        Ok(parse::open_orders(&v, coin))
    }

    async fn mid(&self, coin: &str, class: RequestClass) -> Result<f64, E> {
        let v = self.info(json!({"type": "allMids"}), class).await?;
        let px = v.get(coin).map(rules::num).unwrap_or(0.0);
        if px > 0.0 {
            Ok(px)
        } else {
            Err(rejected(0, format!("no mid price for {coin}")))
        }
    }

    // ---- key and account ----------------------------------------------------

    /// The read-only check of a key: the address is a wallet, the key is not
    /// that wallet's own, its address is an API wallet the account approved
    /// (`userRole`), not expired (`extraAgents`), and the account reads.
    pub async fn key_check(&self, cred: &ExchangeCredential) -> Result<KeyFacts, E> {
        let refuse = |agent: String, code| Ok(KeyFacts { agent, refusal: Some(code) });
        let Some(wallet) = parse_address(&cred.api_key) else { return refuse(String::new(), WALLET_MALFORMED) };
        let Ok(key) = sign::signing_key(&cred.api_secret) else { return refuse(String::new(), KEY_MALFORMED) };
        let agent = sign::address_of(&key);
        if agent == wallet {
            return refuse(agent, MAIN_WALLET_KEY);
        }
        let (agent_role, master) = parse::user_role(&self.info(json!({"type": "userRole", "user": agent}), RequestClass::Other).await?);
        if agent_role == "user" {
            // Some account's own key, not an API wallet.
            return refuse(agent, MAIN_WALLET_KEY);
        }
        if agent_role != "agent" || master.as_deref() != Some(wallet.as_str()) {
            return refuse(agent, AGENT_NOT_APPROVED);
        }
        let (wallet_role, _) = parse::user_role(&self.info(json!({"type": "userRole", "user": wallet}), RequestClass::Other).await?);
        if wallet_role != "user" {
            return refuse(agent, WALLET_NOT_USER);
        }
        let extras = parse::extra_agents(&self.info(json!({"type": "extraAgents", "user": wallet}), RequestClass::Other).await?);
        if extras.iter().any(|(a, until)| *a == agent && *until > 0 && *until <= self.t.now()) {
            return refuse(agent, AGENT_EXPIRED);
        }
        self.state(&wallet).await?;
        self.assets().await?;
        Ok(KeyFacts { agent, refusal: None })
    }

    /// The key check's verdict, cached, before any new exposure.
    async fn entry_gate(&self, cred: &ExchangeCredential) -> Result<(), E> {
        if self.isolated_refused() {
            return Err(rejected(CODE_ISOLATED_REFUSED, ISOLATED_REFUSED_CODE));
        }
        let now = self.t.now();
        let cache_key = format!("{}|{}", cred.api_key.trim().to_ascii_lowercase(), cred.label);
        let cached = self.preflight.lock().unwrap_or_else(|p| p.into_inner()).get(&cache_key).copied();
        let verdict = match cached {
            Some((at, v)) if now.saturating_sub(at) < PREFLIGHT_TTL_MS => v,
            _ => {
                let v = self.key_check(cred).await?.refusal;
                self.preflight.lock().unwrap_or_else(|p| p.into_inner()).insert(cache_key, (now, v));
                v
            }
        };
        match verdict {
            None => Ok(()),
            Some(code) => Err(rejected(CODE_PREFLIGHT, code)),
        }
    }

    pub async fn futures_account(&self, cred: &ExchangeCredential) -> Result<FuturesAccount, E> {
        let k = keys(cred)?;
        Ok(parse::futures_account(&self.state(&k.wallet).await?))
    }

    /// One-way positions only.
    pub async fn hedge_mode(&self, _cred: &ExchangeCredential) -> Result<bool, E> {
        Ok(false)
    }

    pub async fn symbol_rules(&self, symbol: &str) -> Result<SymbolRules, E> {
        Ok(self.asset(symbol).await?.rules())
    }

    /// Isolated margin is chosen with the leverage (`updateLeverage`,
    /// `isCross: false`); this is the gate before an entry.
    pub async fn set_isolated(&self, cred: &ExchangeCredential, _symbol: &str) -> Result<(), E> {
        self.entry_gate(cred).await
    }

    /// `updateLeverage` isolated, then read back (`activeAssetData`): a
    /// coin that still reads cross is refused before any entry.
    pub async fn set_leverage(&self, cred: &ExchangeCredential, symbol: &str, leverage: u8) -> Result<(), E> {
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        if a.max_leverage > 0.0 && f64::from(leverage) > a.max_leverage {
            return Err(rejected(-4028, format!("leverage {leverage}x is above {}'s maximum {}x", a.coin, a.max_leverage)));
        }
        let action = Mp::Map(vec![
            ("type", Mp::s("updateLeverage")),
            ("asset", Mp::UInt(a.index.into())),
            ("isCross", Mp::Bool(false)),
            ("leverage", Mp::UInt(leverage.into())),
        ]);
        first_status(&self.act(&k, &action, RequestClass::Other, None).await?)?;
        if let Ok(v) = self.info(json!({"type": "activeAssetData", "user": k.wallet, "coin": a.coin}), RequestClass::Other).await {
            if parse::leverage_type(&v).is_some_and(|t| t != "isolated") {
                return Err(rejected(CODE_ISOLATED_REFUSED, format!("{} reads cross margin after the leverage update", a.coin)));
            }
        }
        Ok(())
    }

    // ---- orders ------------------------------------------------------------

    /// Every resting order on the coin, regular and trigger: a protected
    /// position never reads "no open order".
    pub async fn open_order_count(&self, cred: &ExchangeCredential, symbol: &str) -> Result<usize, E> {
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        Ok(self.open_orders_of(&k.wallet, &a.coin).await?.len())
    }

    /// The order the engine sent with `client_id`. An order of this session
    /// Hyperliquid does not know once its deadline has passed was never
    /// placed: `EXPIRED`. Before that it is "does not exist" (-2013).
    pub async fn order_by_client_id(&self, cred: &ExchangeCredential, _symbol: &str, client_id: &str) -> Result<OrderState, E> {
        let k = keys(cred)?;
        let cl = cloid_for(client_id);
        match self.order(&k.wallet, &cl, RequestClass::Protective).await? {
            Some(o) => {
                let fills = if o.executed() > 0.0 { self.fills(&k.wallet).await?.get(&o.oid).copied() } else { None };
                Ok(parse::order_state(&o, fills))
            }
            None if self.past_deadline(&cl) => Ok(OrderState { status: "EXPIRED".into(), fill: None }),
            None => Err(rejected(-2013, "order does not exist")),
        }
    }

    pub async fn recent_orders(&self, cred: &ExchangeCredential, symbol: &str) -> Result<Vec<RecentOrder>, E> {
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        let rows = self.info(json!({"type": "historicalOrders", "user": k.wallet}), RequestClass::Other).await?;
        let fills = self.fills(&k.wallet).await?;
        Ok(parse::recent_orders(&rows, &a.coin, &fills))
    }

    /// The fill of an accepted IOC order from its status line, or read.
    async fn fill_of(&self, k: &Keys, cl: &str, status: &Value) -> Result<OrderFill, E> {
        if let Some(f) = status.get("filled") {
            let qty = rules::num(f.get("totalSz").unwrap_or(&Value::Null));
            let px = rules::num(f.get("avgPx").unwrap_or(&Value::Null));
            if qty > 0.0 && px > 0.0 {
                return Ok(OrderFill { order_id: parse::uint(f, "oid") as i64, avg_price: px, executed_qty: qty });
            }
        }
        self.read_fill(k, cl).await
    }

    /// Reads an order by cloid until it is done: filled (or IOC-cancelled
    /// after a part) = the fill; cancelled with nothing = refused.
    async fn read_fill(&self, k: &Keys, cl: &str) -> Result<OrderFill, E> {
        for i in 0..READS + 2 {
            if i > 0 {
                self.t.wire.sleep(READ_PAUSE_MS).await;
            }
            let Ok(Some(o)) = self.order(&k.wallet, cl, RequestClass::Protective).await else { continue };
            if o.status == "open" {
                continue;
            }
            let fills = self.fills(&k.wallet).await?.get(&o.oid).copied();
            return match parse::order_state(&o, fills).fill {
                Some(f) => Ok(f),
                None if o.executed() > 0.0 => Err(E::Unknown),
                None => Err(rejected(0, format!("order {} ended {} unfilled", o.oid, o.status))),
            };
        }
        Err(E::Unknown)
    }

    /// A sent order whose reply was lost (M8): wait past its expiresAfter,
    /// then look it up by cloid. Found = its fill; `unknownOid` = never
    /// placed; a failed read stays `Unknown`. Never sent again.
    async fn resolve_lost(&self, k: &Keys, cl: &str, exp: u64) -> Result<OrderFill, E> {
        let now = self.t.now();
        if now <= exp + EXP_GRACE_MS {
            self.t.wire.sleep(exp + EXP_GRACE_MS + 1 - now).await;
        }
        match self.order(&k.wallet, cl, RequestClass::Protective).await {
            Ok(Some(_)) => self.read_fill(k, cl).await,
            Ok(None) => Err(rejected(CODE_EXPIRED_UNPLACED, "order expired unplaced (expiresAfter passed, Hyperliquid does not know it)")),
            Err(_) => Err(E::Unknown),
        }
    }

    /// An IOC limit `MARKET_SLIPPAGE` through the mid, as the SDK's market
    /// order, with expiresAfter.
    async fn market(&self, k: &Keys, a: &Asset, buy: bool, sz: &str, cl: &str, reduce: bool) -> Result<OrderFill, E> {
        let class = if reduce { RequestClass::Protective } else { RequestClass::Open };
        let mid = self.mid(&a.coin, class).await?;
        let px = a.price_text(if buy { mid * (1.0 + MARKET_SLIPPAGE) } else { mid * (1.0 - MARKET_SLIPPAGE) });
        let action = order_action(order_wire(a.index, buy, &px, sz, reduce, ioc(), cl), "na");
        let exp = self.t.expires_after();
        self.remember_exp(cl, exp);
        match self.act(k, &action, class, Some(exp)).await {
            Ok(resp) => {
                let st = first_status(&resp)?;
                self.fill_of(k, cl, &st).await
            }
            Err(E::Unknown) => self.resolve_lost(k, cl, exp).await,
            Err(e) => Err(e),
        }
    }

    pub async fn open_market(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64, client_id: &str) -> Result<OrderFill, E> {
        self.entry_gate(cred).await?;
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        let sz = a.size_text(qty).ok_or_else(|| rejected(-4164, format!("{qty} is below one lot of {}", a.coin)))?;
        let fill = self.market(&k, &a, long, &sz, &cloid_for(client_id), false).await?;
        // The go/no-go: the position must be isolated.
        if let Ok(Some(p)) = self.position(&k.wallet, &a.coin).await {
            if !p.margin.is_empty() && p.margin != "isolated" {
                self.isolated_refused.store(true, Ordering::Relaxed);
                return match self.reduce_market_all(cred, symbol, long, fill.executed_qty).await {
                    Ok(_) => Err(rejected(CODE_ISOLATED_REFUSED, format!("the position opened as {}; closed", p.margin))),
                    Err(_) => Ok(fill),
                };
            }
        }
        Ok(fill)
    }

    /// Reduce-only IOC close of `qty`. A refusal because the position is
    /// smaller (or the other side) re-reads it and closes what is there,
    /// once.
    pub async fn reduce_market(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, E> {
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        let sz = a.size_text(qty).ok_or_else(|| rejected(-4164, "below one lot"))?;
        match self.market(&k, &a, !long, &sz, &self.next_close_cloid(), true).await {
            Err(E::Rejected { code: -2022, msg }) => match self.position(&k.wallet, &a.coin).await? {
                Some(p) if (p.szi > 0.0) == long => {
                    let held = a.size_text(p.szi.abs()).ok_or_else(|| rejected(-2022, msg.clone()))?;
                    self.market(&k, &a, !long, &held, &self.next_close_cloid(), true).await
                }
                _ => Err(rejected(-2022, msg)),
            },
            other => other,
        }
    }

    /// One part: Hyperliquid has no separate market maximum.
    pub async fn reduce_market_all(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, E> {
        self.reduce_market(cred, symbol, long, qty).await
    }

    // ---- protection ----------------------------------------------------------

    /// Reads a just-placed (or modified) trigger back: resting at `want`.
    async fn read_back(&self, k: &Keys, a: &Asset, cl: &str, want: f64) -> Result<(), E> {
        let mut last = E::Unknown;
        for i in 0..READS {
            if i > 0 {
                self.t.wire.sleep(READ_PAUSE_MS).await;
            }
            match self.order(&k.wallet, cl, RequestClass::Protective).await {
                Ok(Some(o)) if o.status == "open" => {
                    return if reads_at(o.trigger, want, a.tick_at(want)) {
                        Ok(())
                    } else {
                        Err(rejected(0, format!("{cl} reads {:?}, not {want}", o.trigger)))
                    };
                }
                Ok(Some(o)) => return Err(rejected(0, format!("{cl} not resting after placement ({})", o.status))),
                Ok(None) => last = E::Unknown,
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn trigger_wire(a: &Asset, long: bool, level: f64, stop: bool, cl: &str) -> Mp {
        // The closing side; its limit STOP_SLIPPAGE through the trigger.
        let close_buy = !long;
        let limit = a.price_text(if close_buy { level * (1.0 + STOP_SLIPPAGE) } else { level * (1.0 - STOP_SLIPPAGE) });
        // Size "0" with positionTpsl: the whole position, whatever its size.
        order_wire(a.index, close_buy, &limit, "0", true, trigger(&a.price_text(level), stop), cl)
    }

    /// A whole-position market stop or take-profit (`positionTpsl`), read
    /// back resting at its level before it counts.
    async fn place_trigger(&self, k: &Keys, a: &Asset, long: bool, level: f64, stop: bool) -> Result<i64, E> {
        let level = a.price(level);
        let id = self.next_protective_id();
        let cl = protective_cloid(id);
        let action = order_action(Self::trigger_wire(a, long, level, stop, &cl), "positionTpsl");
        match self.act(k, &action, RequestClass::Protective, None).await {
            Ok(resp) => {
                first_status(&resp)?;
                self.read_back(k, a, &cl, level).await.map(|()| id)
            }
            // Lost reply: it may be there. Found resting = placed.
            Err(E::Unknown) => self.read_back(k, a, &cl, level).await.map(|()| id),
            Err(e) => Err(e),
        }
    }

    pub async fn place_protective(&self, cred: &ExchangeCredential, symbol: &str, long: bool, kind: Protective, level: f64) -> Result<i64, E> {
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        self.place_trigger(&k, &a, long, level, kind == Protective::Stop).await
    }

    /// The breakeven move: the stop modified in place (same cloid), read
    /// back; same id. If the modify is refused or does not read back, a new
    /// stop is placed and read back, then the old one cancelled (never a
    /// moment without a stop); the new id.
    pub async fn move_stop(&self, cred: &ExchangeCredential, symbol: &str, id: i64, level: f64) -> Result<i64, E> {
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        let cl = protective_cloid(id);
        let cur = self.order(&k.wallet, &cl, RequestClass::Protective).await?.filter(|o| o.status == "open");
        let Some(cur) = cur else { return Err(rejected(-2013, format!("{cl} is not resting"))) };
        // The stop closes the side opposite to its own.
        let long = !cur.buy;
        let level = a.price(level);
        let action = Mp::Map(vec![("type", Mp::s("modify")), ("oid", Mp::s(&cl)), ("order", Self::trigger_wire(&a, long, level, true, &cl))]);
        let sent = self.act(&k, &action, RequestClass::Protective, None).await.and_then(|r| first_status(&r).map(|_| ()));
        if !matches!(sent, Err(E::RateLimited)) && self.read_back(&k, &a, &cl, level).await.is_ok() {
            return Ok(id);
        }
        if let Err(E::RateLimited) = sent {
            return Err(E::RateLimited);
        }
        let new_id = self.place_trigger(&k, &a, long, level, true).await?;
        // The old one goes only once the new one rests.
        let _ = self.cancel_cloid(&k, &a, &cl).await;
        Ok(new_id)
    }

    async fn cancel_cloid(&self, k: &Keys, a: &Asset, cl: &str) -> Result<(), E> {
        let action = Mp::Map(vec![
            ("type", Mp::s("cancelByCloid")),
            ("cancels", Mp::Arr(vec![Mp::Map(vec![("asset", Mp::UInt(a.index.into())), ("cloid", Mp::s(cl))])])),
        ]);
        let sent = self.act(k, &action, RequestClass::Protective, None).await.and_then(|r| first_status(&r).map(|_| ()));
        match sent {
            Ok(()) | Err(E::Rejected { code: -2013, .. }) => Ok(()),
            Err(e) => match self.order(&k.wallet, cl, RequestClass::Protective).await {
                Ok(Some(o)) if o.status != "open" => Ok(()),
                Ok(None) => Ok(()),
                _ => Err(e),
            },
        }
    }

    /// Cancels a protective id. Already gone = done.
    pub async fn cancel_protective(&self, cred: &ExchangeCredential, symbol: &str, id: i64) -> Result<(), E> {
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        self.cancel_cloid(&k, &a, &protective_cloid(id)).await
    }

    /// `algo_status` with the trigger while it rests.
    pub async fn algo_read(&self, cred: &ExchangeCredential, _symbol: &str, id: i64) -> Result<(String, Option<f64>), E> {
        let k = keys(cred)?;
        match self.order(&k.wallet, &protective_cloid(id), RequestClass::Protective).await? {
            Some(o) => {
                let st = parse::stop_status(&o.status);
                Ok((st.to_string(), if st == "NEW" { o.trigger } else { None }))
            }
            None => Err(rejected(-2013, "stop does not exist")),
        }
    }

    pub async fn algo_status(&self, cred: &ExchangeCredential, symbol: &str, id: i64) -> Result<String, E> {
        self.algo_read(cred, symbol, id).await.map(|(s, _)| s)
    }

    /// Cancels every resting order on the coin, then confirms none is left.
    pub async fn cancel_symbol_orders(&self, cred: &ExchangeCredential, symbol: &str) -> Result<(), E> {
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        let open = self.open_orders_of(&k.wallet, &a.coin).await?;
        if open.is_empty() {
            return Ok(());
        }
        for chunk in open.chunks(20) {
            let cancels = chunk.iter().map(|o| Mp::Map(vec![("a", Mp::UInt(a.index.into())), ("o", Mp::UInt(o.oid))])).collect();
            let action = Mp::Map(vec![("type", Mp::s("cancel")), ("cancels", Mp::Arr(cancels))]);
            let _ = self.act(&k, &action, RequestClass::Protective, None).await;
        }
        let left = self.open_orders_of(&k.wallet, &a.coin).await?.len();
        if left == 0 {
            Ok(())
        } else {
            Err(rejected(0, format!("{left} order(s) still open on {}", a.coin)))
        }
    }

    /// Fills since `start_ms` (`userFillsByTime`, 2000 a page).
    pub async fn user_trades(&self, cred: &ExchangeCredential, symbol: &str, start_ms: u64) -> Result<Vec<UserTrade>, E> {
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        let mut out = Vec::new();
        let mut from = start_ms;
        for _ in 0..10 {
            let v = self.info(json!({"type": "userFillsByTime", "user": k.wallet, "startTime": from}), RequestClass::Other).await?;
            let n = v.as_array().map_or(0, Vec::len);
            let last = v.as_array().and_then(|r| r.iter().map(|f| parse::uint(f, "time")).max()).unwrap_or(0);
            out.extend(parse::user_trades(&v, &a.coin));
            if n < 2000 || last < from {
                break;
            }
            from = last + 1;
        }
        out.sort_by_key(|t| t.time);
        out.dedup_by_key(|t| t.id);
        Ok(out)
    }

    // ---- read-backs for the venue dry run (read-only) ---------------------

    pub async fn last_price(&self, symbol: &str) -> Result<f64, E> {
        let a = self.asset(symbol).await?;
        self.mid(&a.coin, RequestClass::Other).await
    }

    pub async fn position_detail(&self, cred: &ExchangeCredential, symbol: &str) -> Result<Option<PositionDetail>, E> {
        let k = keys(cred)?;
        let a = self.asset(symbol).await?;
        Ok(self.position(&k.wallet, &a.coin).await?.map(|p| PositionDetail {
            contracts: p.szi.abs(),
            contract_size: 1.0,
            market_contract_size: 1.0,
            base: p.szi,
            entry: p.entry,
        }))
    }

    pub async fn stop_detail(&self, cred: &ExchangeCredential, _symbol: &str, id: i64) -> Result<Option<StopDetail>, E> {
        let k = keys(cred)?;
        Ok(self.order(&k.wallet, &protective_cloid(id), RequestClass::Protective).await?.and_then(|o| stop_detail_of(&o)))
    }
}

/// Pure: a trigger order while it rests. A positionTpsl order carries no
/// size (it closes the position).
pub fn stop_detail_of(o: &Order) -> Option<StopDetail> {
    if o.status != "open" {
        return None;
    }
    Some(StopDetail {
        venue_order_id: o.oid.to_string(),
        trigger: o.trigger?,
        amount_base: (o.orig_sz > 0.0 && !o.position_tpsl).then_some(o.orig_sz),
        closes_position: o.position_tpsl,
        reduce_only: o.reduce_only,
    })
}

/// The Hyperliquid clients of this process: one per base, so a testnet
/// client can never size a mainnet order.
pub struct HlVenue {
    client: reqwest::Client,
    cores: Mutex<HashMap<String, Arc<HlCore<HttpWire>>>>,
}

impl HlVenue {
    pub fn new(client: reqwest::Client) -> Self {
        Self { client, cores: Mutex::new(HashMap::new()) }
    }

    pub fn core(&self) -> Arc<HlCore<HttpWire>> {
        let base = crate::app::endpoints::hyperliquid_base();
        let mut cores = self.cores.lock().unwrap_or_else(|p| p.into_inner());
        cores.entry(base.clone()).or_insert_with(|| Arc::new(HlCore::new(Transport::new(HttpWire { client: self.client.clone() }, &base)))).clone()
    }
}

#[cfg(test)]
mod tests;
