//! Venue dry run: the evidence a ccxt order venue needs before a release
//! adds it to `exchange::DRY_RUN_PASSED`. TESTNET build only, and only when
//! the venue's client resolves to its test network (`venue::ccxt::
//! testnet_endpoint_check`).
//!
//! It drives the SAME order layer the live bots use: every order goes
//! through the `ExchangeManager` methods the DCA / Grid mirror calls
//! (`open_market`, `reduce_market`, `reduce_market_all`), and the
//! protective stop is kept by the mirror's own `strategy_live::keep_stop`
//! (place, read back, move the venue's way: in place on Bybit and OKX,
//! place-then-cancel elsewhere; cancel at flat). There is no order code of
//! its own; the only additions are read-backs (`venue_position_detail`,
//! `venue_stop_detail`, `venue_last_price`) and `venue_forget_session`,
//! which drops what the process remembers about the key's stops, as an app
//! restart does.
//!
//! Ten steps on one liquid USDT perpetual (BTC), long, 1x isolated, a small
//! size just above the venue minimum, each read back from the exchange:
//! account, entry, stop, stop move, restart then stop move, add, reduce,
//! close, a second cycle with a NEW stop (the 0.3.25 class: cycle 2 had no
//! exchange stop), close. Both stop moves read the symbol's open orders
//! after every stop call and fail if one read shows none while the
//! position is open (OKX before 0.4.1: cancel, then place). The restart
//! step reloads the mirror's state from its saved form, keeps the stop the
//! first move replaced as not yet cancelled, and drops the venue layer's
//! memory (Bybit before 0.4.1: that cancel cleared the one stop slot). The
//! first failure stops the run; whatever the run opened is then closed with
//! reduce-only orders and the symbol's orders are cancelled.
//!
//! The run only produces evidence. Real money stays a code switch:
//! `DRY_RUN_PASSED` in `exchange/orders.rs` (docs/venue-dryrun.md).

pub mod commands;
pub mod report;
#[cfg(test)]
mod tests;

use crate::exchange::model::{BinanceKeyCheckError as XErr, FuturesAccount};
use crate::exchange::providers::binance_parse::OrderFill;
use crate::exchange::providers::binance_rules::{quantize_price, LotStep, SymbolRules};
use crate::exchange::venue::ccxt::{testnet_endpoint_check, PositionDetail, ResolvedEndpoint, StopDetail};
use crate::exchange::ExchangeManager;
use crate::vault::model::ExchangeCredential;

use super::strategy_live::{keep_stop, venue_stop_move, LiveState, StopOutcome, StopVenue};
use crate::exchange::venue::caps::{one_stop_slot, StopMove};
use report::{DryRunReport, StepRecord};

/// The one symbol every run trades: BTC's USDT perpetual (Deribit: its
/// USDC perpetual, `caps::unified_symbol_for`).
pub const SYMBOL: &str = "BTCUSDT";
/// The run's position is at most this many USDT per leg (it holds two legs
/// after the add): a venue whose minimum is above it is refused.
pub const MAX_LEG_USDT: f64 = 500.0;
/// How far below the price the stops sit (fractions of the price).
const STOP_FIRST: f64 = 0.95;
const STOP_MOVED: f64 = 0.97;
/// Where the move after the simulated restart takes the stop.
const STOP_RESTARTED: f64 = 0.96;
/// Steps in a full run (the UI's `DRY_RUN_STEPS`).
pub const STEPS: usize = 10;
/// Read-backs a venue may need before an order shows (test networks lag).
const READ_TRIES: u32 = 6;
const READ_PAUSE_MS: u64 = 500;

/// The order layer as the dry run sees it: exactly the calls the live bots
/// make, plus read-backs. `LiveVenue` is the app's `ExchangeManager`; the
/// tests use per-venue fakes.
pub(crate) trait DryRunVenue {
    fn venue(&self) -> &str;
    fn endpoint(&self) -> Result<ResolvedEndpoint, XErr>;
    async fn futures_account(&self) -> Result<FuturesAccount, XErr>;
    async fn hedge_mode(&self, symbol: &str) -> Result<bool, XErr>;
    async fn set_isolated(&self, symbol: &str) -> Result<(), XErr>;
    async fn set_leverage(&self, symbol: &str, leverage: u8) -> Result<(), XErr>;
    async fn symbol_rules(&self, symbol: &str) -> Result<SymbolRules, XErr>;
    async fn last_price(&self, symbol: &str) -> Result<f64, XErr>;
    async fn open_order_count(&self, symbol: &str) -> Result<usize, XErr>;
    async fn open_market(&self, symbol: &str, long: bool, qty: f64, client_id: &str) -> Result<OrderFill, XErr>;
    async fn reduce_market(&self, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, XErr>;
    async fn reduce_market_all(&self, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, XErr>;
    async fn place_stop_read(&self, symbol: &str, long: bool, trigger: f64) -> Result<(i64, Option<f64>), XErr>;
    async fn cancel_algo(&self, symbol: &str, id: i64) -> Result<(), XErr>;
    async fn algo_read(&self, symbol: &str, id: i64) -> Result<(String, Option<f64>), XErr>;
    async fn cancel_symbol_orders(&self, symbol: &str) -> Result<(), XErr>;
    async fn position_detail(&self, symbol: &str) -> Result<Option<PositionDetail>, XErr>;
    async fn stop_detail(&self, symbol: &str, id: i64) -> Result<Option<StopDetail>, XErr>;
    /// The in-place move (`StopMove::InPlace` venues), read back.
    async fn move_stop(&self, symbol: &str, id: i64, trigger: f64) -> Result<i64, XErr>;
    /// Drops what this process remembers about the key's stops, as an app
    /// restart does (Bybit: which id wrote the slot).
    fn forget_session(&self);
    /// How the venue moves a stop (the mirror's `venue_stop_move`).
    fn stop_move(&self) -> StopMove {
        venue_stop_move(self.venue())
    }
    /// Bybit's one stop slot (`caps::one_stop_slot`).
    fn one_stop_slot(&self) -> bool {
        one_stop_slot(self.venue())
    }
    async fn pause(&self, ms: u64);
}

/// The app's order layer for one vaulted key.
pub(crate) struct LiveVenue<'a> {
    pub exchange: &'a ExchangeManager,
    pub cred: &'a ExchangeCredential,
}

impl DryRunVenue for LiveVenue<'_> {
    fn venue(&self) -> &str {
        &self.cred.exchange_id
    }
    fn endpoint(&self) -> Result<ResolvedEndpoint, XErr> {
        self.exchange.venue_endpoint(self.cred)
    }
    async fn futures_account(&self) -> Result<FuturesAccount, XErr> {
        self.exchange.futures_account(self.cred).await
    }
    async fn hedge_mode(&self, symbol: &str) -> Result<bool, XErr> {
        self.exchange.hedge_mode(self.cred, symbol).await
    }
    async fn set_isolated(&self, symbol: &str) -> Result<(), XErr> {
        self.exchange.set_isolated(self.cred, symbol).await
    }
    async fn set_leverage(&self, symbol: &str, leverage: u8) -> Result<(), XErr> {
        self.exchange.set_leverage(self.cred, symbol, leverage).await
    }
    async fn symbol_rules(&self, symbol: &str) -> Result<SymbolRules, XErr> {
        self.exchange.symbol_rules(self.cred, symbol).await
    }
    async fn last_price(&self, symbol: &str) -> Result<f64, XErr> {
        self.exchange.venue_last_price(self.cred, symbol).await
    }
    async fn open_order_count(&self, symbol: &str) -> Result<usize, XErr> {
        self.exchange.open_order_count(self.cred, symbol).await
    }
    async fn open_market(&self, symbol: &str, long: bool, qty: f64, client_id: &str) -> Result<OrderFill, XErr> {
        self.exchange.open_market(self.cred, symbol, long, qty, client_id).await
    }
    async fn reduce_market(&self, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, XErr> {
        self.exchange.reduce_market(self.cred, symbol, long, qty).await
    }
    async fn reduce_market_all(&self, symbol: &str, long: bool, qty: f64) -> Result<OrderFill, XErr> {
        self.exchange.reduce_market_all(self.cred, symbol, long, qty).await
    }
    async fn place_stop_read(&self, symbol: &str, long: bool, trigger: f64) -> Result<(i64, Option<f64>), XErr> {
        self.exchange.place_stop_read(self.cred, symbol, long, trigger).await
    }
    async fn cancel_algo(&self, symbol: &str, id: i64) -> Result<(), XErr> {
        self.exchange.cancel_algo(self.cred, symbol, id).await
    }
    async fn algo_read(&self, symbol: &str, id: i64) -> Result<(String, Option<f64>), XErr> {
        self.exchange.algo_read(self.cred, symbol, id).await
    }
    async fn cancel_symbol_orders(&self, symbol: &str) -> Result<(), XErr> {
        self.exchange.cancel_symbol_orders(self.cred, symbol).await
    }
    async fn position_detail(&self, symbol: &str) -> Result<Option<PositionDetail>, XErr> {
        self.exchange.venue_position_detail(self.cred, symbol).await
    }
    async fn stop_detail(&self, symbol: &str, id: i64) -> Result<Option<StopDetail>, XErr> {
        self.exchange.venue_stop_detail(self.cred, symbol, id).await
    }
    async fn move_stop(&self, symbol: &str, id: i64, trigger: f64) -> Result<i64, XErr> {
        self.exchange.move_stop(self.cred, symbol, id, trigger).await
    }
    fn forget_session(&self) {
        self.exchange.venue_forget_session(self.cred);
    }
    async fn pause(&self, ms: u64) {
        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
    }
}

/// `keep_stop`'s calls, on the dry run's venue and symbol. With `watch`,
/// every place, cancel and move is followed by a read of the symbol's open
/// orders; a read that shows none (the position is open throughout a
/// move) is a moment without a stop and is kept in `gaps`.
struct Stops<'a, V: DryRunVenue> {
    v: &'a V,
    symbol: &'a str,
    watch: bool,
    gaps: std::sync::Mutex<Vec<String>>,
}

impl<V: DryRunVenue> Stops<'_, V> {
    async fn probe(&self, after: String) {
        if !self.watch {
            return;
        }
        match self.v.open_order_count(self.symbol).await {
            Ok(0) => self.gaps.lock().expect("gaps").push(format!("no stop after {after}")),
            Ok(_) => {}
            Err(e) => self.gaps.lock().expect("gaps").push(format!("unread after {after}: {}", err_text(&e))),
        }
    }
}

impl<V: DryRunVenue> StopVenue for Stops<'_, V> {
    fn stop_move(&self) -> StopMove {
        self.v.stop_move()
    }
    fn one_stop_slot(&self) -> bool {
        self.v.one_stop_slot()
    }
    async fn place_stop(&self, long: bool, trigger: f64) -> Result<(i64, Option<f64>), XErr> {
        let r = self.v.place_stop_read(self.symbol, long, trigger).await;
        self.probe(format!("place at {trigger}")).await;
        r
    }
    async fn cancel_stop(&self, algo: i64) -> Result<(), XErr> {
        let r = self.v.cancel_algo(self.symbol, algo).await;
        self.probe(format!("cancel of {algo}")).await;
        r
    }
    async fn stop_status(&self, algo: i64) -> Result<(String, Option<f64>), XErr> {
        self.v.algo_read(self.symbol, algo).await
    }
    async fn move_stop(&self, algo: i64, trigger: f64) -> Result<(i64, Option<f64>), XErr> {
        let r = self.v.move_stop(self.symbol, algo, trigger).await.map(|id| (id, Some(trigger)));
        self.probe(format!("move of {algo} to {trigger}")).await;
        r
    }
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// An exchange error as the report shows it: the engine's code and the
/// venue's own text (key material is redacted when the report is built).
pub(crate) fn err_text(e: &XErr) -> String {
    match e {
        XErr::Rejected { code, msg } => format!("rejected {code}: {msg}"),
        XErr::InvalidCredentials { code, msg } => format!("key refused {code}: {msg}"),
        XErr::NetworkUnavailable => "network unavailable".into(),
        XErr::RateLimited => "rate limited".into(),
        XErr::Unknown => "outcome unknown".into(),
    }
}

/// Pure: the run's leg size: the smallest order the live mirror would send
/// (step, minimum quantity, minimum notional with its drift margin) plus
/// one step, so a partial reduce still clears the minimum. None when that
/// is more than `MAX_LEG_USDT`.
pub fn leg_qty(rules: &SymbolRules, price: f64) -> Option<f64> {
    let step = rules.lot.step;
    if price <= 0.0 || step <= 0.0 {
        return None;
    }
    let min_usdt = rules.live_min_order_usdt(price).unwrap_or(rules.min_notional_with_margin());
    let floor = (min_usdt / price).max(rules.lot.min_qty);
    let steps = (floor / step - 1e-9).ceil() + 1.0;
    let q = ((steps * step) * 1e8).round() / 1e8;
    (q * price <= MAX_LEG_USDT).then_some(q)
}

/// Pure: `a` and `b` are the same size within half a step.
pub fn same_size(a: f64, b: f64, step: f64) -> bool {
    (a - b).abs() <= (step / 2.0).max(1e-12)
}

/// Pure: a read-back stop protects a long position of `size`: it closes the
/// position, or it is at least that large (a reduce-only full-size stop).
pub fn covers(stop: &StopDetail, size: f64, step: f64) -> bool {
    stop.closes_position || stop.amount_base.is_some_and(|a| a + (step / 2.0).max(1e-12) >= size.abs())
}

struct Run<'a, V: DryRunVenue> {
    v: &'a V,
    symbol: &'static str,
    rules: SymbolRules,
    price: f64,
    qty: f64,
    st: LiveState,
    report: DryRunReport,
    /// The run sent an order: from here on, a failure cleans up.
    opened: bool,
    /// Where the stop of the open cycle sits (a fraction of the price).
    stop_frac: f64,
    /// The stop the first move replaced (step 4), when its id changed.
    replaced: Option<i64>,
}

/// Runs the dry run on `v` and returns its report (never key material: the
/// caller redacts before saving). Refuses (Err, nothing sent) when the
/// venue's client is not on its test network.
pub(crate) async fn run<V: DryRunVenue>(v: &V, app_version: &str) -> Result<DryRunReport, String> {
    let venue = v.venue().to_string();
    let endpoint = v.endpoint().map_err(|e| format!("dryRunNotTestnet|{}", err_text(&e)))?;
    testnet_endpoint_check(&venue, &endpoint).map_err(|why| format!("dryRunNotTestnet|{why}"))?;
    let mut report = DryRunReport::new(&venue, SYMBOL, app_version, endpoint, now_ms());
    let mut r = Run {
        v,
        symbol: SYMBOL,
        rules: SymbolRules { lot: LotStep { step: 0.0, min_qty: 0.0 }, tick: 0.0, market_max_qty: None, min_notional: 0.0, trading: false },
        price: 0.0,
        qty: 0.0,
        st: LiveState { enabled: true, ..LiveState::default() },
        report: std::mem::take(&mut report),
        opened: false,
        stop_frac: STOP_FIRST,
        replaced: None,
    };
    let steps: [(&str, u8); STEPS] = [
        ("account", 1),
        ("entry", 2),
        ("stop", 3),
        ("stopMove", 4),
        ("restartMove", 5),
        ("add", 6),
        ("reduce", 7),
        ("close", 8),
        ("secondCycle", 9),
        ("finalClose", 10),
    ];
    for (id, n) in steps {
        let mut rec = StepRecord::start(n, id, now_ms());
        let ok = match n {
            1 => r.account(&mut rec).await,
            2 => r.entry(&mut rec, 1).await,
            3 => r.stop(&mut rec).await,
            4 => r.stop_move(&mut rec).await,
            5 => r.restart_move(&mut rec).await,
            6 => r.add(&mut rec).await,
            7 => r.reduce(&mut rec).await,
            8 => r.close(&mut rec).await,
            9 => r.second_cycle(&mut rec).await,
            _ => r.close(&mut rec).await,
        };
        rec.finish(ok, now_ms());
        r.report.steps.push(rec);
        if !ok {
            break;
        }
    }
    let passed = r.report.steps.len() == STEPS && r.report.steps.iter().all(|s| s.passed);
    if !passed && r.opened {
        r.cleanup().await;
    }
    r.report.qty = r.qty;
    r.report.price_at_start = r.price;
    r.report.passed = passed;
    r.report.finished_ms = now_ms();
    Ok(r.report)
}

impl<V: DryRunVenue> Run<'_, V> {
    fn step(&self) -> f64 {
        self.rules.lot.step
    }

    /// The position on the symbol as the live mirror reads it
    /// (`futures_account`, signed base coin).
    async fn held(&self) -> Result<f64, XErr> {
        let acc = self.v.futures_account().await?;
        Ok(acc.positions.iter().find(|p| p.symbol == self.symbol).map_or(0.0, |p| p.position_amt))
    }

    /// Reads the position until it is `want` (test networks lag), at most
    /// `READ_TRIES` times. The last read either way.
    async fn held_until(&self, want: f64) -> Result<f64, XErr> {
        let mut last = self.held().await?;
        for _ in 1..READ_TRIES {
            if same_size(last, want, self.step()) {
                break;
            }
            self.v.pause(READ_PAUSE_MS).await;
            last = self.held().await?;
        }
        Ok(last)
    }

    async fn orders_until(&self, want: usize) -> Result<usize, XErr> {
        let mut last = self.v.open_order_count(self.symbol).await?;
        for _ in 1..READ_TRIES {
            if last == want {
                break;
            }
            self.v.pause(READ_PAUSE_MS).await;
            last = self.v.open_order_count(self.symbol).await?;
        }
        Ok(last)
    }

    /// The stop the mirror holds, read back from the venue (retried while
    /// the venue has not listed it yet).
    async fn held_stop(&self, rec: &mut StepRecord) -> Option<StopDetail> {
        let id = self.st.stop_algo_id?;
        let mut last = None;
        for i in 0..READ_TRIES {
            if i > 0 {
                self.v.pause(READ_PAUSE_MS).await;
            }
            match self.v.stop_detail(self.symbol, id).await {
                Ok(Some(d)) => return Some(d),
                Ok(None) => last = None,
                Err(e) => {
                    rec.error = Some(err_text(&e));
                    return None;
                }
            }
        }
        last
    }

    /// `keep_stop` as the mirror runs it each pass, with the stop due now.
    async fn keep(&mut self, real: f64, stop: Option<f64>) -> StopOutcome {
        self.keep_watched(real, stop, false).await.0
    }

    /// `keep` with every stop call followed by an open-order read (`Stops`);
    /// the moments without a stop it saw.
    async fn keep_watched(&mut self, real: f64, stop: Option<f64>, watch: bool) -> (StopOutcome, Vec<String>) {
        let venue = Stops { v: self.v, symbol: self.symbol, watch, gaps: Default::default() };
        // A stop check is due every pass in the run (the mirror's 60 s).
        self.st.stop_checked_ms = 0;
        let out = keep_stop(&venue, &mut self.st, real, stop, self.price, self.rules.tick, now_ms()).await;
        (out, venue.gaps.into_inner().unwrap_or_default())
    }

    /// A stop move by the mirror, watched: the stop rests at `frac` of the
    /// price, nothing stale is held, the old stop is gone, one order rests,
    /// and no read during the move found the position without a stop.
    async fn watched_move(&mut self, rec: &mut StepRecord, frac: f64) -> bool {
        let old = self.st.stop_algo_id;
        let level = self.level(frac);
        let (out, gaps) = self.keep_watched(self.qty, Some(level), true).await;
        if out != StopOutcome::Ok {
            return rec.check("stop moved", false, "keep_stop: unprotected");
        }
        self.stop_frac = frac;
        rec.read("stop move", format!("{:?}", self.v.stop_move()));
        if !rec.check("no moment without a stop", gaps.is_empty(), if gaps.is_empty() { "a stop rested after every call".to_string() } else { gaps.join("; ") }) {
            return false;
        }
        // In place on OKX keeps the algo's id; every other move gives a new one.
        let same_ok = self.v.stop_move() == StopMove::InPlace && !self.v.one_stop_slot();
        rec.check(
            "stop id",
            self.st.stop_algo_id.is_some() && (same_ok || self.st.stop_algo_id != old),
            format!("{old:?} -> {:?}", self.st.stop_algo_id),
        );
        if !rec.check("no stale stop held", self.st.stale_stops.is_empty(), format!("{:?}", self.st.stale_stops)) {
            return false;
        }
        let size = self.qty;
        if !self.check_stop(rec, level, size).await {
            return false;
        }
        // The old stop is gone: one order rests on the symbol, and the old
        // id reads as nothing or as the new stop itself (venues that echo
        // no client id resolve any id of ours to the one stop that rests).
        let new = self.v.stop_detail(self.symbol, self.st.stop_algo_id.unwrap_or(0)).await.ok().flatten();
        for old in old.into_iter().chain(self.replaced) {
            let left = self.v.stop_detail(self.symbol, old).await.ok().flatten();
            let gone = left.as_ref().is_none_or(|l| new.as_ref().is_some_and(|n| n.venue_order_id == l.venue_order_id && n.trigger == l.trigger));
            if !rec.check("old stop gone", gone, format!("{old}: {:?}", left.map(|l| (l.venue_order_id, l.trigger)))) {
                return false;
            }
        }
        match self.orders_until(1).await {
            Ok(n) => rec.check("one order on the symbol", n == 1, format!("{n}")),
            Err(e) => rec.fail_err("open orders", &e),
        }
    }

    fn level(&self, frac: f64) -> f64 {
        quantize_price(self.price * frac, self.rules.tick)
    }

    /// Step 1: the account reads, the symbol is flat with no orders, one-way
    /// mode, isolated margin and 1x leverage as the mirror sets them.
    async fn account(&mut self, rec: &mut StepRecord) -> bool {
        let acc = match self.v.futures_account().await {
            Ok(a) => a,
            Err(e) => return rec.fail_err("account read", &e),
        };
        rec.read("balance", format!("{}", acc.total_wallet_balance));
        rec.read("available", format!("{}", acc.available_balance));
        let pos = acc.positions.iter().find(|p| p.symbol == self.symbol).map_or(0.0, |p| p.position_amt);
        if !rec.check("symbol flat at start", pos == 0.0, format!("{pos}")) {
            return false;
        }
        match self.v.open_order_count(self.symbol).await {
            Ok(n) => {
                if !rec.check("no open orders at start", n == 0, format!("{n}")) {
                    return false;
                }
            }
            Err(e) => return rec.fail_err("open orders", &e),
        }
        match self.v.hedge_mode(self.symbol).await {
            Ok(h) => {
                if !rec.check("one-way position mode", !h, if h { "hedge" } else { "one-way" }) {
                    return false;
                }
            }
            Err(e) => return rec.fail_err("position mode", &e),
        }
        // The mirror's order: isolated, then leverage (strategy_live sync_bot).
        if let Err(e) = self.v.set_isolated(self.symbol).await {
            return rec.fail_err("isolated margin", &e);
        }
        rec.check("isolated margin", true, "set");
        if let Err(e) = self.v.set_leverage(self.symbol, 1).await {
            return rec.fail_err("leverage 1x", &e);
        }
        rec.check("leverage 1x", true, "set");
        self.rules = match self.v.symbol_rules(self.symbol).await {
            Ok(r) => r,
            Err(e) => return rec.fail_err("symbol rules", &e),
        };
        rec.read("lot step", format!("{}", self.rules.lot.step));
        rec.read("min qty", format!("{}", self.rules.lot.min_qty));
        rec.read("min notional", format!("{}", self.rules.min_notional));
        rec.read("tick", format!("{}", self.rules.tick));
        if !rec.check("symbol trading", self.rules.trading, format!("{}", self.rules.trading)) {
            return false;
        }
        self.price = match self.v.last_price(self.symbol).await {
            Ok(p) => p,
            Err(e) => return rec.fail_err("price", &e),
        };
        rec.read("price", format!("{}", self.price));
        match leg_qty(&self.rules, self.price) {
            Some(q) => {
                self.qty = q;
                rec.check("leg size", true, format!("{q} (~{:.2} USDT)", q * self.price))
            }
            None => rec.check("leg size", false, format!("minimum above {MAX_LEG_USDT} USDT")),
        }
    }

    /// Opens (or adds) one leg and reads the position back, in base coin
    /// through the mirror's read and in the venue's own unit.
    async fn open_leg(&mut self, rec: &mut StepRecord, cycle: u32, n: u32, want: f64) -> bool {
        let cid = super::strategy_live::client_id("dryrun", cycle, n);
        self.opened = true;
        match self.v.open_market(self.symbol, true, self.qty, &cid).await {
            Ok(f) => {
                rec.order(format!("{} (client {cid})", f.order_id));
                rec.read("fill", format!("{} @ {}", f.executed_qty, f.avg_price));
                if !rec.check("fill size", same_size(f.executed_qty, self.qty, self.step()), format!("{} of {}", f.executed_qty, self.qty)) {
                    return false;
                }
            }
            Err(e) => return rec.fail_err("market order", &e),
        }
        self.read_position(rec, want).await
    }

    async fn read_position(&mut self, rec: &mut StepRecord, want: f64) -> bool {
        let held = match self.held_until(want).await {
            Ok(h) => h,
            Err(e) => return rec.fail_err("position read", &e),
        };
        if !rec.check("position (base coin)", same_size(held, want, self.step()), format!("{held} (want {want})")) {
            return false;
        }
        if want == 0.0 {
            return true;
        }
        match self.v.position_detail(self.symbol).await {
            Ok(Some(d)) => {
                rec.read("contracts", format!("{}", d.contracts));
                rec.read("contract size", format!("{} (market {})", d.contract_size, d.market_contract_size));
                let cs_ok = (d.contract_size - d.market_contract_size).abs() <= d.market_contract_size.abs() * 1e-9;
                rec.check("contract size matches the market", cs_ok, format!("{} vs {}", d.contract_size, d.market_contract_size))
                    && rec.check(
                        "contracts x size = base",
                        same_size(d.contracts * d.market_contract_size, want.abs(), self.step()),
                        format!("{} x {} = {}", d.contracts, d.market_contract_size, d.contracts * d.market_contract_size),
                    )
            }
            Ok(None) => rec.check("position detail", false, "no position"),
            Err(e) => rec.fail_err("position detail", &e),
        }
    }

    /// Reads back that the mirror's stop rests at `level` and covers `size`.
    async fn check_stop(&mut self, rec: &mut StepRecord, level: f64, size: f64) -> bool {
        let Some(id) = self.st.stop_algo_id else {
            return rec.check("exchange stop held", false, "the mirror holds no stop id");
        };
        rec.order(format!("stop {id}"));
        let Some(d) = self.held_stop(rec).await else {
            return rec.check("stop rests on the exchange", false, format!("stop {id} not found"));
        };
        rec.order(format!("stop venue id {}", d.venue_order_id));
        rec.read("stop trigger", format!("{}", d.trigger));
        rec.read("stop size", d.amount_base.map_or("whole position".into(), |a| format!("{a}")));
        let tol = (self.rules.tick / 2.0).max(level.abs() * 1e-9);
        rec.check("stop rests on the exchange", true, d.venue_order_id.clone())
            && rec.check("stop trigger", (d.trigger - level).abs() <= tol, format!("{} (want {level})", d.trigger))
            && rec.check(
                "stop covers the whole position",
                covers(&d, size, self.step()),
                if d.closes_position { "closes position".to_string() } else { format!("{:?} for {size}", d.amount_base) },
            )
            && rec.check("stop is reduce-only", d.reduce_only, format!("{}", d.reduce_only))
    }

    async fn entry(&mut self, rec: &mut StepRecord, cycle: u32) -> bool {
        self.st.seq = cycle;
        self.st.order_n = 1;
        let q = self.qty;
        self.open_leg(rec, cycle, 1, q).await
    }

    async fn stop(&mut self, rec: &mut StepRecord) -> bool {
        let level = self.level(STOP_FIRST);
        if self.keep(self.qty, Some(level)).await != StopOutcome::Ok {
            return rec.check("stop placed", false, "keep_stop: unprotected");
        }
        let size = self.qty;
        self.check_stop(rec, level, size).await
    }

    async fn stop_move(&mut self, rec: &mut StepRecord) -> bool {
        let old = self.st.stop_algo_id;
        let ok = self.watched_move(rec, STOP_MOVED).await;
        self.replaced = old.filter(|o| Some(*o) != self.st.stop_algo_id);
        ok
    }

    /// Step 5: the app restarts mid-cycle and the stop moves again. The
    /// mirror's state comes back from its saved form, still listing the
    /// stop step 4 replaced as not yet cancelled (a cancel whose answer was
    /// lost); the venue layer remembers nothing (`forget_session`). The move
    /// must leave exactly one stop, at the new level.
    async fn restart_move(&mut self, rec: &mut StepRecord) -> bool {
        let saved = match serde_json::to_string(&self.st) {
            Ok(s) => s,
            Err(e) => return rec.check("state saved", false, e.to_string()),
        };
        self.st = match serde_json::from_str(&saved) {
            Ok(st) => st,
            Err(e) => return rec.check("state reloaded", false, e.to_string()),
        };
        if let Some(r) = self.replaced {
            self.st.stale_stops.push(r);
        }
        self.v.forget_session();
        rec.check("restart", true, format!("state reloaded, venue memory dropped, stop {:?}, replaced {:?}", self.st.stop_algo_id, self.replaced));
        // The first pass after the restart reads the stop back from the exchange.
        let level = self.level(self.stop_frac);
        let size = self.qty;
        let (out, gaps) = self.keep_watched(size, Some(level), true).await;
        if !rec.check("first pass after the restart", out == StopOutcome::Ok && gaps.is_empty(), format!("{out:?} {gaps:?}")) {
            return false;
        }
        if !self.check_stop(rec, level, size).await {
            return false;
        }
        self.watched_move(rec, STOP_RESTARTED).await
    }

    async fn add(&mut self, rec: &mut StepRecord) -> bool {
        let want = self.qty * 2.0;
        self.st.order_n += 1;
        let n = self.st.order_n;
        let seq = self.st.seq;
        if !self.open_leg(rec, seq, n, want).await {
            return false;
        }
        // The mirror's pass after an order: the stop stays where it is.
        let level = self.level(self.stop_frac);
        if self.keep(want, Some(level)).await != StopOutcome::Ok {
            return rec.check("stop kept", false, "keep_stop: unprotected");
        }
        self.check_stop(rec, level, want).await
    }

    async fn reduce(&mut self, rec: &mut StepRecord) -> bool {
        let want = self.qty;
        match self.v.reduce_market(self.symbol, true, self.qty).await {
            Ok(f) => {
                rec.order(format!("{}", f.order_id));
                rec.read("fill", format!("{} @ {}", f.executed_qty, f.avg_price));
            }
            Err(e) => return rec.fail_err("reduce-only market order", &e),
        }
        if !self.read_position(rec, want).await {
            return false;
        }
        let level = self.level(self.stop_frac);
        if self.keep(want, Some(level)).await != StopOutcome::Ok {
            return rec.check("stop kept", false, "keep_stop: unprotected");
        }
        self.check_stop(rec, level, want).await
    }

    /// Steps 8 and 10: close the cycle as the mirror does (reduce-only for
    /// everything held), then its pass at flat cancels the stop.
    async fn close(&mut self, rec: &mut StepRecord) -> bool {
        let held = match self.held().await {
            Ok(h) => h,
            Err(e) => return rec.fail_err("position read", &e),
        };
        let old = self.st.stop_algo_id;
        if held != 0.0 {
            match self.v.reduce_market_all(self.symbol, held > 0.0, held.abs()).await {
                Ok(f) => {
                    rec.order(format!("{}", f.order_id));
                    rec.read("fill", format!("{} @ {}", f.executed_qty, f.avg_price));
                }
                Err(e) => return rec.fail_err("close", &e),
            }
        }
        if !self.read_position(rec, 0.0).await {
            return false;
        }
        if self.keep(0.0, None).await != StopOutcome::Ok {
            return rec.check("stop cancelled", false, "keep_stop failed at flat");
        }
        if let Some(old) = old {
            rec.order(format!("stop {old} (cancelled)"));
        }
        if !rec.check(
            "no stale stop id held",
            self.st.stop_algo_id.is_none() && self.st.stale_stops.is_empty() && self.st.stop_px.is_none(),
            format!("{:?} / {:?}", self.st.stop_algo_id, self.st.stale_stops),
        ) {
            return false;
        }
        if let Some(old) = old {
            match self.v.stop_detail(self.symbol, old).await {
                Ok(left) => {
                    if !rec.check("stop gone on the exchange", left.is_none(), format!("{:?}", left.map(|l| l.venue_order_id))) {
                        return false;
                    }
                }
                Err(e) => return rec.fail_err("stop read", &e),
            }
        }
        match self.orders_until(0).await {
            Ok(n) => rec.check("no open orders on the symbol", n == 0, format!("{n}")),
            Err(e) => rec.fail_err("open orders", &e),
        }
    }

    /// Step 9: a new cycle opens and gets its OWN stop, read back.
    async fn second_cycle(&mut self, rec: &mut StepRecord) -> bool {
        if !self.entry(rec, 2).await {
            return false;
        }
        self.stop_frac = STOP_FIRST;
        let level = self.level(STOP_FIRST);
        let outcome = self.keep(self.qty, Some(level)).await;
        if !rec.check("cycle 2 stop placed", outcome == StopOutcome::Ok, format!("{outcome:?}")) {
            return false;
        }
        let size = self.qty;
        self.check_stop(rec, level, size).await
    }

    /// After a failure: close what the run opened (reduce-only), cancel the
    /// symbol's orders, read both back.
    async fn cleanup(&mut self) {
        let mut rec = StepRecord::start(0, "cleanup", now_ms());
        match self.held().await {
            Ok(h) if h != 0.0 => match self.v.reduce_market_all(self.symbol, h > 0.0, h.abs()).await {
                Ok(f) => rec.order(format!("{}", f.order_id)),
                Err(e) => rec.error = Some(format!("close: {}", err_text(&e))),
            },
            Ok(_) => {}
            Err(e) => rec.error = Some(format!("position read: {}", err_text(&e))),
        }
        if let Err(e) = self.v.cancel_symbol_orders(self.symbol).await {
            rec.error.get_or_insert(format!("cancel orders: {}", err_text(&e)));
        }
        self.st.stop_algo_id = None;
        self.st.stale_stops.clear();
        let flat = match self.held_until(0.0).await {
            Ok(h) => rec.check("flat after cleanup", h == 0.0 || same_size(h, 0.0, self.step()), format!("{h}")),
            Err(e) => rec.fail_err("position read", &e),
        };
        let clean = match self.orders_until(0).await {
            Ok(n) => rec.check("no orders after cleanup", n == 0, format!("{n}")),
            Err(e) => rec.fail_err("open orders", &e),
        };
        rec.finish(flat && clean, now_ms());
        self.report.cleanup = Some(rec);
    }
}
