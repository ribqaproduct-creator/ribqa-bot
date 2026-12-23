//! Native OKX order path (v0.4.0, owner decision 8 Dec 2026): USDT-margined
//! linear perpetuals on the global site, isolated margin, net position mode,
//! one full-position TP/SL algo per position. Signed with our own client
//! (`http.rs`), not ccxt: we need to tell "never connected" from "sent, reply
//! lost", send `expTime`, and put our own client id on every order.
//!
//! The engine's vocabulary is Binance's (quantities in base coin, statuses
//! NEW / FILLED / CANCELED, `-2013` = no such order); this module converts.
//! docs/okx.md lists what was built, the decisions and the deviations from
//! the plan; docs/okx-demo-test.md is the owner's demo run.
//!
//! Safety rules kept from the Binance path:
//! - every order carries our client id: entries the engine's (`ae…`, cut to
//!   32 letters and digits), closes `ar{ms}{n}`, algos `ap{id}`;
//! - an entry whose reply was lost is never sent again: we wait until its
//!   `expTime` has passed and look it up by client id; "does not exist"
//!   after the deadline means it was never placed;
//! - a protective algo counts only once it reads back live at its level;
//!   `order_failed` reads `FAILED`, which the engine treats as no stop;
//! - after an entry fills, the position must read `isolated`; one that does
//!   not is closed and live entries stop for the session (the owner's
//!   go/no-go on isolated margin).

pub mod http;
pub mod parse;
pub mod region;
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
use crate::exchange::providers::binance_rules::{close_parts, SymbolRules};
use crate::exchange::venue::caps::{client_id_for, ClientIdForm};
use crate::exchange::venue::keycheck::KeyPerms;
use crate::vault::model::ExchangeCredential;

use http::{HttpWire, Keys, Transport, Wire, WireMethod};
use parse::{AccountConfig, Algo};
use rules::Instrument;

/// The app's code for a refusal made here, not by OKX (`setup_failure_skip`).
pub const CODE_PREFLIGHT: i64 = -9101;
pub const CODE_ISOLATED_REFUSED: i64 = -9102;
pub const CODE_REGION: i64 = -9103;

/// Instrument rules are read again after this long (and at once after a
/// size or instrument rejection).
const INSTRUMENTS_TTL_MS: u64 = 10 * 60_000;
/// The account preflight is read again after this long.
const PREFLIGHT_TTL_MS: u64 = 10 * 60_000;
/// After `expTime`, how long before "does not exist" is believed (OKX's
/// clock and ours, and the order's last hop).
const EXP_GRACE_MS: u64 = 2_000;
/// Fill read-backs after an accepted market order.
const FILL_READS: u32 = 5;
const FILL_READ_PAUSE_MS: u64 = 300;
/// Read-backs of an algo after its placement.
const ALGO_READS: u32 = 3;

const ALGO_PREFIX: &str = "ap";
const CLOSE_PREFIX: &str = "ar";

/// Why real money may not be switched on for this OKX key, or None (sync:
/// the arm gates call it, with `OkxVenue::isolated_refused`). Region from
/// the key form, and the isolated go/no-go. The account preflight (Futures
/// mode, net mode, KYC, trade-only) ran when the key was checked and runs
/// again before each entry.
pub fn live_refusal(cred: &ExchangeCredential, isolated_refused: bool) -> Option<String> {
    if let Some(code) = region::live_refusal(cred.region.as_deref(), region::TURKEY_LIVE_ALLOWED) {
        return Some(code);
    }
    isolated_refused.then(|| ISOLATED_REFUSED_CODE.to_string())
}

/// UI code: OKX would not give this account isolated margin.
pub const ISOLATED_REFUSED_CODE: &str = "okxIsolatedRefused";

/// What the key check learned (`vault::commands::check_key`).
#[derive(Debug, Clone, PartialEq)]
pub struct KeyFacts {
    pub perms: KeyPerms,
    pub ip_restricted: bool,
    /// Why the account cannot take live orders (preflight), or None.
    pub refusal: Option<&'static str>,
}

fn rejected(code: i64, msg: impl Into<String>) -> E {
    E::Rejected { code, msg: msg.into() }
}

fn keys(cred: &ExchangeCredential) -> Result<Keys<'_>, E> {
    let passphrase = cred.passphrase.as_deref().filter(|p| !p.is_empty()).ok_or(E::InvalidCredentials {
        code: 0,
        msg: "an OKX key needs its passphrase".into(),
    })?;
    Ok(Keys { api_key: &cred.api_key, secret: &cred.api_secret, passphrase })
}

fn txt(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// The algo client id for a protective id: a pair's stop `N` and take-profit
/// `N + 1` share one algo, `ap{N}`.
pub fn algo_cl(id: i64) -> String {
    format!("{ALGO_PREFIX}{}", id - id.rem_euclid(10))
}

/// The protective id an `ap…` client id stands for (its stop leg).
pub fn algo_id_of(cl: &str) -> Option<i64> {
    cl.strip_prefix(ALGO_PREFIX)?.parse().ok()
}

fn is_tp_leg(id: i64) -> bool {
    id.rem_euclid(10) == 1
}

/// A rejection after which the instrument rules may be stale.
fn rules_rejection(e: &E) -> bool {
    matches!(e, E::Rejected { code: 51001 | 51121 | 51202 | 51020, .. })
}

/// Whether a read-back trigger is `want` (within half a tick).
fn reads_at(read: Option<f64>, want: f64, tick: f64) -> bool {
    let tol = if tick > 0.0 { tick / 2.0 } else { want.abs() * 1e-9 };
    read.is_some_and(|l| (l - want).abs() <= tol)
}

pub struct OkxCore<W: Wire> {
    pub t: Transport<W>,
    insts: Mutex<Option<(u64, Arc<Vec<Instrument>>)>>,
    /// expTime of every order sent in this session, by client id.
    exps: Mutex<HashMap<String, u64>>,
    preflight: Mutex<HashMap<String, (u64, Option<&'static str>)>>,
    last_algo: AtomicI64,
    close_n: AtomicU64,
    /// Set when a filled entry did not read back isolated (or OKX answered
    /// 50072): this account does not get isolated margin. Live entries stop
    /// for the session; closing still works.
    isolated_refused: AtomicBool,
}

impl<W: Wire> OkxCore<W> {
    pub fn new(t: Transport<W>) -> Self {
        Self {
            t,
            insts: Mutex::new(None),
            exps: Mutex::new(HashMap::new()),
            preflight: Mutex::new(HashMap::new()),
            last_algo: AtomicI64::new(0),
            close_n: AtomicU64::new(0),
            isolated_refused: AtomicBool::new(false),
        }
    }

    // ---- plumbing -------------------------------------------------------

    async fn get(&self, cred: &ExchangeCredential, path: &str, query: &str, class: RequestClass) -> Result<Vec<Value>, E> {
        self.t.private(&keys(cred)?, WireMethod::Get, path, query, None, class, None).await
    }

    async fn post(&self, cred: &ExchangeCredential, path: &str, body: &Value, class: RequestClass, exp: Option<u64>) -> Result<Vec<Value>, E> {
        let r = self.t.private(&keys(cred)?, WireMethod::Post, path, "", Some(body), class, exp).await;
        if let Err(e) = &r {
            if rules_rejection(e) {
                self.invalidate();
            }
        }
        r
    }

    pub fn isolated_refused(&self) -> bool {
        self.isolated_refused.load(Ordering::Relaxed)
    }

    /// Where this client sends its requests, for the venue dry run's
    /// test-network check (`ccxt::testnet_endpoint_check`): the transport's
    /// own base and demo switch, not ccxt's OKX client (which the dry run
    /// read until 0.4.1 and which names `www.okx.com`).
    pub fn endpoint(&self) -> crate::exchange::venue::ccxt::ResolvedEndpoint {
        native_endpoint(&self.t.base, self.t.demo)
    }

    pub fn invalidate(&self) {
        *self.insts.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }

    pub async fn instruments(&self) -> Result<Arc<Vec<Instrument>>, E> {
        let now = self.t.wire.local_ms();
        if let Some((at, list)) = self.insts.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
            if now.saturating_sub(*at) < INSTRUMENTS_TTL_MS {
                return Ok(list.clone());
            }
        }
        let data = self.t.public("/api/v5/public/instruments?instType=SWAP").await?;
        let list = Arc::new(rules::parse_instruments(&data));
        if list.is_empty() {
            return Err(E::Unknown);
        }
        *self.insts.lock().unwrap_or_else(|p| p.into_inner()) = Some((now, list.clone()));
        Ok(list)
    }

    pub async fn instrument(&self, symbol: &str) -> Result<Instrument, E> {
        let list = self.instruments().await?;
        rules::find(&list, symbol).cloned()
    }

    fn next_algo_id(&self) -> i64 {
        let base = self.t.server_now() as i64 * 10;
        let mut cur = self.last_algo.load(Ordering::Relaxed);
        loop {
            let next = base.max(cur + 10);
            match self.last_algo.compare_exchange(cur, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => return next,
                Err(seen) => cur = seen,
            }
        }
    }

    fn next_close_id(&self) -> String {
        let n = self.close_n.fetch_add(1, Ordering::Relaxed) % 1000;
        format!("{CLOSE_PREFIX}{}{n:03}", self.t.server_now())
    }

    fn remember_exp(&self, cl: &str, exp: u64) {
        let mut m = self.exps.lock().unwrap_or_else(|p| p.into_inner());
        if m.len() > 10_000 {
            m.clear();
        }
        m.insert(cl.to_string(), exp);
    }

    fn exp_of(&self, cl: &str) -> Option<u64> {
        self.exps.lock().unwrap_or_else(|p| p.into_inner()).get(cl).copied()
    }

    // ---- account ---------------------------------------------------------

    pub async fn account_config(&self, cred: &ExchangeCredential) -> Result<AccountConfig, E> {
        let d = self.get(cred, "/api/v5/account/config", "", RequestClass::Other).await?;
        AccountConfig::parse(&d).ok_or(E::Unknown)
    }

    /// The preflight verdict for this key, cached.
    async fn preflight(&self, cred: &ExchangeCredential) -> Result<(), E> {
        let now = self.t.wire.local_ms();
        let cached = self.preflight.lock().unwrap_or_else(|p| p.into_inner()).get(&cred.api_key).copied();
        let verdict = match cached {
            Some((at, v)) if now.saturating_sub(at) < PREFLIGHT_TTL_MS => v,
            _ => {
                let v = self.account_config(cred).await?.refusal(self.t.demo);
                self.preflight.lock().unwrap_or_else(|p| p.into_inner()).insert(cred.api_key.clone(), (now, v));
                v
            }
        };
        match verdict {
            None => Ok(()),
            Some(code) => Err(rejected(CODE_PREFLIGHT, code)),
        }
    }

    /// Region, isolated go/no-go and preflight: before any new exposure.
    async fn entry_gate(&self, cred: &ExchangeCredential) -> Result<(), E> {
        if let Some(code) = region::live_refusal(cred.region.as_deref(), region::TURKEY_LIVE_ALLOWED) {
            return Err(rejected(CODE_REGION, code));
        }
        if self.isolated_refused() {
            return Err(rejected(CODE_ISOLATED_REFUSED, ISOLATED_REFUSED_CODE));
        }
        self.preflight(cred).await
    }

    /// The read-only check of a key (key form, recheck): account config from
    /// the host orders would go to, the instrument list of that host, and a
    /// balance read. No order.
    pub async fn key_check(&self, cred: &ExchangeCredential) -> Result<KeyFacts, E> {
        let cfg = self.account_config(cred).await?;
        self.instrument("BTCUSDT").await?;
        self.get(cred, "/api/v5/account/balance", "ccy=USDT", RequestClass::Other).await?;
        Ok(KeyFacts { perms: cfg.perms(), ip_restricted: cfg.ip_restricted(), refusal: cfg.refusal(self.t.demo) })
    }

    pub async fn hedge_mode(&self, cred: &ExchangeCredential) -> Result<bool, E> {
        Ok(self.account_config(cred).await?.pos_mode == "long_short_mode")
    }

    async fn positions(&self, cred: &ExchangeCredential, inst_id: Option<&str>) -> Result<Vec<parse::Position>, E> {
        let q = match inst_id {
            Some(id) => format!("instType=SWAP&instId={id}"),
            None => "instType=SWAP".to_string(),
        };
        Ok(parse::positions(&self.get(cred, "/api/v5/account/positions", &q, RequestClass::Other).await?))
    }

    pub async fn futures_account(&self, cred: &ExchangeCredential) -> Result<FuturesAccount, E> {
        let balance = self.get(cred, "/api/v5/account/balance", "ccy=USDT", RequestClass::Other).await?;
        let pos = self.positions(cred, None).await?;
        let insts = self.instruments().await?;
        Ok(parse::futures_account(&balance, &pos, &insts))
    }

    pub async fn symbol_rules(&self, symbol: &str) -> Result<SymbolRules, E> {
        Ok(self.instrument(symbol).await?.rules())
    }

    /// Isolated margin is sent on every order (`tdMode`); this is the gate
    /// before an entry: region, the isolated go/no-go, the preflight.
    pub async fn set_isolated(&self, cred: &ExchangeCredential, _symbol: &str) -> Result<(), E> {
        self.entry_gate(cred).await
    }

    /// T11: above the instrument's maximum leverage is refused before
    /// anything is sent (59102, OKX's own code for it).
    pub async fn set_leverage(&self, cred: &ExchangeCredential, symbol: &str, leverage: u8) -> Result<(), E> {
        let inst = self.instrument(symbol).await?;
        if inst.max_lever > 0.0 && f64::from(leverage) > inst.max_lever {
            return Err(rejected(59102, format!("leverage {leverage}x is above {}'s maximum {}x", inst.inst_id, inst.max_lever)));
        }
        let body = json!({"instId": inst.inst_id, "lever": leverage.to_string(), "mgnMode": "isolated"});
        self.post(cred, "/api/v5/account/set-leverage", &body, RequestClass::Other, None).await.map(|_| ())
    }

    // ---- orders ------------------------------------------------------------

    pub async fn open_order_count(&self, cred: &ExchangeCredential, symbol: &str) -> Result<usize, E> {
        let inst = self.instrument(symbol).await?;
        let q = format!("instType=SWAP&instId={}", inst.inst_id);
        let mut n = self.get(cred, "/api/v5/trade/orders-pending", &q, RequestClass::Other).await?.len();
        n += self.pending_algos(cred, &inst.inst_id).await?.len();
        Ok(n)
    }

    /// Resting algos of every kind the app or a user leaves on a symbol.
    async fn pending_algos(&self, cred: &ExchangeCredential, inst_id: &str) -> Result<Vec<Algo>, E> {
        let mut all = Vec::new();
        for ord_type in ["conditional,oco", "trigger"] {
            let q = format!("ordType={ord_type}&instType=SWAP&instId={inst_id}");
            all.extend(parse::algos(&self.get(cred, "/api/v5/trade/orders-algo-pending", &q, RequestClass::Protective).await?));
        }
        Ok(all)
    }

    async fn order_row(&self, cred: &ExchangeCredential, inst: &Instrument, cl: &str) -> Result<Value, E> {
        let q = format!("instId={}&clOrdId={cl}", inst.inst_id);
        let d = self.get(cred, "/api/v5/trade/order", &q, RequestClass::Protective).await?;
        d.into_iter().next().ok_or(rejected(-2013, "order does not exist"))
    }

    /// The order the engine sent with `client_id`. An order of this session
    /// that OKX does not know once its expTime has passed was never placed
    /// and never will be: `EXPIRED` (T12). Before the deadline it is still
    /// "does not exist" (-2013): look again.
    pub async fn order_by_client_id(&self, cred: &ExchangeCredential, symbol: &str, client_id: &str) -> Result<OrderState, E> {
        let inst = self.instrument(symbol).await?;
        let cl = client_id_for(ClientIdForm::Alnum32, client_id);
        match self.order_row(cred, &inst, &cl).await {
            Ok(row) => Ok(parse::order_state(&row, &inst)),
            Err(E::Rejected { code: -2013, .. }) if self.past_deadline(&cl) => Ok(OrderState { status: "EXPIRED".into(), fill: None }),
            Err(e) => Err(e),
        }
    }

    fn past_deadline(&self, cl: &str) -> bool {
        self.exp_of(cl).is_some_and(|exp| self.t.server_now() > exp + EXP_GRACE_MS)
    }

    pub async fn recent_orders(&self, cred: &ExchangeCredential, symbol: &str) -> Result<Vec<RecentOrder>, E> {
        let inst = self.instrument(symbol).await?;
        let q = format!("instType=SWAP&instId={}&limit=100", inst.inst_id);
        let mut rows = parse::recent_orders(&self.get(cred, "/api/v5/trade/orders-history", &q, RequestClass::Other).await?, &inst);
        rows.extend(parse::recent_orders(&self.get(cred, "/api/v5/trade/orders-pending", &q, RequestClass::Other).await?, &inst));
        rows.sort_by_key(|o| o.update_time);
        Ok(rows)
    }

    /// Reads an accepted market order until it is done.
    async fn read_fill(&self, cred: &ExchangeCredential, inst: &Instrument, cl: &str) -> Result<OrderFill, E> {
        let mut last = None;
        for i in 0..FILL_READS {
            if i > 0 {
                self.t.wire.sleep(FILL_READ_PAUSE_MS).await;
            }
            let Ok(row) = self.order_row(cred, inst, cl).await else { continue };
            let st = parse::order_state(&row, inst);
            match (st.status.as_str(), st.fill) {
                ("FILLED" | "CANCELED", Some(f)) => return Ok(f),
                ("CANCELED", None) => return Err(rejected(0, "market order cancelled unfilled")),
                (_, f) => last = f.or(last),
            }
        }
        last.ok_or(E::Unknown)
    }

    /// A sent order whose reply was lost: wait past its expTime, then look.
    /// Found with a fill = the fill; "does not exist" = never placed
    /// (`Rejected`); anything else stays `Unknown` (the engine reads the
    /// position). Never sent again.
    async fn resolve_lost(&self, cred: &ExchangeCredential, inst: &Instrument, cl: &str, exp: u64) -> Result<OrderFill, E> {
        let now = self.t.server_now();
        if now <= exp + EXP_GRACE_MS {
            self.t.wire.sleep(exp + EXP_GRACE_MS + 1 - now).await;
        }
        match self.order_row(cred, inst, cl).await {
            Ok(_) => self.read_fill(cred, inst, cl).await,
            Err(E::Rejected { code: -2013, .. }) => Err(rejected(50037, "order expired unplaced (expTime passed, OKX does not know it)")),
            Err(_) => Err(E::Unknown),
        }
    }

    async fn market(&self, cred: &ExchangeCredential, inst: &Instrument, buy: bool, sz: &str, cl: &str, reduce: bool) -> Result<OrderFill, E> {
        let exp = self.t.exp_deadline().await;
        self.remember_exp(cl, exp);
        let mut body = json!({
            "instId": inst.inst_id,
            "tdMode": "isolated",
            "side": if buy { "buy" } else { "sell" },
            "ordType": "market",
            "sz": sz,
            "clOrdId": cl,
        });
        if reduce {
            body["reduceOnly"] = json!(true);
        }
        let class = if reduce { RequestClass::Protective } else { RequestClass::Open };
        match self.post(cred, "/api/v5/trade/order", &body, class, Some(exp)).await {
            Ok(_) => self.read_fill(cred, inst, cl).await,
            Err(E::Unknown) => self.resolve_lost(cred, inst, cl, exp).await,
            Err(e) => Err(e),
        }
    }

    pub async fn open_market(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64, client_id: &str) -> Result<OrderFill, E> {
        self.entry_gate(cred).await?;
        let inst = self.instrument(symbol).await?;
        let sz = inst.contracts_text(qty).ok_or(rejected(51020, format!("{qty} is below one contract lot of {}", inst.inst_id)))?;
        let cl = client_id_for(ClientIdForm::Alnum32, client_id);
        let fill = match self.market(cred, &inst, long, &sz, &cl, false).await {
            Err(E::Rejected { code: 50072, msg }) => {
                self.isolated_refused.store(true, Ordering::Relaxed);
                return Err(rejected(CODE_ISOLATED_REFUSED, format!("50072: {msg}")));
            }
            other => other?,
        };
        // The go/no-go: the position must be isolated.
        if let Ok(pos) = self.positions(cred, Some(&inst.inst_id)).await {
            if let Some(p) = pos.iter().find(|p| p.inst_id == inst.inst_id) {
                if !p.mgn_mode.is_empty() && p.mgn_mode != "isolated" {
                    self.isolated_refused.store(true, Ordering::Relaxed);
                    return match self.reduce_market_all(cred, symbol, long, fill.executed_qty).await {
                        Ok(_) => Err(rejected(CODE_ISOLATED_REFUSED, format!("the position opened as {}; closed", p.mgn_mode))),
                        // Still open: hand the fill to the engine, which protects it.
                        Err(_) => Ok(fill),
                    };
                }
            }
        }
        Ok(fill)
    }

    /// Reduce-only market close of `qty` base coin, with its own client id.
    /// A reject because the position is smaller than asked (T14: 51169 /
    /// 51170 / 51205 / a size code) re-reads the position and closes what
    /// is really there, once.
    pub async fn reduce_market(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, E> {
        let inst = self.instrument(symbol).await?;
        let sz = inst.contracts_text(qty).ok_or(rejected(51020, "below one contract lot"))?;
        match self.market(cred, &inst, !long, &sz, &self.next_close_id(), true).await {
            Err(E::Rejected { code: 51169 | 51170 | 51205 | 51121 | 51202 | 51008, msg }) => {
                let pos = self.positions(cred, Some(&inst.inst_id)).await?;
                let held = pos.iter().find(|p| p.inst_id == inst.inst_id && (p.pos > 0.0) == long).map(|p| p.pos.abs());
                match held {
                    Some(c) if c > 0.0 => {
                        let actual = rules::price_text(c, inst.lot_sz);
                        self.market(cred, &inst, !long, &actual, &self.next_close_id(), true).await
                    }
                    _ => Err(rejected(51169, msg)),
                }
            }
            other => other,
        }
    }

    /// Closes `qty`, in parts of at most the largest market order (T15).
    pub async fn reduce_market_all(&self, cred: &ExchangeCredential, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, E> {
        let rules = self.symbol_rules(symbol).await?;
        let (mut filled, mut value, mut order_id) = (0.0, 0.0, 0);
        for part in close_parts(qty, rules.market_max_qty, rules.lot) {
            let f = self.reduce_market(cred, symbol, long, part).await?;
            filled += f.executed_qty;
            value += f.executed_qty * f.avg_price;
            order_id = f.order_id;
        }
        if filled <= 0.0 {
            return Err(E::Unknown);
        }
        Ok(OrderFill { order_id, avg_price: value / filled, executed_qty: filled })
    }

    // ---- protection ----------------------------------------------------------

    async fn algo(&self, cred: &ExchangeCredential, cl: &str) -> Result<Algo, E> {
        let d = self.get(cred, "/api/v5/trade/order-algo", &format!("algoClOrdId={cl}"), RequestClass::Protective).await?;
        parse::algos(&d).into_iter().next().ok_or(rejected(-2013, "algo order does not exist"))
    }

    /// Reads a just-placed (or amended) algo back: live at the levels sent.
    async fn read_back(&self, cred: &ExchangeCredential, inst: &Instrument, cl: &str, sl: f64, tp: Option<f64>) -> Result<(), E> {
        let mut last = E::Unknown;
        for i in 0..ALGO_READS {
            if i > 0 {
                self.t.wire.sleep(FILL_READ_PAUSE_MS).await;
            }
            match self.algo(cred, cl).await {
                Ok(a) if parse::leg_status(&a, false) == "NEW" => {
                    let at = reads_at(a.sl_trigger, sl, inst.tick_sz) && tp.map_or(true, |t| reads_at(a.tp_trigger, t, inst.tick_sz));
                    return if at { Ok(()) } else { Err(rejected(0, format!("{cl} reads {:?}/{:?}, not the levels sent", a.sl_trigger, a.tp_trigger))) };
                }
                Ok(a) => return Err(rejected(0, format!("{cl} not live after placement ({})", a.state))),
                Err(e) => last = e,
            }
        }
        Err(match last {
            E::Rejected { code: -2013, .. } => E::Unknown,
            e => e,
        })
    }

    /// One full-position algo: a `conditional` stop, or an `oco` stop and
    /// take-profit (T16, T17). Trigger on the last price (owner decision),
    /// market execution, `cxlOnClosePos` so OKX removes it when the position
    /// closes.
    async fn place_algo(&self, cred: &ExchangeCredential, symbol: &str, long: bool, sl: f64, tp: Option<f64>) -> Result<i64, E> {
        let inst = self.instrument(symbol).await?;
        let id = self.next_algo_id();
        let cl = algo_cl(id);
        let mut body = json!({
            "instId": inst.inst_id,
            "tdMode": "isolated",
            "side": if long { "sell" } else { "buy" },
            "ordType": if tp.is_some() { "oco" } else { "conditional" },
            "closeFraction": "1",
            "reduceOnly": true,
            "cxlOnClosePos": true,
            "algoClOrdId": cl,
            "slTriggerPx": inst.price_text(sl),
            "slOrdPx": "-1",
            "slTriggerPxType": "last",
        });
        if let Some(tp) = tp {
            body["tpTriggerPx"] = json!(inst.price_text(tp));
            body["tpOrdPx"] = json!("-1");
            body["tpTriggerPxType"] = json!("last");
        }
        match self.post(cred, "/api/v5/trade/order-algo", &body, RequestClass::Protective, None).await {
            Ok(_) => self.read_back(cred, &inst, &cl, sl, tp).await.map(|()| id),
            // One full-position TP/SL per position: ours is moved to the
            // levels asked for; someone else's is not touched.
            Err(E::Rejected { code: 51088, msg }) => self.adopt_existing(cred, &inst, sl, tp, msg).await,
            // Lost reply: it may be there. Found live = placed.
            Err(E::Unknown) => self.read_back(cred, &inst, &cl, sl, tp).await.map(|()| id),
            Err(e) => Err(e),
        }
    }

    async fn adopt_existing(&self, cred: &ExchangeCredential, inst: &Instrument, sl: f64, tp: Option<f64>, msg: String) -> Result<i64, E> {
        let pending = self.pending_algos(cred, &inst.inst_id).await?;
        let ours = pending.iter().find(|a| a.close_fraction == "1" && algo_id_of(&a.algo_cl_ord_id).is_some());
        let Some(a) = ours else {
            return Err(rejected(51088, format!("{msg} (a full-position TP/SL that is not this app's is on {})", inst.inst_id)));
        };
        if tp.is_some() && a.ord_type != "oco" {
            return Err(rejected(51088, "this app's stop-only algo is on the position; the take-profit stays in the app"));
        }
        let id = algo_id_of(&a.algo_cl_ord_id).unwrap_or_default();
        self.amend(cred, inst, &a.algo_cl_ord_id, Some(sl), tp).await?;
        Ok(id)
    }

    async fn amend(&self, cred: &ExchangeCredential, inst: &Instrument, cl: &str, sl: Option<f64>, tp: Option<f64>) -> Result<(), E> {
        let mut body = json!({"instId": inst.inst_id, "algoClOrdId": cl});
        if let Some(sl) = sl {
            body["newSlTriggerPx"] = json!(inst.price_text(sl));
            body["newSlOrdPx"] = json!("-1");
            body["newSlTriggerPxType"] = json!("last");
        }
        if let Some(tp) = tp {
            body["newTpTriggerPx"] = json!(inst.price_text(tp));
            body["newTpOrdPx"] = json!("-1");
            body["newTpTriggerPxType"] = json!("last");
        }
        let exp = self.t.exp_deadline().await;
        let sent = self.post(cred, "/api/v5/trade/amend-algos", &body, RequestClass::Protective, Some(exp)).await;
        // T20: what counts is the level OKX shows afterwards. A refused amend
        // with the level already there is success; an accepted one that does
        // not read back is not.
        match (sl, self.algo(cred, cl).await) {
            (Some(sl), Ok(a)) if parse::leg_status(&a, false) == "NEW" && reads_at(a.sl_trigger, sl, inst.tick_sz) => {
                if tp.is_some_and(|t| !reads_at(a.tp_trigger, t, inst.tick_sz)) {
                    return Err(rejected(0, "take-profit not at the level sent"));
                }
                Ok(())
            }
            (Some(_), Ok(a)) => Err(sent.err().unwrap_or_else(|| rejected(0, format!("{cl} reads {:?} after the amend", a.sl_trigger)))),
            (None, Ok(_)) => sent.map(|_| ()),
            (_, Err(e)) => Err(sent.err().unwrap_or(e)),
        }
    }

    pub async fn place_protective(&self, cred: &ExchangeCredential, symbol: &str, long: bool, kind: Protective, trigger: f64) -> Result<i64, E> {
        match kind {
            Protective::Stop => self.place_algo(cred, symbol, long, trigger, None).await,
            // OKX allows one full-position TP/SL per position, so the
            // take-profit rides on the stop's algo (`place_protection_pair`).
            Protective::TakeProfit => Err(rejected(51088, "on OKX the take-profit is placed with the stop as one order")),
        }
    }

    /// Stop and take-profit as one `oco` algo: (stop id, take-profit id).
    pub async fn place_protection_pair(&self, cred: &ExchangeCredential, symbol: &str, long: bool, sl: f64, tp: f64) -> Result<(i64, i64), E> {
        let id = self.place_algo(cred, symbol, long, sl, Some(tp)).await?;
        Ok((id, id + 1))
    }

    /// The breakeven move: the same algo amended, read back; same id.
    pub async fn move_stop(&self, cred: &ExchangeCredential, symbol: &str, id: i64, trigger: f64) -> Result<i64, E> {
        let inst = self.instrument(symbol).await?;
        self.amend(cred, &inst, &algo_cl(id), Some(trigger), None).await?;
        Ok(id)
    }

    /// `algo_status` with the trigger OKX holds for that leg while it rests
    /// (None once it no longer does): the stop the live mirror shows.
    pub async fn algo_read(&self, cred: &ExchangeCredential, _symbol: &str, id: i64) -> Result<(String, Option<f64>), E> {
        let a = self.algo(cred, &algo_cl(id)).await?;
        let tp = is_tp_leg(id);
        let status = parse::leg_status(&a, tp);
        let level = if status == "NEW" { if tp { a.tp_trigger } else { a.sl_trigger } } else { None };
        Ok((status.to_string(), level))
    }

    pub async fn algo_status(&self, cred: &ExchangeCredential, _symbol: &str, id: i64) -> Result<String, E> {
        let a = self.algo(cred, &algo_cl(id)).await?;
        Ok(parse::leg_status(&a, is_tp_leg(id)).to_string())
    }

    /// Cancels a protective id. The take-profit leg of a live pair is
    /// deleted from the algo (the stop stays); anything else cancels the
    /// whole algo. Already gone = done.
    pub async fn cancel_protective(&self, cred: &ExchangeCredential, symbol: &str, id: i64) -> Result<(), E> {
        let cl = algo_cl(id);
        let a = self.algo(cred, &cl).await?;
        if !matches!(a.state.as_str(), "live" | "pause" | "partially_effective") {
            return Ok(());
        }
        let inst = self.instrument(symbol).await?;
        if is_tp_leg(id) && a.ord_type == "oco" && a.sl_trigger.is_some() {
            let body = json!({"instId": inst.inst_id, "algoClOrdId": cl, "newTpTriggerPx": "0", "newTpOrdPx": "0"});
            let exp = self.t.exp_deadline().await;
            let sent = self.post(cred, "/api/v5/trade/amend-algos", &body, RequestClass::Protective, Some(exp)).await;
            return match self.algo(cred, &cl).await {
                Ok(b) if b.tp_trigger.is_none() => Ok(()),
                _ => sent.map(|_| ()),
            };
        }
        let sent = self
            .post(cred, "/api/v5/trade/cancel-algos", &json!([{"instId": inst.inst_id, "algoId": a.algo_id}]), RequestClass::Protective, None)
            .await;
        match sent {
            Ok(_) => Ok(()),
            Err(e) => match self.algo(cred, &cl).await {
                Ok(b) if !matches!(b.state.as_str(), "live" | "pause" | "partially_effective") => Ok(()),
                _ => Err(e),
            },
        }
    }

    /// Cancels every regular and algo order on the symbol (OKX: 20 orders
    /// and 10 algos per request), then confirms none is left.
    pub async fn cancel_symbol_orders(&self, cred: &ExchangeCredential, symbol: &str) -> Result<(), E> {
        let inst = self.instrument(symbol).await?;
        let q = format!("instType=SWAP&instId={}", inst.inst_id);
        let orders = self.get(cred, "/api/v5/trade/orders-pending", &q, RequestClass::Protective).await?;
        for chunk in orders.chunks(20) {
            let body = Value::Array(chunk.iter().map(|o| json!({"instId": inst.inst_id, "ordId": txt(o, "ordId")})).collect());
            let _ = self.post(cred, "/api/v5/trade/cancel-batch-orders", &body, RequestClass::Protective, None).await;
        }
        let algos = self.pending_algos(cred, &inst.inst_id).await?;
        for chunk in algos.chunks(10) {
            let body = Value::Array(chunk.iter().map(|a| json!({"instId": inst.inst_id, "algoId": a.algo_id})).collect());
            let _ = self.post(cred, "/api/v5/trade/cancel-algos", &body, RequestClass::Protective, None).await;
        }
        if orders.is_empty() && algos.is_empty() {
            return Ok(());
        }
        let left = self.get(cred, "/api/v5/trade/orders-pending", &q, RequestClass::Protective).await?.len() + self.pending_algos(cred, &inst.inst_id).await?.len();
        if left == 0 {
            Ok(())
        } else {
            Err(rejected(0, format!("{left} order(s) still open on {}", inst.inst_id)))
        }
    }

    // ---- fills and funding -----------------------------------------------------

    /// Fills since `start_ms` (`fills-history`, 3 months), paged by billId.
    pub async fn user_trades(&self, cred: &ExchangeCredential, symbol: &str, start_ms: u64) -> Result<Vec<UserTrade>, E> {
        let inst = self.instrument(symbol).await?;
        let mut rows: Vec<Value> = Vec::new();
        let mut after = String::new();
        for _ in 0..10 {
            let mut q = format!("instType=SWAP&instId={}&begin={start_ms}&limit=100", inst.inst_id);
            if !after.is_empty() {
                q.push_str(&format!("&after={after}"));
            }
            let page = self.get(cred, "/api/v5/trade/fills-history", &q, RequestClass::Other).await?;
            let n = page.len();
            after = page.last().map(|r| txt(r, "billId")).unwrap_or_default();
            rows.extend(page);
            if n < 100 || after.is_empty() {
                break;
            }
        }
        let mut t = parse::user_trades(&rows, &inst);
        t.sort_by_key(|x| x.time);
        Ok(t)
    }

    /// Funding paid (negative) or received on `symbol` since `start_ms`,
    /// USDT, from the account bills (subType 173 / 174). Not wired yet:
    /// where funding enters the trade record is an open decision (docs/okx.md,
    /// step 9), so only the tests call it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub async fn funding_usdt(&self, cred: &ExchangeCredential, symbol: &str, start_ms: u64) -> Result<f64, E> {
        let inst = self.instrument(symbol).await?;
        let mut bills: Vec<Value> = Vec::new();
        let mut after = String::new();
        for _ in 0..10 {
            let mut q = format!("instType=SWAP&instId={}&begin={start_ms}&limit=100", inst.inst_id);
            if !after.is_empty() {
                q.push_str(&format!("&after={after}"));
            }
            let page = self.get(cred, "/api/v5/account/bills-archive", &q, RequestClass::Other).await?;
            let n = page.len();
            after = page.last().map(|r| txt(r, "billId")).unwrap_or_default();
            bills.extend(page);
            if n < 100 || after.is_empty() {
                break;
            }
        }
        Ok(parse::funding_sum(&bills, &inst.inst_id))
    }

    // ---- read-backs for the venue dry run (read-only) ---------------------

    /// OKX's own mark price for `symbol` (on demo, demo's own price).
    /// `GET /api/v5/public/mark-price` (instType, instId; field `markPx`),
    /// https://www.okx.com/docs-v5/en/#public-data-rest-api-get-mark-price
    pub async fn last_price(&self, symbol: &str) -> Result<f64, E> {
        let inst = self.instrument(symbol).await?;
        let d = self.t.public(&format!("/api/v5/public/mark-price?instType=SWAP&instId={}", inst.inst_id)).await?;
        d.first().map(|r| rules::num(r, "markPx")).filter(|p| *p > 0.0).ok_or(E::Unknown)
    }

    /// The open position on `symbol`, in contracts and in base coin.
    pub async fn position_detail(&self, cred: &ExchangeCredential, symbol: &str) -> Result<Option<crate::exchange::venue::ccxt::PositionDetail>, E> {
        let inst = self.instrument(symbol).await?;
        let pos = self.positions(cred, Some(&inst.inst_id)).await?;
        Ok(position_detail_of(&pos, &inst))
    }

    /// Protective `id` as OKX holds it now: None once it no longer rests
    /// (never placed, cancelled, fired).
    pub async fn stop_detail(&self, cred: &ExchangeCredential, _symbol: &str, id: i64) -> Result<Option<crate::exchange::venue::ccxt::StopDetail>, E> {
        match self.algo(cred, &algo_cl(id)).await {
            Ok(a) => Ok(stop_detail_of(&a, is_tp_leg(id))),
            Err(E::Rejected { code: -2013, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// Pure: the row of `inst` among `pos` as the dry run reads it.
pub fn position_detail_of(pos: &[parse::Position], inst: &Instrument) -> Option<crate::exchange::venue::ccxt::PositionDetail> {
    let p = pos.iter().find(|p| p.inst_id == inst.inst_id && p.pos != 0.0)?;
    let face = inst.face();
    Some(crate::exchange::venue::ccxt::PositionDetail {
        contracts: p.pos.abs(),
        contract_size: face,
        market_contract_size: face,
        base: inst.base_qty(p.pos),
        entry: p.avg_px,
    })
}

/// Pure: one leg of an algo while it rests. Our algos close the whole
/// position (`closeFraction=1`) and carry no size.
pub fn stop_detail_of(a: &Algo, tp_leg: bool) -> Option<crate::exchange::venue::ccxt::StopDetail> {
    if parse::leg_status(a, tp_leg) != "NEW" {
        return None;
    }
    let trigger = if tp_leg { a.tp_trigger } else { a.sl_trigger }?;
    Some(crate::exchange::venue::ccxt::StopDetail {
        venue_order_id: a.algo_id.clone(),
        trigger,
        amount_base: None,
        closes_position: a.close_fraction == "1",
        reduce_only: true,
    })
}

/// Pure: the endpoint a native client built on `base` (with `demo`) reaches.
/// Demo trading is the same host plus `x-simulated-trading: 1`, which the
/// transport adds exactly when `demo` is set.
pub fn native_endpoint(base: &str, demo: bool) -> crate::exchange::venue::ccxt::ResolvedEndpoint {
    let rest = base.split_once("://").map_or(base, |(_, r)| r);
    let host = rest.split(['/', '?', '#', ':']).next().unwrap_or_default().to_ascii_lowercase();
    crate::exchange::venue::ccxt::ResolvedEndpoint {
        hosts: if host.is_empty() { Vec::new() } else { vec![host] },
        simulated_header: demo,
        sandbox_option: false,
        sandbox_flag: demo,
    }
}

/// The OKX clients of this process: one per (host, demo), so a demo row can
/// never size a live order.
pub struct OkxVenue {
    client: reqwest::Client,
    cores: Mutex<HashMap<(String, bool), Arc<OkxCore<HttpWire>>>>,
}

impl OkxVenue {
    pub fn new(client: reqwest::Client) -> Self {
        Self { client, cores: Mutex::new(HashMap::new()) }
    }

    /// The client of `cred`'s own site.
    pub fn core_for(&self, cred: &ExchangeCredential) -> Arc<OkxCore<HttpWire>> {
        let base = crate::app::endpoints::okx_rest_base_for(cred.region.as_deref());
        let demo = crate::app::endpoints::okx_demo();
        let mut cores = self.cores.lock().unwrap_or_else(|p| p.into_inner());
        cores
            .entry((base.clone(), demo))
            .or_insert_with(|| Arc::new(OkxCore::new(Transport::new(HttpWire { client: self.client.clone() }, &base, demo))))
            .clone()
    }

    /// The isolated go/no-go of the client `cred`'s orders go to.
    pub fn isolated_refused(&self, cred: &ExchangeCredential) -> bool {
        self.core_for(cred).isolated_refused()
    }
}

#[cfg(test)]
mod tests;
