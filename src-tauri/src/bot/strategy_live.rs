//! Real-money mirror for DCA / Grid bots: the user chooses Paper or Live per
//! bot, when it is made (`strategy_create_live`) or later through the same
//! checks ("Go live", `strategy_set_live`). Futures only, on a venue whose
//! order path passed its test-network run, behind the typed LIVE word with
//! the money at risk shown, and a verified trade-only key. The Live mode is
//! stored (`LiveState::enabled`); the arm to start new cycles is per session
//! (`StrategyLiveManager::armed`): after a restart a Live bot comes back
//! stopped and starts again only after the typed LIVE.
//!
//! HOW IT TRADES. The simulation (bot/strategy) still makes every decision on
//! closed 1m bars, exactly as on paper, and never touches the exchange. After
//! each engine pass this module compares the cycle's position with the
//! quantity it has already sent and sends the DIFFERENCE as one market order:
//! a safety-order fill becomes a market buy, a take-profit or a stop becomes a
//! reduce-only close, a grid level becomes a market buy or sell. The exchange
//! holds one closePosition stop at the cycle's protective level (stop-loss,
//! grid stop-out or drawdown stop), so a closed or offline app still exits.
//!
//! WHAT IT NEVER DOES. It never re-opens exposure the exchange took away. Its
//! own exchange stop firing is the bot's stop exit. A position closed any
//! other way (liquidation, a manual close) closes the simulated cycle and
//! stops the bot. A position that differs in size (another bot or a manual
//! trade on the symbol) halts the bot and keeps it under a stop. After a pass
//! that could not act (vault locked, Binance unreadable) it never catches up
//! at today's price: it halts. The user decides what happens next.
//!
//! The simulation rows stay paper rows (`strategy_bots.paper = 1`): they are
//! the decision book. What reached Binance is recorded separately in
//! `strategy_live_fills`, so real results are never mixed with simulated ones.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::exchange::model::BinanceKeyCheckError as XErr;
use crate::exchange::providers::binance_fills::UserTrade;
use crate::exchange::providers::binance_parse::{algo_fired, OrderFill, OrderState};
use crate::exchange::providers::binance_requests::Side;
use crate::exchange::providers::binance_rules::{close_parts, quantize_qty, quantize_price, LotStep};
use crate::exchange::ExchangeManager;
use crate::exchange::venue::caps::StopMove;
use crate::store::strategy::BotLabel;
use crate::store::StoreManager;
use crate::vault::VaultManager;

use super::live_costs::{self, Costs};
use super::model::LIVE_TRADING_ENABLED;
use super::strategy::model::{BotRunState, ExitReason, MarketKind, StrategyConfig, StrategyParams};
use super::strategy::StrategyManager;
use super::BotManager;

/// The word the user types to switch one strategy bot to real money.
pub const LIVE_WORD: &str = "LIVE";
const META_KEY: &str = "strategy_live_state";
/// A stop moved by less than this (fraction of price) is left in place:
/// re-placing it every tick for noise would only burn requests.
const STOP_MOVE_MIN: f64 = 0.0005;
/// How often the mirror reads back that its exchange stop still exists
/// (a user can cancel it in the Binance app; nothing else tells the app).
const STOP_CHECK_MS: u64 = 60_000;
/// After Binance refused an opening order as below its minimum, opens wait
/// this long instead of being resent every pass.
const MIN_REJECT_BACKOFF_MS: u64 = 60_000;

/// Per-bot real-money state. Persisted as one JSON map in the meta table.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LiveState {
    pub enabled: bool,
    /// Signed quantity this module believes is on the exchange for the bot.
    pub synced_qty: f64,
    /// Cycle the synced quantity belongs to.
    pub seq: u32,
    /// Orders sent in this cycle (client-id counter).
    pub order_n: u32,
    /// Cycle whose symbol was set to isolated margin + leverage.
    pub prepared_seq: u32,
    pub stop_algo_id: Option<i64>,
    /// The stop's trigger: the price the exchange answered with or read
    /// back (`stop_confirmed`), else the price that was sent.
    pub stop_px: Option<f64>,
    /// `stop_px` came from the exchange (the place answer or a read-back),
    /// not from what the app sent. Written only when true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop_confirmed: bool,
    /// Why the mirror stopped acting for this bot (i18n key), until the user
    /// switches live off and on again.
    pub halted: Option<String>,
    pub last_real_qty: f64,
    pub last_entry_price: f64,
    pub last_unrealized: f64,
    pub last_sync_ms: u64,
    /// An order was sent and its outcome not yet read back.
    #[serde(default)]
    pub pending_check: bool,
    /// Cycle the exchange closed while its simulated close is still owed.
    #[serde(default)]
    pub closed_seq: Option<u32>,
    /// Since when passes could not act (vault locked, Binance unreadable).
    #[serde(default)]
    pub blind_since: Option<u64>,
    /// Close time of the last 1m bar the simulation had walked when the
    /// mirror last compared the two (`walk_gap`). None while the bot has
    /// nothing to mirror: no open cycle and not running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_bar_ms: Option<u64>,
    /// `last_sync_ms` as it was before this pass: a position that left did so
    /// after it. Memory only.
    #[serde(skip)]
    pub prev_sync_ms: u64,
    /// Consecutive rejected orders.
    #[serde(default)]
    pub fail_count: u32,
    /// The bot's symbol, kept so a removed bot's position is still read.
    #[serde(default)]
    pub symbol: Option<String>,
    /// A real position has no exchange stop and the close failed: every pass
    /// retries the close until the account reads flat.
    #[serde(default)]
    pub unprotected: bool,
    /// Pilot: real cycles left at a reduced size (0 = full size).
    #[serde(default)]
    pub pilot_cycles_left: u32,
    /// Real size / simulated size for the current cycle (0 reads as 1).
    #[serde(default)]
    pub cycle_factor: f64,
    /// Exchange the real orders go to. The bot still decides on Binance
    /// prices; a state saved before venues existed reads as Binance.
    #[serde(default = "default_venue")]
    pub venue: String,
    /// When the mirror first sent an order of the current real exposure
    /// (ms). None on a state saved before 0.3.23: read as "before any vault
    /// reset", so a reset holds it. Written only when set, so a state saved
    /// by an older build reads back unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure_since_ms: Option<u64>,
    /// When the exchange stop was last read back as still there (ms).
    /// Written only when set, so an older state reads back unchanged.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stop_checked_ms: u64,
    /// Stops replaced by a newer one whose cancel has not confirmed yet:
    /// retried every pass, so none outlives its position.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale_stops: Vec<i64>,
    /// Cycle in which an opening order was withheld because the bot is
    /// stopped ("Stop", "Stop all live", a restart): from then on no real
    /// order adds to that cycle; it closes at its take profit or stop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reduce_only_seq: Option<u32>,
    /// When Binance last refused an opening order as below its minimum.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_reject_ms: Option<u64>,
    /// `pending_check` stands for the close of the whole position: reading
    /// flat is then the answer, not an outside close.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pending_close: bool,
    /// When the step behind `pending_check` was first sent (ms).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pending_ms: u64,
    /// An opening order without a confirmed answer: looked up by its client
    /// id before anything else is opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_sent: Option<OpenSent>,
    /// A stop that was sent and whose answer was lost: it may rest on the
    /// exchange. Looked up by its client id until it is found or ruled out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_sent: Option<StopSent>,
    /// The stop the current one replaced: it may be the one that fired.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_stop: Option<PrevStop>,
    /// Since when the position is gone while the stop's status, which says
    /// who closed it, cannot be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_unread_since: Option<u64>,
}

/// A stop placement that was sent and not answered.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StopSent {
    pub client_id: String,
    pub sent_ms: u64,
    pub trigger: f64,
}

/// A replaced stop: its algo id and trigger.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PrevStop {
    pub id: i64,
    pub px: f64,
}

/// An opening order that was sent and not answered.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OpenSent {
    pub client_id: String,
    pub sent_ms: u64,
    pub long: bool,
}

/// The halt and note of a live DCA / Grid bot whose real exposure began at
/// or before a vault reset made while live: the key now stored may be
/// another account's, so the mirror makes no exchange call for it.
pub const HELD_BY_KEY_RESET: &str = "liveKeyReplacedHeld";
/// Said once the user closed such a bot in the app's record only.
pub const KEY_RESET_BOOK_CLOSED: &str = "liveKeyResetBookClosed";
/// The typed word that confirms that book-only close.
pub const KEY_RESET_CLOSE_WORD: &str = "CLOSE";

/// The mirror holds real exposure for the bot: a position, an exchange stop,
/// an order whose outcome is unread, or a close still owed.
pub fn has_real_exposure(st: &LiveState) -> bool {
    st.synced_qty != 0.0
        || st.last_real_qty != 0.0
        || st.stop_algo_id.is_some()
        || !st.stale_stops.is_empty()
        || st.pending_check
        || st.unprotected
        || st.stop_sent.is_some()
}

/// Whether the mirror still has work for this bot, Live or not: a position,
/// a stop it has to cancel, or an order whose outcome is open.
pub(crate) fn needs_mirror(st: &LiveState) -> bool {
    st.enabled || has_real_exposure(st)
}

/// Pure: why a bot cannot leave Live, or be switched on over an older Live
/// state. `open_cycle` = a simulated cycle the mirror still follows.
pub fn unsettled_refusal(st: &LiveState, open_cycle: bool) -> Option<&'static str> {
    if st.synced_qty != 0.0 || st.last_real_qty != 0.0 || open_cycle {
        // The mirror is what closes it.
        Some("liveCloseFirst")
    } else if has_real_exposure(st) {
        // An order without an answer, or a stop not confirmed as cancelled.
        Some("liveOffPending")
    } else {
        None
    }
}

/// Held by a vault reset (`reset_at` ms, 0 = none): already halted for it,
/// or real exposure that began at or before the reset. No exchange call
/// (no order, no cancel, no account read) is made for a held bot.
pub fn held_by_key_reset(st: &LiveState, reset_at: u64) -> bool {
    st.halted.as_deref() == Some(HELD_BY_KEY_RESET)
        || has_real_exposure(st)
            && crate::bot::engine::reconcile::opened_before_reset(st.exposure_since_ms.unwrap_or(0), reset_at)
}

/// The live state after the user closed a held bot in the app's record
/// only: Paper, no position, stop or pending order believed held. Nothing
/// was sent to the exchange; whatever it holds stays there.
pub fn book_closed_state(cur: LiveState) -> LiveState {
    LiveState {
        enabled: false,
        synced_qty: 0.0,
        last_real_qty: 0.0,
        last_entry_price: 0.0,
        last_unrealized: 0.0,
        stop_algo_id: None,
        stop_px: None,
        stop_confirmed: false,
        halted: None,
        pending_check: false,
        unprotected: false,
        closed_seq: None,
        blind_since: None,
        seen_bar_ms: None,
        exposure_since_ms: None,
        stale_stops: Vec::new(),
        reduce_only_seq: None,
        min_reject_ms: None,
        pending_close: false,
        pending_ms: 0,
        open_sent: None,
        stop_sent: None,
        prev_stop: None,
        exit_unread_since: None,
        ..cur
    }
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

fn default_venue() -> String {
    "binance".into()
}

impl LiveState {
    pub(crate) fn venue(&self) -> &str {
        if self.venue.is_empty() {
            "binance"
        } else {
            &self.venue
        }
    }
}

/// Pilot: the first real cycles after LIVE is switched on
/// mirror a fraction of the simulated position, so a setup mistake costs
/// little. Prices, stops and decisions are the simulation's own.
pub const PILOT_CYCLES: u32 = 3;
/// Target real position notional (USDT) while the pilot runs.
pub const PILOT_STRATEGY_USDT: f64 = 100.0;

/// Pure: the pilot's real / simulated size ratio for one cycle. The full
/// position notional is budget x leverage; the factor brings it to
/// PILOT_STRATEGY_USDT, but never below what keeps the smallest order at
/// the symbol's smallest accepted order `min_order_usdt` (lot step, minQty
/// and MIN_NOTIONAL with the drift margin:
/// `SymbolRules::live_min_order_usdt`), and never above 1. Sizing on
/// MIN_NOTIONAL alone (the old x1.1) rounded BTC's first order down to one
/// 0.001 step, 46.33 USDT under its 50 minimum, and stopped every cycle.
pub fn pilot_factor(budget: f64, leverage: f64, smallest_order: f64, min_order_usdt: f64) -> f64 {
    let full = budget * leverage.max(1.0);
    if full <= 0.0 {
        return 1.0;
    }
    let mut f = (PILOT_STRATEGY_USDT / full).min(1.0);
    if smallest_order > 0.0 {
        f = f.max(min_order_usdt / smallest_order);
    }
    f.clamp(0.0, 1.0)
}

/// Pure: the size ratio that brings a cycle's FIRST real order (simulated
/// quantity `desired`) to `min_order_usdt` at `price`, capped at 1. Used
/// when the pilot's ratio rounded that order under the minimum: the cycle
/// then runs at the smallest valid size instead of being closed.
pub fn first_order_factor(desired: f64, price: f64, min_order_usdt: f64) -> f64 {
    let notional = desired.abs() * price;
    if !(notional > 0.0 && min_order_usdt.is_finite()) {
        return 1.0;
    }
    (min_order_usdt / notional * (1.0 + 1e-9)).min(1.0)
}

/// Pure: what the Live panel says about the pilot. `open_seq` is the bot's
/// open simulated cycle, if any. The ratio is shown only while the mirror
/// holds a cycle it has sized (`seq` matches and the ratio is set); before
/// that it is None, never "100%" (owner's testnet, 14 Dec 2026: "3 cycles
/// left at 100%" before the first real cycle, which then ran at 6%). The
/// count only drops when the next cycle starts (`sync_bot`), so between
/// cycles a finished real one is already taken off.
pub fn pilot_display(st: &LiveState, open_seq: Option<u32>) -> (u32, Option<f64>) {
    let sized = st.cycle_factor > 0.0 && open_seq.is_some_and(|s| s == st.seq);
    if sized {
        return (st.pilot_cycles_left, Some(st.cycle_factor));
    }
    // A finished real cycle (orders sent) still counts in the stored number
    // until the next cycle starts.
    let left = if st.order_n > 0 { st.pilot_cycles_left.saturating_sub(1) } else { st.pilot_cycles_left };
    (left, None)
}

/// What the UI shows per bot.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LiveView {
    pub bot_id: String,
    pub enabled: bool,
    pub halted: Option<String>,
    pub real_qty: f64,
    pub entry_price: f64,
    pub unrealized_usdt: f64,
    /// The exchange stop's trigger (see `LiveState::stop_px`).
    pub stop_price: Option<f64>,
    /// `stop_price` is the exchange's own figure (answer or read-back).
    pub stop_confirmed: bool,
    /// The exchange stop's algo id (matches the Exchange tab's order list).
    pub stop_algo_id: Option<i64>,
    /// Replaced stops whose cancel has not confirmed yet: still on the
    /// exchange, retried every pass.
    pub stale_stops: Vec<i64>,
    /// The symbol the mirror trades (kept after a bot is removed).
    pub symbol: Option<String>,
    /// The bot's name, kind and side, a deleted bot's too (History).
    pub label: Option<BotLabel>,
    pub last_sync_ms: u64,
    /// Closed-cycle cash flow from the recorded fills (USDT), before fees.
    pub realized_gross_usdt: f64,
    /// Commission over every recorded fill: Binance's own for settled
    /// cycles, the 0.05% taker estimate for the rest.
    pub fees_est_usdt: f64,
    /// No part of `fees_est_usdt` is an estimate.
    pub fees_real: bool,
    /// Funding received (+) or paid (-) over the settled cycles.
    pub funding_usdt: f64,
    pub fills: u32,
    /// The real result of each mirrored cycle, newest first (`real_cycles`).
    pub cycles: Vec<RealCycle>,
    /// Pilot cycles left, counting the next cycle when none is mirrored now
    /// (`pilot_display`).
    pub pilot_cycles_left: u32,
    /// The mirrored cycle's real / simulated size; None while no open cycle
    /// has been sized yet (the size is set when the cycle opens).
    pub cycle_factor: Option<f64>,
    /// Exchange the real orders go to.
    pub venue: String,
    /// A Live bot armed this session: it may start new cycles. False after
    /// every restart until the typed LIVE (`strategy_arm_live`).
    pub armed: bool,
}

#[derive(Default)]
pub struct StrategyLiveManager {
    states: Mutex<HashMap<String, LiveState>>,
    /// Live bots armed THIS session (the typed LIVE): only these may start
    /// new cycles. Memory only, so a restart always asks again.
    armed: Mutex<std::collections::HashSet<String>>,
    /// Which bots' stored mode is unread: everything before `restore` ran,
    /// then only what it could not read (`mode_of`).
    unread: Mutex<Unread>,
    /// Real fills the store refused, in order (`store_fills`).
    unsaved_fills: Mutex<Vec<FillRow>>,
}

/// Bots whose stored Paper / Live mode is not known.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) enum Unread {
    /// `restore` has not run: no bot can be told apart.
    #[default]
    All,
    /// These ids could not be read; every other bot is known.
    Ids(std::collections::HashSet<String>),
}

/// Whether a bot is on real money (pure): Some(true) = switched to Live or
/// still tied to a real position, Some(false) = Paper, None = its stored
/// mode could not be read. `st` = its state, if it ever had one.
pub(crate) fn mode_from(st: Option<&LiveState>, unread: &Unread, id: &str) -> Option<bool> {
    if let Some(s) = st {
        return Some(s.enabled || has_real_exposure(s));
    }
    match unread {
        Unread::All => None,
        Unread::Ids(ids) => (!ids.contains(id)).then_some(false),
    }
}

impl StrategyLiveManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, id: &str) -> Option<LiveState> {
        self.states.lock().expect("live mutex").get(id).cloned()
    }

    fn put(&self, id: &str, st: LiveState) {
        self.states.lock().expect("live mutex").insert(id.to_string(), st);
    }

    /// `mode_from` for bot `id`: None counts as Live wherever it is asked.
    pub fn mode_of(&self, id: &str) -> Option<bool> {
        let unread = self.unread.lock().expect("live mutex").clone();
        mode_from(self.get(id).as_ref(), &unread, id)
    }

    pub fn is_armed(&self, id: &str) -> bool {
        self.armed.lock().expect("live mutex").contains(id)
    }

    fn arm(&self, id: &str) {
        self.armed.lock().expect("live mutex").insert(id.to_string());
    }

    fn disarm(&self, id: &str) {
        self.armed.lock().expect("live mutex").remove(id);
    }

    pub fn enabled_ids(&self) -> Vec<String> {
        self.states
            .lock()
            .expect("live mutex")
            .iter()
            .filter(|(_, s)| s.enabled)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Live strategy bots: (switched on, halted).
    pub fn counts(&self) -> (usize, usize) {
        let g = self.states.lock().expect("live mutex");
        (g.values().filter(|s| s.enabled).count(), g.values().filter(|s| s.halted.is_some()).count())
    }

    /// Real money in play: a bot switched to live, or a position this module
    /// still holds.
    pub fn has_exposure(&self) -> bool {
        self.states
            .lock()
            .expect("live mutex")
            .values()
            .any(needs_mirror)
    }

    /// (symbol, algo id) of every exchange stop the mirror holds: the
    /// foreign-trade check counts their fills as this app's.
    pub fn stop_algos(&self) -> Vec<(String, i64)> {
        self.states
            .lock()
            .expect("live mutex")
            .values()
            .filter_map(|s| Some((s.symbol.clone()?, s)))
            .flat_map(|(symbol, s)| {
                // Also those being replaced or cancelled: they can still fire.
                let ids = s.stop_algo_id.into_iter().chain(s.prev_stop.as_ref().map(|p| p.id)).chain(s.stale_stops.iter().copied());
                ids.map(move |id| (symbol.clone(), id)).collect::<Vec<_>>()
            })
            .collect()
    }

    pub(crate) fn snapshot(&self) -> HashMap<String, LiveState> {
        self.states.lock().expect("live mutex").clone()
    }
}

/// Real money is in play anywhere in the app: a signal position or bot, or a
/// live strategy bot. Updates, vault locks and key changes wait while it holds.
pub fn live_exposure(app: &AppHandle) -> bool {
    app.state::<BotManager>().has_live_exposure() || app.state::<StrategyLiveManager>().has_exposure()
}

/// Whether a live DCA / Grid bot owns `symbol` (one real position per
/// symbol: one-way mode nets every order on it into one position).
pub fn owns_symbol(app: &AppHandle, symbol: &str) -> bool {
    let smgr = app.state::<StrategyManager>();
    app.state::<StrategyLiveManager>()
        .snapshot()
        .iter()
        .filter(|(_, s)| needs_mirror(s))
        .any(|(id, _)| smgr.bot(id).is_some_and(|b| b.cfg.symbol == symbol))
}

fn dir(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_data_dir().ok()
}

fn now_ms() -> u64 {
    super::engine::now_ms()
}

fn save(app: &AppHandle) {
    let Some(d) = dir(app) else { return };
    let snap = app.state::<StrategyLiveManager>().snapshot();
    if let Ok(v) = serde_json::to_string(&snap) {
        // The state in memory stays right and the next save writes all of it;
        // a restart before that would read an older one, so it is said.
        if let Err(e) = app.state::<StoreManager>().set_meta(&d, META_KEY, &v) {
            app.state::<StrategyManager>().note("", "—", "storeWriteFailed", Some(e), now_ms());
        }
    }
}

/// The stored real-money states, read entry by entry so one entry that no
/// longer parses does not take the others with it.
#[derive(Debug, Default)]
pub(crate) struct StoredLive {
    pub states: HashMap<String, LiveState>,
    /// Bots whose entry no longer parses.
    pub unreadable: Vec<String>,
    /// The value (or the read itself) failed: no bot can be told apart.
    pub whole_unreadable: bool,
}

/// `raw`: Ok(None) = nothing stored, Err = the store could not be read.
pub(crate) fn parse_stored(raw: Result<Option<&str>, ()>) -> StoredLive {
    let mut out = StoredLive::default();
    let raw = match raw {
        Ok(Some(raw)) => raw,
        Ok(None) => return out,
        Err(()) => {
            out.whole_unreadable = true;
            return out;
        }
    };
    let Ok(map) = serde_json::from_str::<HashMap<String, serde_json::Value>>(raw) else {
        out.whole_unreadable = true;
        return out;
    };
    for (id, v) in map {
        match serde_json::from_value::<LiveState>(v) {
            Ok(st) => {
                out.states.insert(id, st);
            }
            Err(_) => out.unreadable.push(id),
        }
    }
    out.unreadable.sort();
    out
}

fn read_stored(app: &AppHandle) -> (StoredLive, Option<String>) {
    let Some(d) = dir(app) else {
        return (parse_stored(Err(())), None);
    };
    match app.state::<StoreManager>().get_meta(&d, META_KEY) {
        Ok(raw) => (parse_stored(Ok(raw.as_deref())), raw),
        Err(_) => (parse_stored(Err(())), None),
    }
}

/// Loads the persisted states at startup. Every Live bot comes back unarmed:
/// its next start needs the typed LIVE (`start_refusal`).
///
/// A state that cannot be read fails closed, never as "no live bots" (a real
/// DCA bot would resume on paper and the mirror forget the real position it
/// holds). The raw value is copied to its own meta key before anything can
/// overwrite it, every bot it may concern stays stopped (`stored_live_ids`),
/// and the feed says so.
pub fn restore(app: &AppHandle) {
    let Some(d) = dir(app) else { return };
    let (stored, raw) = read_stored(app);
    if stored.whole_unreadable || !stored.unreadable.is_empty() {
        if let Some(raw) = raw {
            let key = format!("{META_KEY}.unreadable.{}", now_ms());
            let _ = app.state::<StoreManager>().set_meta(&d, &key, &raw);
        }
        let bots = app.state::<BotManager>();
        if stored.whole_unreadable {
            bots.push_skip("—", "restoreLiveBlocked", Some("DCA/Grid".to_string()));
        }
        let smgr = app.state::<StrategyManager>();
        for id in &stored.unreadable {
            stop_bot(app, id);
            let sym = smgr.bot(id).map(|b| b.cfg.symbol).unwrap_or_default();
            smgr.note(id, &sym, "liveStateUnreadable", None, now_ms());
            bots.push_skip(if sym.is_empty() { "—" } else { &sym }, "restoreLiveBlocked", Some(id.clone()));
        }
    }
    let mgr = app.state::<StrategyLiveManager>();
    // With nothing readable, every bot saved so far has an unknown mode; a
    // bot made after this is known to be Paper.
    let unread: std::collections::HashSet<String> = if stored.whole_unreadable {
        app.state::<StrategyManager>().bots().into_iter().map(|b| b.id).collect()
    } else {
        stored.unreadable.iter().cloned().collect()
    };
    *mgr.unread.lock().expect("live mutex") = Unread::Ids(unread);
    for (id, mut st) in stored.states {
        // While the app was closed the mirror could not act, but the
        // simulation replays those bars on the first pass. Count the downtime
        // as blind, so orders it missed are never sent at today's price.
        if st.enabled {
            st.blind_since = Some(restored_blind_since(st.last_sync_ms, now_ms()));
        }
        mgr.put(&id, st);
    }
    // Real money held or switched on: the engine loop must run even with no
    // open simulated cycle (a close owed to the exchange, a halted bot).
    if LIVE_TRADING_ENABLED && mgr.has_exposure() {
        app.state::<BotManager>().ensure_loop(app.clone());
    }
}

pub(crate) fn ensure_table(c: &rusqlite::Connection) -> Result<(), String> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS strategy_live_fills (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            bot_id TEXT NOT NULL,
            seq INTEGER NOT NULL,
            ts INTEGER NOT NULL,
            client_id TEXT,
            order_id INTEGER,
            kind TEXT NOT NULL,
            signed_qty REAL NOT NULL,
            price REAL NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_strategy_live_fills_bot ON strategy_live_fills(bot_id, seq);",
    )
    .map_err(|e| e.to_string())
}

/// One real fill as `strategy_live_fills` stores it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FillRow {
    bot_id: String,
    seq: u32,
    ts: u64,
    client_id: Option<String>,
    order_id: i64,
    kind: String,
    signed_qty: f64,
    price: f64,
}

/// Writes `rows` in order and stops at the first refusal: how many went in
/// and why it stopped.
fn write_fills(c: &rusqlite::Connection, rows: &[FillRow]) -> (usize, Option<String>) {
    for (i, f) in rows.iter().enumerate() {
        let res = c.execute(
            "INSERT INTO strategy_live_fills(bot_id, seq, ts, client_id, order_id, kind, signed_qty, price) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            rusqlite::params![f.bot_id, f.seq, f.ts as i64, f.client_id, f.order_id, f.kind, f.signed_qty, f.price],
        );
        if let Err(e) = res {
            return (i, Some(e.to_string()));
        }
    }
    (rows.len(), None)
}

/// Writes the fills the store refused earlier, then `new`. What it refuses
/// now waits in memory for the next pass: a lost fill would leave the
/// cycle's real result wrong for good.
fn store_fills(app: &AppHandle, new: Option<FillRow>) -> Result<(), String> {
    let lmgr = app.state::<StrategyLiveManager>();
    let mut waiting = lmgr.unsaved_fills.lock().expect("unsaved fills mutex");
    waiting.extend(new);
    if waiting.is_empty() {
        return Ok(());
    }
    let (done, error) = match dir(app) {
        None => (0, Some("app data dir unavailable".to_string())),
        Some(d) => app
            .state::<StoreManager>()
            .strategy(&d, |c| {
                ensure_table(c)?;
                Ok(write_fills(c, &waiting))
            })
            .unwrap_or_else(|e| (0, Some(e))),
    };
    waiting.drain(..done);
    error.map_or(Ok(()), Err)
}

#[allow(clippy::too_many_arguments)]
fn record_fill(app: &AppHandle, bot_id: &str, seq: u32, client_id: Option<&str>, order_id: i64, kind: &str, signed_qty: f64, price: f64) {
    let row = FillRow {
        bot_id: bot_id.to_string(),
        seq,
        ts: now_ms(),
        client_id: client_id.map(str::to_string),
        order_id,
        kind: kind.to_string(),
        signed_qty,
        price,
    };
    if let Err(e) = store_fills(app, Some(row)) {
        let smgr = app.state::<StrategyManager>();
        let sym = smgr.bot(bot_id).map(|b| b.cfg.symbol).unwrap_or_default();
        smgr.note(bot_id, &sym, "storeWriteFailed", Some(e), now_ms());
    }
}

/// The recorded fills of one cycle: their signed sum, and whether the order
/// `client_id` is among them. None when the store cannot be read.
fn cycle_net(app: &AppHandle, bot_id: &str, seq: u32, client_id: &str) -> Option<(f64, bool)> {
    // A fill still waiting for the store would be missing from the sum.
    store_fills(app, None).ok()?;
    let d = dir(app)?;
    app.state::<StoreManager>()
        .strategy(&d, |c| {
            ensure_table(c)?;
            c.query_row(
                "SELECT COALESCE(SUM(signed_qty), 0.0), COALESCE(MAX(client_id = ?3), 0) FROM strategy_live_fills WHERE bot_id = ?1 AND seq = ?2",
                rusqlite::params![bot_id, seq, client_id],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0)),
            )
            .map_err(|e| e.to_string())
        })
        .ok()
}

/// Every mirrored cycle of a bot, summed.
#[derive(Debug, Clone, Default, PartialEq)]
struct FillTotals {
    /// Cash flow of the closed cycles, before costs.
    gross: f64,
    /// Commission over all fills: Binance's own where the cycle is settled,
    /// else the taker estimate.
    fees: f64,
    /// Funding of the settled cycles.
    funding: f64,
    /// Every recorded cycle is settled: no figure here is an estimate.
    fees_real: bool,
    fills: u32,
}

/// Pure: `summarize` with the settled cycles' own figures in place of what
/// the app recorded for them.
fn totals(rows: &[(u32, f64, f64)], costs: &HashMap<u32, Costs>) -> FillTotals {
    let (open, settled): (Vec<_>, Vec<_>) = rows.iter().copied().partition(|(s, _, _)| !costs.contains_key(s));
    let (gross, fees, _) = summarize(&open);
    let seen: std::collections::HashSet<u32> = settled.iter().map(|r| r.0).collect();
    let mut t = FillTotals { gross, fees, funding: 0.0, fees_real: open.is_empty() && !rows.is_empty(), fills: rows.len() as u32 };
    for c in seen.iter().filter_map(|s| costs.get(s)) {
        t.gross += c.gross;
        t.fees += c.fees;
        t.funding += c.funding;
        t.fees_real &= c.fee_asset.is_none();
    }
    t
}

/// Pure: puts a settled cycle's own figures into its result.
fn apply_costs(cycles: &mut [RealCycle], costs: &HashMap<u32, Costs>) {
    for c in cycles {
        let Some(k) = costs.get(&c.seq) else { continue };
        c.gross_usdt = k.gross;
        c.fees_est_usdt = k.fees;
        c.funding_usdt = Some(k.funding);
        c.fees_real = k.fee_asset.is_none();
        c.fee_asset = k.fee_asset.clone();
        c.net_usdt = k.net();
    }
}

/// The settled cycles of one bot by cycle number.
fn costs_of(c: &rusqlite::Connection, bot_id: &str) -> Result<HashMap<u32, Costs>, String> {
    Ok(live_costs::settled(c, Some(bot_id))?.into_iter().map(|((_, s), k)| (s, k)).collect())
}

/// The bot's totals and its newest cycles.
fn fill_summary(app: &AppHandle, bot_id: &str) -> (FillTotals, Vec<RealCycle>) {
    let Some(d) = dir(app) else { return Default::default() };
    app.state::<StoreManager>()
        .strategy(&d, |c| {
            ensure_table(c)?;
            let mut stmt = c
                .prepare("SELECT seq, signed_qty, price, ts FROM strategy_live_fills WHERE bot_id = ?1 ORDER BY id")
                .map_err(|e| e.to_string())?;
            let rows: Vec<(u32, f64, f64, u64)> = stmt
                .query_map([bot_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)?.max(0) as u64)))
                .map_err(|e| e.to_string())?
                .filter_map(Result::ok)
                .collect();
            let flat: Vec<(u32, f64, f64)> = rows.iter().map(|(s, q, p, _)| (*s, *q, *p)).collect();
            let costs = costs_of(c, bot_id)?;
            let sums = totals(&flat, &costs);
            let mut cycles = real_cycles(&rows);
            apply_costs(&mut cycles, &costs);
            // The simulated close of each mirrored cycle (the decision book):
            // why and when it closed, and the app's full-size figure.
            let mut st = c
                .prepare(
                    "SELECT closed_at, exit_reason, realized_quote - fees_quote - funding_quote, pnl_pct_budget
                     FROM strategy_cycles WHERE bot_id = ?1 AND seq = ?2 AND closed_at IS NOT NULL",
                )
                .map_err(|e| e.to_string())?;
            for rc in &mut cycles {
                rc.sim = st
                    .query_row(rusqlite::params![bot_id, rc.seq], |r| {
                        Ok(SimClose {
                            closed_at: r.get::<_, i64>(0)?.max(0) as u64,
                            exit_reason: r.get(1)?,
                            net_usdt: r.get(2)?,
                            pct_budget: r.get(3)?,
                        })
                    })
                    .ok();
            }
            Ok((sums, cycles))
        })
        .unwrap_or_default()
}

/// How many cycles `real_cycles` returns (the newest).
pub const REAL_CYCLES_SHOWN: usize = 50;

/// `(bot id, cycle seq)` of every cycle the mirror recorded a real fill for.
pub fn mirrored_cycles(c: &rusqlite::Connection) -> Result<std::collections::HashSet<(String, u32)>, String> {
    ensure_table(c)?;
    let mut st = c.prepare("SELECT DISTINCT bot_id, seq FROM strategy_live_fills").map_err(|e| e.to_string())?;
    let keys = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    Ok(keys)
}

/// The real result of cycles `seqs` of a bot (`real_cycles` over their
/// fills only, so an old cycle is not cut by `REAL_CYCLES_SHOWN`). A cycle
/// without a fill is absent.
pub fn real_cycles_of(c: &rusqlite::Connection, bot_id: &str, seqs: &std::collections::HashSet<u32>) -> Result<Vec<RealCycle>, String> {
    ensure_table(c)?;
    let mut st = c
        .prepare("SELECT seq, signed_qty, price, ts FROM strategy_live_fills WHERE bot_id = ?1 ORDER BY id")
        .map_err(|e| e.to_string())?;
    let rows: Vec<(u32, f64, f64, u64)> = st
        .query_map([bot_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)?.max(0) as u64)))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|(s, _, _, _)| seqs.contains(s))
        .collect();
    let mut cycles = real_cycles(&rows);
    apply_costs(&mut cycles, &costs_of(c, bot_id)?);
    Ok(cycles)
}

/// One mirrored cycle's real fills, summed (strategy_live_fills). Once the
/// cycle is settled (`live_costs`) its figures are Binance's own; before that
/// the fees are the 0.05% taker estimate and funding is unknown.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RealCycle {
    /// The simulated cycle this real one mirrored.
    pub seq: u32,
    /// The fills net to zero: the real position of the cycle is closed.
    pub closed: bool,
    /// Time of the cycle's last real fill (ms): its close once `closed`.
    pub last_fill_ms: u64,
    /// Cash flow of the fills before fees (USDT): the result once `closed`.
    pub gross_usdt: f64,
    /// The commission: Binance's own when `fees_real`, else the estimate.
    pub fees_est_usdt: f64,
    pub fees_real: bool,
    /// Settled, but part of the commission was charged in this asset (BNB):
    /// that part is an estimate in USDT.
    pub fee_asset: Option<String>,
    /// Funding received (+) or paid (-); None until the cycle is settled.
    pub funding_usdt: Option<f64>,
    /// Gross minus the fees, plus the funding once known.
    pub net_usdt: f64,
    /// Peak real position notional at the fill prices (USDT).
    pub max_notional_usdt: f64,
    pub fills: u32,
    /// The simulated cycle's close; None while it is open.
    pub sim: Option<SimClose>,
}

/// How the simulated cycle a real one mirrored closed (strategy_cycles).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SimClose {
    pub closed_at: u64,
    pub exit_reason: Option<String>,
    /// Realized minus fees and funding, at the bot's full size (USDT).
    pub net_usdt: f64,
    pub pct_budget: Option<f64>,
}

/// Pure: per-cycle real results from fills `(seq, signed qty, price, ts ms)`
/// in store order, newest cycle first, at most `REAL_CYCLES_SHOWN`.
pub fn real_cycles(rows: &[(u32, f64, f64, u64)]) -> Vec<RealCycle> {
    let mut per: Vec<(RealCycle, f64)> = Vec::new();
    for (seq, q, p, ts) in rows {
        let i = match per.iter().position(|(c, _)| c.seq == *seq) {
            Some(i) => i,
            None => {
                per.push((
                    RealCycle {
                        seq: *seq,
                        closed: false,
                        last_fill_ms: 0,
                        gross_usdt: 0.0,
                        fees_est_usdt: 0.0,
                        fees_real: false,
                        fee_asset: None,
                        funding_usdt: None,
                        net_usdt: 0.0,
                        max_notional_usdt: 0.0,
                        fills: 0,
                        sim: None,
                    },
                    0.0,
                ));
                per.len() - 1
            }
        };
        let (c, qty) = &mut per[i];
        *qty += q;
        c.gross_usdt -= q * p;
        c.fees_est_usdt += (q * p).abs() * 0.0005;
        c.last_fill_ms = c.last_fill_ms.max(*ts);
        c.max_notional_usdt = c.max_notional_usdt.max(qty.abs() * p);
        c.fills += 1;
    }
    let mut out: Vec<RealCycle> = per
        .into_iter()
        .map(|(mut c, qty)| {
            c.closed = qty.abs() < 1e-9;
            c.net_usdt = c.gross_usdt - c.fees_est_usdt;
            c
        })
        .collect();
    out.sort_by(|a, b| b.seq.cmp(&a.seq));
    out.truncate(REAL_CYCLES_SHOWN);
    out
}

/// Notional (USDT, at the last read entry price) of every real position a
/// live strategy bot holds, as of the last mirror pass.
pub fn real_notionals(app: &AppHandle) -> Vec<f64> {
    app.state::<StrategyLiveManager>()
        .snapshot()
        .values()
        .filter(|s| s.last_real_qty != 0.0)
        .map(|s| s.last_real_qty.abs() * s.last_entry_price)
        .collect()
}

/// Today's realised result (USDT) of the live strategy bots, from the
/// recorded fills; see `summarize_day`.
pub fn day_realized_quote(app: &AppHandle, day_start_ms: u64) -> f64 {
    let Some(d) = dir(app) else { return 0.0 };
    app.state::<StoreManager>()
        .strategy(&d, |c| {
            ensure_table(c)?;
            let mut stmt = c
                .prepare("SELECT bot_id, seq, signed_qty, price, ts FROM strategy_live_fills ORDER BY id")
                .map_err(|e| e.to_string())?;
            let rows: Vec<(String, u32, f64, f64, u64)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)?.max(0) as u64)))
                .map_err(|e| e.to_string())?
                .filter_map(Result::ok)
                .collect();
            Ok(summarize_day(&rows, day_start_ms) + settled_today(&rows, &live_costs::settled(c, None)?, day_start_ms))
        })
        .unwrap_or(0.0)
}

/// Pure: today's realised result from fills `(bot, seq, signed qty, price,
/// ts ms)`: the cash flow of every cycle whose fills net to zero and whose
/// last fill is today, less the taker-fee estimate on today's fills.
pub fn summarize_day(rows: &[(String, u32, f64, f64, u64)], day_start_ms: u64) -> f64 {
    let mut per: HashMap<(&str, u32), (f64, f64, u64)> = HashMap::new();
    let mut fees = 0.0;
    for (bot, seq, q, p, ts) in rows {
        let e = per.entry((bot.as_str(), *seq)).or_default();
        e.0 += q;
        e.1 -= q * p;
        e.2 = e.2.max(*ts);
        if *ts >= day_start_ms {
            fees += (q * p).abs() * 0.0005;
        }
    }
    let realized: f64 = per
        .values()
        .filter(|(q, _, last)| q.abs() < 1e-9 && *last >= day_start_ms)
        .map(|(_, cash, _)| cash)
        .sum();
    realized - fees
}

/// Pure: what settling changes in `summarize_day`: for each settled cycle that
/// closed today, Binance's own net minus the app's recorded one.
fn settled_today(rows: &[(String, u32, f64, f64, u64)], costs: &HashMap<(String, u32), Costs>, day_start_ms: u64) -> f64 {
    let mut per: HashMap<(&str, u32), (f64, u64)> = HashMap::new();
    for (bot, seq, q, p, ts) in rows {
        let e = per.entry((bot.as_str(), *seq)).or_default();
        e.0 += -q * p - (q * p).abs() * live_costs::TAKER_EST;
        e.1 = e.1.max(*ts);
    }
    costs
        .iter()
        .filter_map(|((bot, seq), k)| per.get(&(bot.as_str(), *seq)).filter(|(_, last)| *last >= day_start_ms).map(|(net, _)| k.net() - net))
        .sum()
}

/// Pure: cash flow of every cycle whose fills net to zero (closed), the
/// taker-fee estimate over all fills, and the count.
pub fn summarize(rows: &[(u32, f64, f64)]) -> (f64, f64, u32) {
    let mut per: HashMap<u32, (f64, f64)> = HashMap::new();
    let mut fees = 0.0;
    for (seq, q, p) in rows {
        let e = per.entry(*seq).or_default();
        e.0 += q;
        e.1 -= q * p;
        fees += (q * p).abs() * 0.0005;
    }
    let realized = per
        .values()
        .filter(|(q, _)| q.abs() < 1e-9)
        .map(|(_, cash)| cash)
        .sum();
    (realized, fees, rows.len() as u32)
}

/// Stops one strategy bot from starting new cycles (open cycle untouched).
fn stop_bot(app: &AppHandle, id: &str) {
    let mgr = app.state::<StrategyManager>();
    if let Some(mut b) = mgr.bot(id) {
        if b.state != BotRunState::Dead {
            b.state = BotRunState::Stopped;
        }
        super::strategy::engine::save_bot(app, &b);
        mgr.put_bot(b);
    }
}

/// Whether `cfg` has a protective level the exchange stop can rest at.
pub fn has_protective_level(cfg: &StrategyConfig) -> bool {
    if cfg.max_drawdown_pct.is_some_and(|p| p > 0.0) {
        return true;
    }
    match &cfg.params {
        StrategyParams::Dca(p) => p.sl_pct.is_some_and(|v| v > 0.0) || p.stop_margin_pct.is_some_and(|v| v > 0.0),
        StrategyParams::Grid(p) => p.stop_out_pct.is_some_and(|v| v > 0.0) || p.stop_margin_pct.is_some_and(|v| v > 0.0),
    }
}

/// "as" + last 8 of the bot id + "-" + seq + "-" + n (<= 36 chars, the
/// Binance newClientOrderId limit). "as" keeps these apart from the signal
/// bot's "ae" ids, which its reconciler treats as its own.
pub fn client_id(bot_id: &str, seq: u32, n: u32) -> String {
    let short: String = bot_id.chars().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect();
    format!("as{short}-{seq}-{n}")
}

/// The client id of a stop placement: `client_id` with the time in place of
/// the counter, so it never repeats (at most 35 characters, letters, digits
/// and dashes: Binance's clientAlgoId form).
pub fn stop_client_id(bot_id: &str, seq: u32, now_ms: u64) -> String {
    let base = client_id(bot_id, seq, 0);
    format!("{}{now_ms}", base.strip_suffix('0').unwrap_or(&base))
}

/// The order the mirror sends this tick, decided purely.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Nothing,
    /// Close the whole real position (reduce-only, in parts if needed).
    Flatten { long: bool, qty: f64 },
    /// Add exposure: BUY when `long`, SELL when not.
    Open { long: bool, qty: f64 },
    /// Reduce part of a position held on side `long`.
    Reduce { long: bool, qty: f64 },
    /// The difference is below what the exchange accepts; wait for more.
    Wait,
    /// An opening order the mirror holds back this pass (the bot is stopped,
    /// or Binance just refused an order as too small). Never from
    /// `plan_step`; the real position stays smaller than the simulated one.
    Withheld,
}

/// What the blind guard lets a pass do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BlindGuard {
    /// Act on the step; `clear_blind` once the real position matches the
    /// simulated one as closely as the exchange allows.
    Act { clear_blind: bool },
    /// Stop: the simulation traded while the mirror could not act.
    Halt,
}

/// Pure: the blind guard. A blind spell (vault locked, Binance unreadable,
/// app closed) longer than the grace halts any pass that would add or cut
/// exposure at today's price. A Flatten still goes out (it only closes) but
/// does NOT end the spell: when the simulation closed one cycle and opened
/// the next while the mirror was blind, the old position is flattened on
/// one pass and the new cycle's whole accumulated ladder would be opened at
/// market on the next. Only a pass whose real position already matches the
/// simulation (Nothing, or a difference below the exchange minimum) clears
/// it.
pub fn blind_guard(blind_since: Option<u64>, now: u64, step: &Step) -> BlindGuard {
    let long = blind_since.is_some_and(|t| now.saturating_sub(t) > BLIND_GRACE_MS);
    match step {
        Step::Open { .. } | Step::Reduce { .. } if long => BlindGuard::Halt,
        Step::Nothing | Step::Wait => BlindGuard::Act { clear_blind: true },
        Step::Open { .. } | Step::Reduce { .. } | Step::Flatten { .. } | Step::Withheld => BlindGuard::Act { clear_blind: false },
    }
}

/// Pure: the blind spell a jump of the simulation stands for. The PC slept,
/// or the 1m bars stopped coming: no pass failed, yet the bars missed are
/// walked at once when they arrive, and the mirror would send their orders at
/// today's price. `seen` = the last bar's close at the previous comparison,
/// `bar` = now. Returns (blind since, the new `seen`).
///
/// `active` = the bot runs or has an open cycle. A bot that had nothing to
/// mirror starts from `now`: old bars before its start are no missed orders.
pub fn walk_gap(seen: Option<u64>, bar: u64, active: bool, now: u64) -> (Option<u64>, Option<u64>) {
    if !active {
        return (None, None);
    }
    let Some(seen) = seen else { return (None, Some(now)) };
    if bar <= seen {
        return (None, Some(seen));
    }
    // The next bar closes one minute after the last one.
    let due = seen + 60_000;
    let gap = now.saturating_sub(due) > BLIND_GRACE_MS;
    (gap.then_some(due), Some(bar))
}

/// Pure: whether the mirror may send an opening order for cycle `seq`. A
/// stopped bot (Stop, Stop all live, or back from a restart) gets no new
/// real exposure: no safety order, no grid entry, no new cycle. Its open
/// position stays under the exchange stop and is closed (reduce-only) at
/// the cycle's take profit or stop. A cycle that had an opening withheld
/// stays reduce-only to its end, even if the bot is started again, so the
/// skipped orders are never sent later at an unrelated price.
pub fn opens_allowed(running: bool, reduce_only_seq: Option<u32>, seq: u32) -> bool {
    running && reduce_only_seq != Some(seq)
}

/// Pure: the step after the hold-backs. `opens_ok` from `opens_allowed`;
/// `backoff` = Binance refused an opening order as too small within the
/// last minute. Closes and reductions always go out. Returns the step and
/// whether an opening was withheld because the bot is stopped.
pub fn filter_step(step: Step, first_order: bool, opens_ok: bool, backoff: bool) -> (Step, bool) {
    match step {
        Step::Open { .. } if !opens_ok => (Step::Withheld, true),
        // A stopped bot whose first order is under the minimum: nothing to
        // close, nothing to send.
        Step::Wait if first_order && !opens_ok => (Step::Withheld, false),
        Step::Open { .. } if backoff => (Step::Withheld, false),
        other => (other, false),
    }
}

/// Binance refused an opening order as below the symbol's minimum (-4164
/// MIN_NOTIONAL; -1013 a filter failure): a size problem, not a broken
/// order path. It waits like `Step::Wait` and is not counted as a failure.
/// The account-setup refusal in `e` (`ccxt::CODE_ACCOUNT_SETUP`), as the
/// note key the user reads (`strategy.notes.*`); only keys the UI knows.
pub(crate) fn account_setup_key(e: &XErr) -> Option<&'static str> {
    match e {
        XErr::Rejected { code: crate::exchange::venue::ccxt::CODE_ACCOUNT_SETUP, msg } => {
            crate::exchange::venue::ccxt::ACCOUNT_SETUP_KEYS.iter().copied().find(|k| *k == msg)
        }
        _ => None,
    }
}

pub fn is_min_size_rejection(e: &XErr) -> bool {
    matches!(e, XErr::Rejected { code: -4164 | -1013, .. })
}

/// Pure: the order that moves the real position from `synced` toward
/// `desired`. A sign change is done in two passes (reduce to flat first).
/// `min_notional` is the symbol's MIN_NOTIONAL with the drift margin
/// (`SymbolRules::min_notional_with_margin`); reduce-only orders are exempt
/// from it on Binance (-4164 "unless you choose reduce only").
pub fn plan_step(synced: f64, desired: f64, lot: LotStep, price: f64, min_notional: f64) -> Step {
    let half_step = lot.step.max(1e-12) / 2.0;
    if (desired - synced).abs() < half_step {
        return Step::Nothing;
    }
    if desired.abs() < half_step {
        return if synced.abs() < half_step {
            Step::Nothing
        } else {
            Step::Flatten { long: synced > 0.0, qty: synced.abs() }
        };
    }
    let same_side = synced.abs() < half_step || (synced > 0.0) == (desired > 0.0);
    if same_side && desired.abs() > synced.abs() {
        let qty = quantize_qty(desired.abs() - synced.abs(), lot);
        // A position already held and a gap under one lot step: the real
        // position is the simulated one as closely as the exchange can hold
        // it (the pilot's first order floors to the step), nothing to wait
        // for. As a Wait it noted "under the exchange minimum" on every pass
        // after the first fill (owner testnet, 14 Dec 2026).
        if qty <= 0.0 && synced.abs() >= half_step {
            return Step::Nothing;
        }
        if qty <= 0.0 || qty * price < min_notional {
            return Step::Wait;
        }
        return Step::Open { long: desired > 0.0, qty };
    }
    if same_side {
        // Smaller position on the same side; under one lot step is as close
        // as the exchange can hold it.
        let qty = quantize_qty(synced.abs() - desired.abs(), lot);
        if qty <= 0.0 {
            return Step::Nothing;
        }
        return Step::Reduce { long: synced > 0.0, qty };
    }
    // Opposite side: flat first, the new side on the next pass.
    Step::Flatten { long: synced > 0.0, qty: synced.abs() }
}

/// Pure: a stop is only placed on the adverse side of the market (a sell
/// stop below a long, a buy stop above a short); one on the wrong side would
/// fire at once. The simulation exits there on its next bar anyway.
pub fn stop_is_placeable(long: bool, stop: f64, mark: f64) -> bool {
    stop > 0.0 && mark > 0.0 && if long { stop < mark } else { stop > mark }
}

/// One mirror pass over every live strategy bot. Called from the engine tick
/// right after the strategy phase.
pub async fn sync_all(app: &AppHandle) {
    if !LIVE_TRADING_ENABLED {
        return;
    }
    let lmgr = app.state::<StrategyLiveManager>();
    let _ = store_fills(app, None);
    let ids: Vec<String> = lmgr
        .snapshot()
        .into_iter()
        .filter(|(_, s)| needs_mirror(s))
        .map(|(id, _)| id)
        .collect();
    if ids.is_empty() {
        return;
    }
    let smgr = app.state::<StrategyManager>();
    let vault = app.state::<VaultManager>();
    let reset_at = super::engine::reconcile::vault_reset_at(app);
    let mut locked = false;
    for id in ids {
        // One bot at a time: a Stop or Close waits for the bot in hand, not
        // for every Live bot (the lock is fair, so it goes next). What the
        // command changed is read again here.
        let _guard = smgr.op_lock.lock().await;
        if !lmgr.get(&id).is_some_and(|st| needs_mirror(&st)) {
            continue;
        }
        // Before the key is even looked up: a held bot gets no exchange call.
        if lmgr.get(&id).is_some_and(|st| held_by_key_reset(&st, reset_at)) {
            hold_for_key_reset(app, &lmgr, &smgr, &id);
            continue;
        }
        let venue = lmgr.get(&id).map(|st| st.venue().to_string()).unwrap_or_else(default_venue);
        match vault.credential(&venue) {
            Some(cred) => {
                // The vault is open again: a "vault locked" wait is over, so
                // it never stays as the bot's "Last note" (owner testnet,
                // 14 Dec 2026: the note outlived the unlock by minutes).
                smgr.retract_note(&id, &["liveVaultLocked"]);
                sync_bot(app, &id, &cred, reset_at).await
            }
            None => {
                let sym = smgr.bot(&id).map(|b| b.cfg.symbol).unwrap_or_default();
                let has_work = lmgr.get(&id).is_some_and(|st| {
                    vault_lock_stops_orders(lmgr.is_armed(&id), smgr.has_open_cycle(&id), st.synced_qty, st.last_real_qty)
                });
                if has_work {
                    smgr.note(&id, &sym, "liveVaultLocked", None, now_ms());
                }
                mark_blind(&lmgr, &id);
                locked = true;
            }
        }
    }
    if locked {
        save(app);
    }
}

/// Pure: whether a locked vault keeps this Live bot from sending an order,
/// so "Vault locked: orders wait" is true for it. An unarmed bot (every Live
/// bot after a restart) with no open cycle and nothing held on the exchange
/// sends nothing either way: the note would only mislead.
pub fn vault_lock_stops_orders(armed: bool, open_cycle: bool, synced_qty: f64, real_qty: f64) -> bool {
    armed || open_cycle || synced_qty != 0.0 || real_qty != 0.0
}

/// Halts a bot held by a vault reset, once: it stops starting cycles, is
/// disarmed and says why. Later passes skip it without a word.
fn hold_for_key_reset(app: &AppHandle, lmgr: &StrategyLiveManager, smgr: &StrategyManager, id: &str) {
    let Some(mut st) = lmgr.get(id) else { return };
    if st.halted.as_deref() == Some(HELD_BY_KEY_RESET) {
        return;
    }
    st.halted = Some(HELD_BY_KEY_RESET.into());
    let symbol = smgr.bot(id).map(|b| b.cfg.symbol).or_else(|| st.symbol.clone()).unwrap_or_default();
    lmgr.disarm(id);
    lmgr.put(id, st);
    save(app);
    stop_bot(app, id);
    smgr.note(id, &symbol, HELD_BY_KEY_RESET, None, now_ms());
}

/// The user's close of a bot held by a vault reset: the open simulated
/// cycle closes in the app (exit `keyResetBookClose`), the bot stops and
/// goes back to Paper. No exchange call: the real position and its stop, if
/// the exchange still holds them, are the user's to close there. Caller
/// holds the strategy `op_lock`.
pub async fn close_held_in_book(app: &AppHandle, id: &str) -> Result<(), String> {
    let smgr = app.state::<StrategyManager>();
    let lmgr = app.state::<StrategyLiveManager>();
    let cur = lmgr.get(id).ok_or_else(|| "botNotLive".to_string())?;
    if smgr.has_open_cycle(id) {
        super::strategy::engine::close_one_locked(app, &smgr, id, ExitReason::KeyResetBookClose, false).await?;
        if smgr.has_open_cycle(id) {
            return Err("priceUnavailable".into());
        }
    }
    let symbol = smgr.bot(id).map(|b| b.cfg.symbol).or_else(|| cur.symbol.clone()).unwrap_or_default();
    lmgr.disarm(id);
    lmgr.put(id, book_closed_state(cur));
    save(app);
    stop_bot(app, id);
    smgr.note(id, &symbol, KEY_RESET_BOOK_CLOSED, None, now_ms());
    Ok(())
}

/// Whether the bot is held by a vault reset now (reads the store's marker).
pub fn is_held_by_key_reset(app: &AppHandle, id: &str) -> bool {
    let reset_at = super::engine::reconcile::vault_reset_at(app);
    app.state::<StrategyLiveManager>().get(id).is_some_and(|st| held_by_key_reset(&st, reset_at))
}

/// The mirror could not act this pass (vault locked, Binance unreadable).
fn mark_blind(lmgr: &StrategyLiveManager, id: &str) {
    if let Some(mut st) = lmgr.get(id) {
        st.blind_since.get_or_insert(now_ms());
        lmgr.put(id, st);
    }
}

async fn real_position(exchange: &ExchangeManager, cred: &crate::vault::model::ExchangeCredential, symbol: &str) -> Option<(f64, f64, f64)> {
    let acc = exchange.futures_account(cred).await.ok()?;
    Some(
        acc.positions
            .iter()
            .find(|p| p.symbol == symbol)
            .map(|p| (p.position_amt, p.entry_price, p.unrealized_pnl))
            .unwrap_or((0.0, 0.0, 0.0)),
    )
}

/// A blind spell shorter than this (a network blip, a few ticks) is caught
/// up normally; a longer one halts instead of trading at an unrelated price.
const BLIND_GRACE_MS: u64 = 120_000;

/// Consecutive order rejections after which the mirror stops retrying.
const MAX_ORDER_FAILURES: u32 = 3;

/// Tries for a stop on a position that has none, and the pause between them
/// (as on the signal path, `engine::live::place_stop`).
const STOP_TRIES: u32 = 3;
const STOP_RETRY_PAUSE: std::time::Duration = std::time::Duration::from_millis(1_000);
/// How long an exit waits for the status of the bot's stop.
const EXIT_UNREAD_MS: u64 = 600_000;

/// Outcome of keeping the exchange stop in line.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StopOutcome {
    Ok,
    /// A real position has no stop on the exchange and none could be placed.
    Unprotected,
    /// The move of the stop was sent and not confirmed (lost reply). The old
    /// stop stays and is not cancelled; the next pass settles it (the venue
    /// adopts the stop that landed, never sends a second one).
    Unconfirmed,
    /// The bot's own stop fired after the position was read: the caller
    /// reads the position again before anything is placed or closed.
    Fired,
}

/// The three exchange calls `keep_stop` makes: the live client in the app
/// (`LiveStops`), a recording fake in the tests.
/// `place_stop` and `stop_status` also return the trigger the exchange
/// holds (None when its answer carries none): the stop price shown is the
/// exchange's, not the app's. The venue dry run (`bot::venue_dryrun`) drives
/// the same `keep_stop` through this trait.
pub(crate) trait StopVenue {
    /// How the venue moves a stop (`caps::StopMove`).
    fn stop_move(&self) -> StopMove;
    /// Bybit: one stop slot per position (`caps::one_stop_slot`).
    fn one_stop_slot(&self) -> bool;
    async fn place_stop(&self, long: bool, trigger: f64) -> Result<(i64, Option<f64>), XErr>;
    async fn cancel_stop(&self, algo: i64) -> Result<(), XErr>;
    async fn stop_status(&self, algo: i64) -> Result<(String, Option<f64>), XErr>;
    /// `StopMove::InPlace` venues: one call that moves stop `algo` to
    /// `trigger` (Bybit trading-stop, OKX amend-algos) and reads it back;
    /// the id the stop now carries and its level.
    async fn move_stop(&self, algo: i64, trigger: f64) -> Result<(i64, Option<f64>), XErr>;
    /// The id a new stop is sent under, where the venue can look a stop up
    /// by it (Binance). None: the venue settles a lost answer itself.
    fn stop_client_id(&self, _now: u64) -> Option<String> {
        None
    }
    async fn place_stop_as(&self, long: bool, trigger: f64, _client_id: &str) -> Result<(i64, Option<f64>), XErr> {
        self.place_stop(long, trigger).await
    }
    /// The stop sent under `client_id`: algo id, status, trigger.
    async fn find_stop(&self, _client_id: &str) -> Result<(i64, String, Option<f64>), XErr> {
        Err(XErr::Unknown)
    }
    /// Saves the state before a stop is sent, so a crash cannot lose its id.
    fn save_intent(&self, _st: &LiveState) {}
    /// Between two tries of the same placement.
    async fn pause(&self) {}
    /// The time now; `pass` = when the pass started.
    fn clock(&self, pass: u64) -> u64 {
        pass
    }
}

/// The live exchange behind `StopVenue` for one bot's symbol.
struct LiveStops<'a> {
    app: &'a AppHandle,
    bot_id: &'a str,
    seq: u32,
    exchange: &'a ExchangeManager,
    cred: &'a crate::vault::model::ExchangeCredential,
    symbol: &'a str,
}

impl StopVenue for LiveStops<'_> {
    fn stop_move(&self) -> StopMove {
        venue_stop_move(&self.cred.exchange_id)
    }
    fn one_stop_slot(&self) -> bool {
        crate::exchange::venue::caps::one_stop_slot(&self.cred.exchange_id)
    }
    async fn move_stop(&self, algo: i64, trigger: f64) -> Result<(i64, Option<f64>), XErr> {
        // `move_stop` fails unless the level reads back at `trigger`.
        self.exchange.move_stop(self.cred, self.symbol, algo, trigger).await.map(|id| (id, Some(trigger)))
    }
    async fn place_stop(&self, long: bool, trigger: f64) -> Result<(i64, Option<f64>), XErr> {
        self.exchange.place_stop_read(self.cred, self.symbol, long, trigger).await
    }
    async fn cancel_stop(&self, algo: i64) -> Result<(), XErr> {
        self.exchange.cancel_algo(self.cred, self.symbol, algo).await
    }
    async fn stop_status(&self, algo: i64) -> Result<(String, Option<f64>), XErr> {
        self.exchange.algo_read(self.cred, self.symbol, algo).await
    }
    async fn place_stop_as(&self, long: bool, trigger: f64, client_id: &str) -> Result<(i64, Option<f64>), XErr> {
        self.exchange.place_stop_own(self.cred, self.symbol, long, trigger, client_id).await
    }
    async fn find_stop(&self, client_id: &str) -> Result<(i64, String, Option<f64>), XErr> {
        self.exchange.stop_by_client_id(self.cred, self.symbol, client_id).await
    }
    fn stop_client_id(&self, now: u64) -> Option<String> {
        (self.cred.exchange_id == "binance").then(|| stop_client_id(self.bot_id, self.seq, now))
    }
    fn save_intent(&self, st: &LiveState) {
        self.app.state::<StrategyLiveManager>().put(self.bot_id, st.clone());
        save(self.app);
    }
    async fn pause(&self) {
        tokio::time::sleep(STOP_RETRY_PAUSE).await;
    }
    fn clock(&self, _pass: u64) -> u64 {
        now_ms()
    }
}

/// How `exchange_id` moves a stop; Binance (and anything unknown) places
/// beside and cancels.
pub(crate) fn venue_stop_move(exchange_id: &str) -> StopMove {
    crate::exchange::venue::caps::caps(exchange_id).map_or(StopMove::StopBeside, |c| c.stop_move)
}

/// Pure: an algo status under which the stop no longer protects anything:
/// cancelled (by the user in the Binance app, say), expired, rejected, or
/// already fired. Binance's docs show NEW and CANCELED and do not list the
/// rest; TRIGGERING (firing now) is not counted as gone.
pub fn stop_gone(status: &str) -> bool {
    // FAILED: OKX's `order_failed`, the stop fired and its close failed.
    matches!(status, "CANCELED" | "CANCELLED" | "EXPIRED" | "REJECTED" | "FINISHED" | "TRIGGERED" | "FAILED")
}

/// Pure: an error that says the order does not exist (any more): -2011
/// "Unknown order sent" on a cancel, -2013 "Order does not exist" on a read
/// (also what a cancelled or expired algo order reads as after 3 days).
pub fn gone_error(e: &XErr) -> bool {
    matches!(e, XErr::Rejected { code: -2011 | -2013, .. })
}

/// Cancels `algo`; true when it is cancelled or already gone. A failed
/// cancel is read back: a stop the user cancelled (or that fired) is gone,
/// one still NEW (or unreadable) is not.
async fn cancel_or_gone<V: StopVenue>(v: &V, algo: i64) -> bool {
    match v.cancel_stop(algo).await {
        Ok(()) => true,
        Err(e) if gone_error(&e) => true,
        Err(_) => match v.stop_status(algo).await {
            Ok((s, _)) => stop_gone(&s),
            Err(e) => gone_error(&e),
        },
    }
}

/// How long an order Binance does not know (-2013) may still turn up: a
/// request older than its recvWindow (10 s) is refused, plus a margin.
const LATE_ORDER_MS: u64 = 20_000;
/// An order lookup that keeps failing is given up after this long; the
/// account then holds the only answer.
const LOOKUP_GIVE_UP_MS: u64 = 600_000;

/// What became of an opening order whose answer was lost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OpenFate {
    /// No such order is waiting.
    NoOrder,
    Filled(OrderFill),
    /// It did not execute and will not any more.
    NotFilled,
    /// Not decided: nothing new may be opened.
    Unsettled,
}

/// Pure: reads the lookup of an opening order sent `age_ms` ago.
pub fn open_fate(res: Result<OrderState, XErr>, age_ms: u64) -> OpenFate {
    match res {
        Ok(OrderState { fill: Some(f), .. }) => OpenFate::Filled(f),
        Ok(s) if matches!(s.status.as_str(), "CANCELED" | "EXPIRED" | "EXPIRED_IN_MATCH" | "REJECTED") => OpenFate::NotFilled,
        Err(e) if gone_error(&e) && age_ms >= LATE_ORDER_MS => OpenFate::NotFilled,
        _ if age_ms >= LOOKUP_GIVE_UP_MS => OpenFate::NotFilled,
        _ => OpenFate::Unsettled,
    }
}

/// Pure: while an order's answer was missing, the position the mirror held
/// (`held`) left the account: the bot's stop, a liquidation or a manual
/// close took it. Adopting the zero would make the mirror buy it all back.
/// A pending close of the whole position is the one order that ends flat.
pub fn left_while_pending(held: f64, closing: bool, real: f64, tol: f64, fate: &OpenFate) -> bool {
    real.abs() < tol && !closing && (held.abs() >= tol || matches!(fate, OpenFate::Filled(_)))
}

/// Pure: the part of the real position no recorded fill explains, or None.
pub fn unbooked(net: f64, real: f64, tol: f64) -> Option<f64> {
    let diff = real - net;
    (diff.abs() >= tol).then_some(diff)
}

/// Pure: the average price of the trades on one side.
fn side_price(trades: &[UserTrade], buy: bool) -> Option<f64> {
    let side = if buy { Side::Buy } else { Side::Sell };
    let (q, v) = trades.iter().filter(|t| t.side == side).fold((0.0, 0.0), |(q, v), t| (q + t.qty, v + t.qty * t.price));
    (q > 0.0).then(|| v / q)
}

/// Pure: the average price of the newest trades on one side that add up to
/// `qty`: what a position of that size really left at. None when the trades
/// read so far do not cover it.
fn exit_price(trades: &[UserTrade], buy: bool, qty: f64, tol: f64) -> Option<f64> {
    let side = if buy { Side::Buy } else { Side::Sell };
    let mut own: Vec<&UserTrade> = trades.iter().filter(|t| t.side == side && t.qty > 0.0).collect();
    own.sort_by_key(|t| std::cmp::Reverse((t.time, t.id)));
    let (mut left, mut value) = (qty.abs(), 0.0);
    for t in own {
        let q = t.qty.min(left);
        value += q * t.price;
        left -= q;
        if left < tol {
            return Some(value / (qty.abs() - left));
        }
    }
    None
}

/// The price the held position (`signed`) left the account at, from the
/// account's own trades since the last pass that still saw it. None when they
/// cannot be read or do not cover it.
async fn read_exit_price(app: &AppHandle, cred: &crate::vault::model::ExchangeCredential, symbol: &str, st: &LiveState, signed: f64, tol: f64) -> Option<f64> {
    let since = st.prev_sync_ms.max(now_ms().saturating_sub(EXIT_TRADES_MS)).saturating_sub(5_000); // the clocks may differ
    let trades = app.state::<ExchangeManager>().user_trades(cred, symbol, since).await.ok()?;
    exit_price(&trades, signed < 0.0, signed, tol)
}

/// How far back `read_exit_price` looks at most.
const EXIT_TRADES_MS: u64 = 86_400_000;

/// Books the exit of a position that left while the bot was halted or already
/// removed (the user closed it, or its stop fired): without it the cycle would
/// stay open in the records and its result missing from every total.
async fn book_exit(app: &AppHandle, id: &str, cred: &crate::vault::model::ExchangeCredential, symbol: &str, st: &LiveState, price: f64, tol: f64) {
    let Some((net, _)) = cycle_net(app, id, st.seq, "") else { return };
    if net.abs() < tol {
        return;
    }
    let px = read_exit_price(app, cred, symbol, st, net, tol).await.or(st.stop_px).unwrap_or(price);
    record_fill(app, id, st.seq, None, 0, "external", -net, px);
}

/// Records the difference between the real position and the cycle's fills
/// after an order without an answer, at the account's own trade price (or
/// `price` when the trades cannot be read).
#[allow(clippy::too_many_arguments)]
async fn book_difference(app: &AppHandle, id: &str, cred: &crate::vault::model::ExchangeCredential, symbol: &str, st: &LiveState, price: f64, tol: f64) {
    let real = st.synced_qty;
    let Some(diff) = cycle_net(app, id, st.seq, "").and_then(|(net, _)| unbooked(net, real, tol)) else { return };
    let exchange = app.state::<ExchangeManager>();
    let mut px = None;
    if st.pending_ms > 0 {
        let since = st.pending_ms.saturating_sub(5_000); // the clocks may differ
        px = exchange.user_trades(cred, symbol, since).await.ok().and_then(|t| side_price(&t, diff > 0.0));
    }
    let kind = if real.abs() < tol {
        "close"
    } else if (diff > 0.0) == (real > 0.0) {
        "open"
    } else {
        "reduce"
    };
    record_fill(app, id, st.seq, None, 0, kind, diff, px.unwrap_or(price));
}

/// Settles an order whose outcome was not read. The exchange holds the
/// answer: an opening order is looked up by its client id, anything else is
/// read from the position (`st.last_real_qty`, read this pass). Leaves
/// `pending_check` set while the opening order is undecided. False when the
/// account could not be read again: the pass ends.
#[allow(clippy::too_many_arguments)]
async fn settle_pending(app: &AppHandle, id: &str, cred: &crate::vault::model::ExchangeCredential, symbol: &str, st: &mut LiveState, price: f64, tol: f64, now: u64) -> bool {
    let exchange = app.state::<ExchangeManager>();
    let mut fate = OpenFate::NoOrder;
    let mut filled = 0.0;
    if let Some(o) = st.open_sent.clone() {
        fate = open_fate(exchange.order_by_client_id(cred, symbol, &o.client_id).await, now.saturating_sub(o.sent_ms));
        if let OpenFate::Filled(fill) = fate {
            // The position was read before this answer: read it again.
            let Some((q, e, u)) = real_position(&exchange, cred, symbol).await else { return false };
            (st.last_real_qty, st.last_entry_price, st.last_unrealized) = (q, e, u);
            filled = if o.long { fill.executed_qty } else { -fill.executed_qty };
            if !cycle_net(app, id, st.seq, &o.client_id).is_some_and(|(_, booked)| booked) {
                record_fill(app, id, st.seq, Some(&o.client_id), fill.order_id, "open", filled, fill.avg_price);
            }
        }
        if fate != OpenFate::Unsettled {
            st.open_sent = None;
        }
    }
    st.pending_check = st.open_sent.is_some();
    if left_while_pending(st.synced_qty, st.pending_close, st.last_real_qty, tol, &fate) {
        // Keep what was held: the pass books the exit below.
        let net = cycle_net(app, id, st.seq, "").map(|(n, _)| n).filter(|n| n.abs() >= tol);
        st.synced_qty = net.unwrap_or(st.synced_qty + filled);
    } else {
        st.synced_qty = st.last_real_qty;
        if !st.pending_check {
            book_difference(app, id, cred, symbol, st, price, tol).await;
        }
    }
    if !st.pending_check {
        st.pending_close = false;
    }
    true
}

/// What one placement ended in.
#[derive(Debug, PartialEq)]
enum Placed {
    /// Rests on the exchange (answered, or found after a lost answer).
    At((i64, Option<f64>)),
    /// The exchange refused it.
    Refused,
    /// Sent, and it could not be found out whether it rests.
    Lost,
    /// Nothing was sent (hold, network, key refused).
    NotSent,
    /// It was placed and has already fired.
    Fired,
}

/// Sends a stop, up to `tries` times. Where the venue takes this app's own id
/// (Binance) every try uses the same one, also after a lost answer on an
/// earlier pass: the exchange keeps it unique among open orders, so a resend
/// can never leave a second stop, and a lost answer is looked up at once.
/// While the answer is missing the id stays in `st.stop_sent`.
async fn place_own<V: StopVenue>(v: &V, st: &mut LiveState, long: bool, stop: f64, now: u64, tries: u32) -> Placed {
    let mut lost = st.stop_sent.is_some();
    let cid = st.stop_sent.as_ref().map(|s| s.client_id.clone()).or_else(|| v.stop_client_id(v.clock(now)));
    for attempt in 0..tries {
        if attempt > 0 {
            v.pause().await;
        }
        let sent = match &cid {
            Some(c) => {
                st.stop_sent = Some(StopSent { client_id: c.clone(), sent_ms: v.clock(now), trigger: stop });
                v.save_intent(st);
                v.place_stop_as(long, stop, c).await
            }
            None => v.place_stop(long, stop).await,
        };
        let mut refused = false;
        match sent {
            Ok(placed) => {
                st.stop_sent = None;
                return Placed::At(placed);
            }
            Err(XErr::Unknown) => lost = true,
            Err(XErr::Rejected { .. }) => refused = true,
            Err(XErr::InvalidCredentials { .. }) if !lost => {
                st.stop_sent = None;
                return Placed::NotSent;
            }
            Err(_) => {}
        }
        // Refused may mean "this id already rests": look before believing it.
        if let Some(c) = cid.as_ref().filter(|_| lost) {
            match v.find_stop(c).await {
                Ok((id, s, px)) if algo_fired(&s) => {
                    st.prev_stop = Some(PrevStop { id, px: px.unwrap_or(stop) });
                    st.stop_sent = None;
                    return Placed::Fired;
                }
                Ok((_, s, _)) if stop_gone(&s) => lost = false,
                Ok((id, _, px)) => {
                    st.stop_sent = None;
                    return Placed::At((id, px));
                }
                Err(e) if refused && !gone_error(&e) => return Placed::Lost,
                Err(_) => {}
            }
        }
        if refused {
            if !lost {
                st.stop_sent = None;
            }
            return Placed::Refused;
        }
    }
    if lost {
        return Placed::Lost;
    }
    st.stop_sent = None;
    Placed::NotSent
}

/// Looks up a stop whose answer was lost on an earlier pass. One that rests
/// becomes the bot's stop, and the one it was to replace is cancelled with
/// the other old stops. True: it fired.
async fn settle_stop<V: StopVenue>(v: &V, st: &mut LiveState, now: u64) -> bool {
    let Some(sent) = st.stop_sent.clone() else { return false };
    match v.find_stop(&sent.client_id).await {
        Ok((id, s, px)) if algo_fired(&s) => {
            st.stop_sent = None;
            st.prev_stop = Some(PrevStop { id, px: px.unwrap_or(sent.trigger) });
            return true;
        }
        Ok((_, s, _)) if stop_gone(&s) => st.stop_sent = None,
        Ok((id, _, px)) => {
            st.stop_sent = None;
            if let Some(old) = replace_stop(st, (id, px), sent.trigger, now) {
                st.stale_stops.push(old);
            }
        }
        // Not known to the exchange, and too old to still arrive.
        Err(e) if gone_error(&e) && v.clock(now).saturating_sub(sent.sent_ms) >= LATE_ORDER_MS => st.stop_sent = None,
        Err(_) => {}
    }
    false
}

/// Pure: whether the cycle that just ended was a real pilot cycle of this
/// Live period.
fn finished_pilot_cycle(st: &LiveState) -> bool {
    st.pilot_cycles_left > 0 && st.order_n > 0 && st.cycle_factor > 0.0
}

/// Pure: whether a stop of this bot may still rest on the exchange.
fn holds_own_stop(st: &LiveState) -> bool {
    st.stop_algo_id.is_some() || !st.stale_stops.is_empty() || st.stop_sent.is_some()
}

/// Records a stop that took over from the current one; the id of the old one
/// when it is another order and has to be cancelled.
fn replace_stop(st: &mut LiveState, placed: (i64, Option<f64>), sent: f64, now: u64) -> Option<i64> {
    let old = st.stop_algo_id.filter(|old| *old != placed.0);
    if let Some(id) = old {
        st.prev_stop = st.stop_px.map(|px| PrevStop { id, px });
    }
    placed_stop(st, placed, sent, now);
    old
}

/// Who closed a position that left the account.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Closer {
    /// The bot's own stop, at this trigger.
    OwnStop(Option<f64>),
    Outside,
    /// A stop's status could not be read: not known yet.
    Unread,
}

/// Reads every stop of the bot that may have fired: the current one, the one
/// it replaced, and one whose placement was never answered. A failed read is
/// not a "no".
async fn who_closed<V: StopVenue>(v: &V, st: &LiveState) -> Closer {
    let mut unread = false;
    let known = st.stop_algo_id.map(|id| (id, st.stop_px)).into_iter().chain(st.prev_stop.as_ref().map(|p| (p.id, Some(p.px))));
    for (id, px) in known {
        match v.stop_status(id).await {
            Ok((s, _)) if algo_fired(&s) => return Closer::OwnStop(px),
            Ok(_) | Err(XErr::Rejected { .. } | XErr::InvalidCredentials { .. }) => {}
            Err(_) => unread = true,
        }
    }
    if let Some(sent) = &st.stop_sent {
        match v.find_stop(&sent.client_id).await {
            Ok((_, s, px)) if algo_fired(&s) => return Closer::OwnStop(px.or(Some(sent.trigger))),
            Ok(_) | Err(XErr::Rejected { .. } | XErr::InvalidCredentials { .. }) => {}
            Err(_) => unread = true,
        }
    }
    if unread {
        Closer::Unread
    } else {
        Closer::Outside
    }
}

/// Keeps one closePosition stop at `stop` for a real position of `real`.
///
/// - Every `STOP_CHECK_MS` the stop is read back. One that is gone (the
///   user cancelled it in the Binance app, it expired) is placed again at
///   the cycle's level (or its last level); if that fails the position is
///   `Unprotected` and the caller closes it.
/// - A moved level places the NEW stop first and then cancels the old one,
///   so the position is never without a stop in between. Binance documents
///   no limit of one closePosition stop per side, but does not promise two
///   either: if the new one is refused, the old one is cancelled first and
///   the new one placed (the pre-0.3.26 order). A cancel that fails is read
///   back: a stop already gone counts as cancelled, so a new one is always
///   placed; one still there stays and is retried next pass.
/// - A replaced stop whose cancel did not confirm is kept in `stale_stops`
///   and cancelled on later passes.
/// - Bybit and OKX (`StopMove::InPlace`) move the one stop they hold in a
///   single call (`move_in_place`): no second stop, no cancel, no moment
///   without a stop. OKX allows one whole-position algo per position, so
///   the place-beside above was refused there and fell back to cancel-first,
///   which left the position without a stop between the two calls.
/// - Bybit (`one_stop_slot`): a superseded stop id is dropped, never
///   cancelled. A cancel writes "0" into the position's one slot, so it
///   would delete whatever stop replaced it; which id wrote the slot is not
///   known after an app restart. The stop itself is read from the position
///   each minute.
/// - The current stop is never treated as stale (an OKX amend keeps its id).
pub(crate) async fn keep_stop<V: StopVenue>(v: &V, st: &mut LiveState, real: f64, stop: Option<f64>, price: f64, tick: f64, now: u64) -> StopOutcome {
    // A stop whose answer was lost is settled before anything new is sent.
    if settle_stop(v, st, now).await && real != 0.0 {
        return StopOutcome::Fired;
    }
    let mut left = Vec::new();
    for old in std::mem::take(&mut st.stale_stops) {
        if Some(old) == st.stop_algo_id || v.one_stop_slot() {
            continue;
        }
        if !cancel_or_gone(v, old).await {
            left.push(old);
        }
    }
    st.stale_stops = left;
    if real == 0.0 {
        st.prev_stop = None;
        if let Some(algo) = st.stop_algo_id {
            if cancel_or_gone(v, algo).await {
                st.stop_algo_id = None;
                (st.stop_px, st.stop_confirmed) = (None, false);
            }
        }
        return StopOutcome::Ok;
    }
    let long = real > 0.0;
    // Is the stop still on the exchange?
    let mut vanished_px = None;
    let mut vanished = false;
    if let Some(algo) = st.stop_algo_id {
        if now.saturating_sub(st.stop_checked_ms) >= STOP_CHECK_MS {
            st.stop_checked_ms = now;
            let gone = match v.stop_status(algo).await {
                // It fired after the position was read: not missing. Read
                // again next pass, never place another over it.
                Ok((s, _)) if algo_fired(&s) => {
                    st.stop_checked_ms = 0;
                    return if stop_gone(&s) { StopOutcome::Fired } else { StopOutcome::Ok };
                }
                Ok((s, px)) => {
                    // The trigger the exchange holds is the stop shown; if it
                    // is not the cycle's level the move below puts it right.
                    if let Some(px) = px.filter(|_| !stop_gone(&s)) {
                        (st.stop_px, st.stop_confirmed) = (Some(px), true);
                    }
                    stop_gone(&s)
                }
                Err(e) => gone_error(&e),
            };
            if gone {
                vanished = true;
                vanished_px = st.stop_px;
                st.stop_algo_id = None;
                (st.stop_px, st.stop_confirmed) = (None, false);
            }
        }
    }
    let Some(stop) = stop.or(vanished_px).map(|s| quantize_price(s, tick)) else {
        return if vanished { StopOutcome::Unprotected } else { StopOutcome::Ok };
    };
    let moved = st.stop_px.map_or(true, |old| (old - stop).abs() / stop > STOP_MOVE_MIN);
    if !moved {
        return StopOutcome::Ok;
    }
    if !stop_is_placeable(long, stop, price) {
        // The market is already past the level: the simulation exits on its
        // next bar, and an existing stop stays where it is. A stop that
        // vanished cannot be put back there: the position is closed.
        return if vanished { StopOutcome::Unprotected } else { StopOutcome::Ok };
    }
    let Some(old) = st.stop_algo_id else {
        return place_bare(v, st, long, stop, now).await;
    };
    if v.stop_move() == StopMove::InPlace {
        return move_in_place(v, st, long, old, stop, now).await;
    }
    match place_own(v, st, long, stop, now, 1).await {
        Placed::At(placed) => {
            // OKX keeps one full-position stop: placing beside it moves the
            // existing one in place and answers with its id. Never cancel it.
            if let Some(old) = replace_stop(st, placed, stop, now) {
                if !cancel_or_gone(v, old).await {
                    st.stale_stops.push(old);
                }
            }
            StopOutcome::Ok
        }
        Placed::Refused => {
            // Refused beside the old stop: cancel first, then place.
            if !cancel_or_gone(v, old).await {
                return StopOutcome::Ok; // the old stop is still there
            }
            st.prev_stop = st.stop_px.map(|px| PrevStop { id: old, px });
            st.stop_algo_id = None;
            (st.stop_px, st.stop_confirmed) = (None, false);
            place_bare(v, st, long, stop, now).await
        }
        // Sent and not confirmed: the old stop still protects; the next
        // pass settles what landed before anything new is sent.
        Placed::Lost => StopOutcome::Unconfirmed,
        // Not sent (hold, network): the move is tried again next pass.
        Placed::NotSent => StopOutcome::Ok,
        Placed::Fired => StopOutcome::Fired,
    }
}

/// Places the stop of a position that has none. A brief network error, a
/// rate limit or a lost answer is tried again before the position counts as
/// unprotected (the caller then closes it).
async fn place_bare<V: StopVenue>(v: &V, st: &mut LiveState, long: bool, stop: f64, now: u64) -> StopOutcome {
    match place_own(v, st, long, stop, now, STOP_TRIES).await {
        Placed::At(placed) => {
            placed_stop(st, placed, stop, now);
            StopOutcome::Ok
        }
        Placed::Fired => StopOutcome::Fired,
        Placed::Refused | Placed::Lost | Placed::NotSent => StopOutcome::Unprotected,
    }
}

/// `keep_stop`'s move on a `StopMove::InPlace` venue: one call, so the
/// position holds a stop before, during and after it. A failed move is read
/// back at once: a stop still resting keeps protecting at its old level and
/// the move is tried again next pass; one that is gone is placed again at
/// the new level, and if that fails the position is `Unprotected` (the
/// caller closes it reduce-only).
async fn move_in_place<V: StopVenue>(v: &V, st: &mut LiveState, long: bool, old: i64, stop: f64, now: u64) -> StopOutcome {
    let failed = match v.move_stop(old, stop).await {
        Ok(moved) => {
            placed_stop(st, moved, stop, now);
            return StopOutcome::Ok;
        }
        Err(e) => e,
    };
    st.stop_checked_ms = now;
    let gone = match v.stop_status(old).await {
        Ok((s, _)) if algo_fired(&s) => {
            st.stop_checked_ms = 0;
            return if stop_gone(&s) { StopOutcome::Fired } else { StopOutcome::Ok };
        }
        Ok((s, px)) => {
            if let Some(px) = px.filter(|_| !stop_gone(&s)) {
                (st.stop_px, st.stop_confirmed) = (Some(px), true);
            }
            stop_gone(&s)
        }
        Err(e) => gone_error(&e),
    };
    if !gone {
        // The old stop still protects (or the read failed: the minute check decides).
        return if failed == XErr::Unknown { StopOutcome::Unconfirmed } else { StopOutcome::Ok };
    }
    st.stop_algo_id = None;
    (st.stop_px, st.stop_confirmed) = (None, false);
    place_bare(v, st, long, stop, now).await
}

/// Records a placed stop: its id and the trigger the exchange answered with,
/// or the `sent` trigger when the answer carried none.
fn placed_stop(st: &mut LiveState, (id, answered): (i64, Option<f64>), sent: f64, now: u64) {
    st.stop_algo_id = Some(id);
    st.stop_px = Some(answered.unwrap_or(sent));
    st.stop_confirmed = answered.is_some();
    st.stop_checked_ms = now;
}

/// Cancels the symbol's orders once the account reads flat, so no stop is
/// left for a later position there. A failed cancel keeps the known ids as
/// old stops: every pass retries them.
async fn clear_symbol(app: &AppHandle, cred: &crate::vault::model::ExchangeCredential, symbol: &str, st: &mut LiveState) {
    if app.state::<ExchangeManager>().cancel_symbol_orders(cred, symbol).await.is_ok() {
        st.stale_stops.clear();
    } else {
        st.stale_stops.extend(st.stop_algo_id);
    }
    st.stop_algo_id = None;
    (st.stop_px, st.stop_confirmed) = (None, false);
    st.prev_stop = None;
}

/// Keeps the exchange stop in line for the pass and acts on the outcome.
/// Before a position is closed for want of a stop, the account is read
/// again: the bot's own stop may have fired meanwhile. `bot` is None for a
/// halted or removed bot.
#[allow(clippy::too_many_arguments)]
async fn run_stop(
    app: &AppHandle,
    id: &str,
    cred: &crate::vault::model::ExchangeCredential,
    symbol: &str,
    st: &mut LiveState,
    bot: Option<&super::strategy::model::StrategyBot>,
    real: f64,
    stop: Option<f64>,
    price: f64,
    (tick, tol): (f64, f64),
) {
    let exchange = app.state::<ExchangeManager>();
    let smgr = app.state::<StrategyManager>();
    let note = |k: &str| smgr.note(id, symbol, k, None, now_ms());
    let venue = LiveStops { app, bot_id: id, seq: st.seq, exchange: &exchange, cred, symbol };
    let level = stop.or(st.stop_px);
    let mut out = keep_stop(&venue, st, real, stop, price, tick, now_ms()).await;
    if matches!(out, StopOutcome::Fired | StopOutcome::Unprotected) {
        let fired = out == StopOutcome::Fired;
        let mut read = None;
        for attempt in 0..if fired { STOP_TRIES } else { 1 } {
            if attempt > 0 {
                tokio::time::sleep(STOP_RETRY_PAUSE).await;
            }
            read = real_position(&exchange, cred, symbol).await;
            if read.is_some_and(|(q, _, _)| q.abs() < tol) {
                break;
            }
        }
        match read {
            Some((q, e, u)) if q.abs() < tol => {
                (st.last_real_qty, st.last_entry_price, st.last_unrealized) = (q, e, u);
                match bot {
                    Some(b) => position_left(app, id, cred, symbol, st, b, price, tol).await,
                    None => {
                        book_exit(app, id, cred, symbol, st, price, tol).await;
                        st.synced_qty = 0.0;
                        clear_symbol(app, cred, symbol, st).await;
                    }
                }
                return;
            }
            Some((q, _, _)) => {
                st.synced_qty = q;
                if fired {
                    // It fired and a position is still there: that stop is
                    // spent, the position needs another one.
                    st.stop_algo_id = None;
                    (st.stop_px, st.stop_confirmed) = (None, false);
                    out = keep_stop(&venue, st, q, level, price, tick, now_ms()).await;
                    if st.stop_algo_id.is_none() && out == StopOutcome::Ok {
                        out = StopOutcome::Unprotected; // the level is already passed
                    }
                }
            }
            None if fired => {
                // Not known whether anything is still held: the next pass
                // reads the account before it acts.
                note("liveExchangeCheckFailed");
                return;
            }
            None => {}
        }
    }
    match out {
        StopOutcome::Unprotected | StopOutcome::Fired => {
            note("liveProtectiveStopFailed");
            close_unprotected(app, id, cred, symbol, st, price).await;
        }
        StopOutcome::Unconfirmed => note("liveStopUnconfirmed"),
        StopOutcome::Ok => {}
    }
}

/// The real position is gone. The bot's own exchange stop firing is its
/// normal stop exit: the exchange (live price) reaches it before the
/// simulation (closed 1m bars). Anything else (liquidation, a manual close)
/// is not the bot's doing: it stops and the user decides. While the stop's
/// status cannot be read nothing is booked: the next pass asks again.
#[allow(clippy::too_many_arguments)]
async fn position_left(
    app: &AppHandle,
    id: &str,
    cred: &crate::vault::model::ExchangeCredential,
    symbol: &str,
    st: &mut LiveState,
    bot: &super::strategy::model::StrategyBot,
    price: f64,
    tol: f64,
) {
    let exchange = app.state::<ExchangeManager>();
    let smgr = app.state::<StrategyManager>();
    let now = now_ms();
    let note = |k: &str| smgr.note(id, symbol, k, None, now);
    let venue = LiveStops { app, bot_id: id, seq: st.seq, exchange: &exchange, cred, symbol };
    let closer = who_closed(&venue, st).await;
    if closer == Closer::Unread && now.saturating_sub(*st.exit_unread_since.get_or_insert(now)) < EXIT_UNREAD_MS {
        note("liveExchangeCheckFailed");
        return;
    }
    st.exit_unread_since = None;
    let own_stop = matches!(closer, Closer::OwnStop(_));
    let was_running = super::strategy::driver::is_running(bot.state);
    let own_exit_filled = own_stop_filled(own_stop, bot, st.seq);
    // What it really sold or bought at: a stop fills past its trigger in a
    // fast move. The trigger, then today's price, only when it is unreadable.
    let exit_px = match read_exit_price(app, cred, symbol, st, st.synced_qty, tol).await {
        Some(px) => px,
        None => if let Closer::OwnStop(px) = closer { px } else { None }.unwrap_or(price),
    };
    // What the resting stop stood for: a DCA stop loss, a grid stop,
    // or the drawdown stop (which ends the bot, as on paper).
    let own_exit = smgr.live_stop_exit(id).unwrap_or(ExitReason::Sl);
    if st.synced_qty.abs() >= tol {
        record_fill(app, id, st.seq, None, 0, "external", -st.synced_qty, exit_px);
    }
    close_sim(app, &smgr, id, st, if own_stop { own_exit } else { ExitReason::Stop }).await;
    st.synced_qty = 0.0;
    clear_symbol(app, cred, symbol, st).await;
    if own_exit_filled {
        note("liveStopFilled");
        // close_one_locked stops the bot; a stop-loss exit then
        // pauses it, as on paper (`driver::pause_after_stop`, the one
        // decision for paper, backtest and Live): no new cycle until
        // the user resumes it. A close still waiting for a price has
        // no result yet (`force_close` fills it in).
        if was_running {
            if let Some(mut b) = smgr.bot(id) {
                let priced = b.cycles_done > bot.cycles_done;
                let pnl = priced.then(|| b.realized_quote - bot.realized_quote);
                if super::strategy::driver::pause_after_stop(&mut b, own_exit, st.seq, now, Some(exit_px), pnl) {
                    note("pausedAfterStop");
                } else if own_exit == ExitReason::Ddstop {
                    note("ddStop");
                }
                super::strategy::engine::save_bot(app, &b);
                smgr.put_bot(b);
            }
        }
    } else {
        stop_bot(app, id);
        note("liveClosedOnExchange");
    }
}

/// Closes a real position that could not be protected, follows with the
/// simulated cycle, and halts the bot.
async fn close_unprotected(app: &AppHandle, id: &str, cred: &crate::vault::model::ExchangeCredential, symbol: &str, st: &mut LiveState, price: f64) {
    let exchange = app.state::<ExchangeManager>();
    let smgr = app.state::<StrategyManager>();
    let real = st.synced_qty;
    let out = exchange.reduce_market_parts(cred, symbol, real > 0.0, real.abs()).await;
    let price = out.fill.map_or(price, |f| f.avg_price);
    match real_position(&exchange, cred, symbol).await {
        Some((q, _, _)) => {
            if (q - real).abs() > 0.0 {
                record_fill(app, id, st.seq, None, 0, "close", q - real, price);
            }
            st.synced_qty = q;
            st.last_real_qty = q;
            st.unprotected = q != 0.0;
            if q == 0.0 {
                // A stop that landed without an answer must not stay behind.
                clear_symbol(app, cred, symbol, st).await;
            }
        }
        None => st.unprotected = true,
    }
    close_sim(app, &smgr, id, st, ExitReason::Stop).await;
    st.halted = Some("liveUnprotected".into());
    stop_bot(app, id);
    smgr.note(id, symbol, "liveUnprotected", None, now_ms());
}

/// The real position left through the bot's own exchange stop: the stop was
/// ours, and the bot was running, or the simulation had reached the stop
/// first (1m bar) and settle already paused the bot on this cycle. Logged
/// "liveStopFilled", not as an external close.
fn own_stop_filled(own_stop: bool, bot: &super::strategy::model::StrategyBot, seq: u32) -> bool {
    own_stop && (super::strategy::driver::is_running(bot.state) || bot.stop_pause.is_some_and(|p| p.seq == seq))
}

/// Closes the simulated cycle after the real position left. If the close
/// cannot be priced it is retried by the engine (`owe_close`) and
/// `closed_seq` keeps the mirror from buying the position back meanwhile.
async fn close_sim(app: &AppHandle, smgr: &StrategyManager, id: &str, st: &mut LiveState, reason: ExitReason) {
    let Some((seq, _, _)) = smgr.live_target(id) else { return };
    st.closed_seq = Some(seq);
    if super::strategy::engine::close_one_locked(app, smgr, id, reason, false).await.is_err() {
        super::strategy::engine::owe_close(app, smgr, id, reason);
    }
}

/// Caller holds the strategy `op_lock`.
async fn sync_bot(app: &AppHandle, id: &str, cred: &crate::vault::model::ExchangeCredential, reset_at: u64) {
    let smgr = app.state::<StrategyManager>();
    let lmgr = app.state::<StrategyLiveManager>();
    let exchange = app.state::<ExchangeManager>();
    let Some(mut st) = lmgr.get(id) else { return };
    // Every exchange call below (account read, stop, close, cancel, orders)
    // comes after this: a bot held by a vault reset gets none of them.
    if held_by_key_reset(&st, reset_at) {
        hold_for_key_reset(app, &lmgr, &smgr, id);
        return;
    }
    // A bot removed while it still held a real position keeps its last
    // symbol in the state, so the position is still read and closed.
    let bot = smgr.bot(id);
    let Some(symbol) = bot.as_ref().map(|b| b.cfg.symbol.clone()).or_else(|| st.symbol.clone()) else {
        return;
    };
    st.symbol = Some(symbol.clone());
    let now = now_ms();
    let note = |k: &str, d: Option<String>| smgr.note(id, &symbol, k, d, now);

    let Some((real, entry, unreal)) = real_position(&exchange, cred, &symbol).await else {
        note("liveExchangeCheckFailed", None);
        st.blind_since.get_or_insert(now_ms());
        lmgr.put(id, st);
        save(app);
        return;
    };
    st.prev_sync_ms = st.last_sync_ms;
    (st.last_real_qty, st.last_entry_price, st.last_unrealized, st.last_sync_ms) = (real, entry, unreal, now);
    let Ok(rules) = exchange.symbol_rules(cred, &symbol).await else {
        note("liveExchangeCheckFailed", None);
        st.blind_since.get_or_insert(now_ms());
        lmgr.put(id, st);
        save(app);
        return;
    };
    let tol = rules.lot.step.max(1e-12) / 2.0;
    // MIN_NOTIONAL with the drift margin: what every opening order must reach.
    let min_notional = rules.min_notional_with_margin();
    let price = smgr.feed(MarketKind::Futures, &symbol).map(|f| f.last_close).filter(|p| *p > 0.0);
    let Some(price) = exchange.status(&cred.exchange_id, &symbol).await.futures_price.or(price) else {
        note("priceUnavailable", None);
        st.blind_since.get_or_insert(now_ms());
        lmgr.put(id, st);
        save(app);
        return;
    };

    // 0. An order whose outcome was never read (a failed read after it, or
    //    the app stopped in between): the exchange holds the answer. Only
    //    this module trades the symbol, so its position is adopted, unless
    //    the position left meanwhile: then step 1 takes it as an exit.
    if st.pending_check && !settle_pending(app, id, cred, &symbol, &mut st, price, tol, now).await {
        note("liveExchangeCheckFailed", None);
        st.blind_since.get_or_insert(now_ms());
        lmgr.put(id, st);
        save(app);
        return;
    }
    let real = st.last_real_qty;
    if !st.enabled {
        finish_off(app, id, cred, &symbol, &mut st, real, price, (rules.tick, tol)).await;
        lmgr.put(id, st);
        save(app);
        return;
    }
    let target = smgr.live_target(id);
    if st.closed_seq.is_some() && target.map(|t| t.0) != st.closed_seq {
        st.closed_seq = None;
    }

    // Real money on a venue whose order path never passed a test-network
    // dry run (a state switched on before that gate existed): no new
    // exposure from here. It halts like any other refusal below.
    if st.enabled && st.halted.is_none() && !crate::exchange::live_venue_allowed(st.venue()) {
        st.halted = Some(crate::exchange::VENUE_NOT_DRY_RUN.into());
        stop_bot(app, id);
        note(crate::exchange::VENUE_NOT_DRY_RUN, Some(st.venue().to_string()));
    }

    // Halted (or the bot was removed): no new exposure. The position is
    // still read and kept under a stop; once the user has closed it on
    // Binance the bot can go back to paper.
    if st.halted.is_some() || bot.is_none() {
        if real.abs() < tol && st.synced_qty.abs() >= tol {
            book_exit(app, id, cred, &symbol, &st, price, tol).await;
        }
        st.synced_qty = real;
        // A position left without a stop after a failed close: close it now.
        if st.unprotected {
            if real.abs() < tol {
                st.unprotected = false;
                clear_symbol(app, cred, &symbol, &mut st).await;
            } else {
                let _ = exchange.reduce_market_all(cred, &symbol, real > 0.0, real.abs()).await;
                if let Some((q, _, _)) = real_position(&exchange, cred, &symbol).await {
                    if q.abs() < tol {
                        record_fill(app, id, st.seq, None, 0, "close", -real, price);
                        st.unprotected = false;
                        clear_symbol(app, cred, &symbol, &mut st).await;
                    }
                    st.synced_qty = q;
                    st.last_real_qty = q;
                }
                note("liveUnprotected", None);
            }
            lmgr.put(id, st);
            save(app);
            return;
        }
        let stop = target.and_then(|t| t.2);
        if real.abs() < tol || stop.is_some() || st.stop_algo_id.is_some() || st.stop_sent.is_some() {
            let qty = if real.abs() < tol { 0.0 } else { real };
            run_stop(app, id, cred, &symbol, &mut st, None, qty, stop, price, (rules.tick, tol)).await;
        }
        if bot.is_none() && st.synced_qty.abs() >= tol {
            // Removed bot: nothing will manage this position. Close it.
            let _ = exchange.reduce_market_all(cred, &symbol, real > 0.0, real.abs()).await;
            if let Some((q, _, _)) = real_position(&exchange, cred, &symbol).await {
                if q.abs() < tol {
                    st.prev_sync_ms = now;
                    book_exit(app, id, cred, &symbol, &st, price, tol).await;
                }
                st.synced_qty = q;
                st.last_real_qty = q;
            }
        }
        if bot.is_none() && st.synced_qty.abs() < tol && st.stop_algo_id.is_none() {
            st.enabled = false;
        }
        lmgr.put(id, st);
        save(app);
        return;
    }
    let bot = bot.expect("checked above");

    // 1. The exchange must hold what was sent. Anything else was done by
    //    someone else: never trade over it.
    if (real - st.synced_qty).abs() > tol {
        if real.abs() < tol {
            position_left(app, id, cred, &symbol, &mut st, &bot, price, tol).await;
        } else {
            st.halted = Some("liveMismatch".into());
            stop_bot(app, id);
            note("liveMismatch", Some(format!("{real} / {}", st.synced_qty)));
            note_open_position(&note, real, tol, &symbol);
        }
        lmgr.put(id, st);
        save(app);
        return;
    }

    // 2. Move the real position to the simulated one.
    let (seq, mut desired, stop) = match target {
        Some((seq, q, s)) => (seq, q, s),
        None => (st.seq, 0.0, None),
    };
    if st.closed_seq == Some(seq) {
        // The exchange closed this cycle; its simulated close is still owed.
        desired = 0.0;
    }
    // Pilot / full size: the real position is the simulated one times the
    // cycle's ratio (fixed when the cycle started below).
    let factor = if st.cycle_factor > 0.0 { st.cycle_factor } else { 1.0 };
    // The smallest order this mirror sends at today's price: step, minQty
    // and MIN_NOTIONAL with the drift margin.
    let live_min = rules.live_min_order_usdt(price).unwrap_or(min_notional);
    if seq != st.seq {
        if st.synced_qty.abs() < tol && !st.pending_check {
            // A finished real cycle counts toward the pilot; the new one gets
            // its size ratio now and keeps it to the end (changing it mid-cycle
            // would buy or sell the difference at an unrelated price).
            // `cycle_factor` is 0 until the first cycle after the Live switch:
            // `order_n` may still count orders of an earlier Live period.
            if finished_pilot_cycle(&st) {
                st.pilot_cycles_left -= 1;
            }
            st.cycle_factor = if st.pilot_cycles_left > 0 {
                let smallest = super::strategy::validate::smallest_order_notional(&bot.cfg);
                pilot_factor(bot.cfg.budget, f64::from(bot.cfg.leverage), smallest, live_min)
            } else {
                1.0
            };
            (st.seq, st.order_n) = (seq, 0);
        } else {
            // The simulation closed one cycle and opened the next on the same
            // bar: close the old real position first, open the new one on the
            // next pass, so each cycle's real fills stand on their own.
            desired = 0.0;
        }
    }
    let mut factor = if seq == st.seq && st.cycle_factor > 0.0 { st.cycle_factor } else { factor };
    let mut step = plan_step(st.synced_qty, desired * factor, rules.lot, price, min_notional);
    let first_order = st.synced_qty.abs() < tol && desired.abs() >= tol;
    if step == Step::Wait && first_order && seq == st.seq && factor < 1.0 {
        // The pilot's ratio rounded the cycle's first order under the
        // minimum: run this cycle at the smallest valid size instead.
        factor = first_order_factor(desired, price, live_min).max(factor);
        st.cycle_factor = factor;
        step = plan_step(st.synced_qty, desired * factor, rules.lot, price, min_notional);
    }
    // A stop command waiting for this pass counts already.
    let running = super::strategy::driver::is_running(bot.state) && !smgr.stop_requested(id);
    let opens_ok = opens_allowed(running, st.reduce_only_seq, seq);
    let backoff = st.min_reject_ms.is_some_and(|t| now.saturating_sub(t) < MIN_REJECT_BACKOFF_MS);
    let (step, withheld_stopped) = filter_step(step, first_order, opens_ok, backoff);
    // An opening order is still without an answer, this bot's or another
    // bot's on this symbol (one-way mode nets them): nothing more is opened
    // until it is found or ruled out. Closes and reductions go out.
    let unsettled = |app| super::engine::inflight::records_on(app, st.venue()).iter().any(|e| e.symbol == symbol);
    let step = if matches!(step, Step::Open { .. } | Step::Wait) && (st.pending_check || unsettled(app)) {
        note("liveOrderUnconfirmed", None);
        Step::Withheld
    } else {
        step
    };
    if withheld_stopped && st.reduce_only_seq != Some(seq) {
        st.reduce_only_seq = Some(seq);
        note("liveStoppedNoOpens", None);
    }
    // The PC slept or the bars stalled: the simulation has just walked the
    // missed bars in one go.
    let active = running || smgr.cycle_last_close_ms(id).is_some();
    let bar_ms = smgr.feed(MarketKind::Futures, &symbol).map_or(0, |f| f.last_close_ms);
    let (gap, seen) = walk_gap(st.seen_bar_ms, bar_ms, active, now);
    st.seen_bar_ms = seen;
    if let Some(since) = gap {
        st.blind_since = Some(st.blind_since.map_or(since, |b| b.min(since)));
    }
    // While the mirror could not act, the simulation kept trading. Sending
    // the whole difference now would buy or sell at today's price, not at
    // the levels the simulation used: stop instead, the user decides.
    match blind_guard(st.blind_since, now, &step) {
        BlindGuard::Halt => {
            st.halted = Some("liveMissedOrders".into());
            stop_bot(app, id);
            note("liveMissedOrders", None);
            note_open_position(&note, st.synced_qty, tol, &symbol);
            lmgr.put(id, st);
            save(app);
            return;
        }
        BlindGuard::Act { clear_blind } => {
            // An opening withheld from a stopped bot is never sent (its
            // cycle stays reduce-only to the end), so nothing missed can be
            // caught up at today's price any more: the spell is over too.
            if clear_blind || withheld_stopped {
                st.blind_since = None;
            }
        }
    }
    let mut sent = false;
    let mut failed = false;
    let mut min_rejected = false;
    // The signed quantity the answers confirmed, and whether one was lost.
    let mut filled = 0.0;
    let mut unknown = false;
    let closing = matches!(step, Step::Flatten { .. });
    if matches!(step, Step::Open { .. } | Step::Reduce { .. } | Step::Flatten { .. }) {
        (st.pending_close, st.pending_ms) = (closing, now_ms());
    }
    match step {
        Step::Nothing | Step::Withheld => {}
        Step::Wait if st.synced_qty.abs() < tol && desired.abs() >= tol => {
            // The cycle's first order is under Binance's minimum (losses
            // shrank it): the simulated position could never be real.
            close_sim(app, &smgr, id, &mut st, ExitReason::Manual).await;
            stop_bot(app, id);
            note("liveQtyBelowMinimum", None);
        }
        Step::Wait => note("livePartialBelowMinimum", None),
        Step::Open { long, qty } => {
            if st.prepared_seq != st.seq {
                match exchange.hedge_mode(cred, &symbol).await {
                    Ok(false) => {}
                    Ok(true) => {
                        st.halted = Some("liveHedgeMode".into());
                        stop_bot(app, id);
                        note("liveHedgeMode", None);
                        lmgr.put(id, st);
                        save(app);
                        return;
                    }
                    Err(_) => {
                        note("liveExchangeCheckFailed", None);
                        st.blind_since.get_or_insert(now);
                        lmgr.put(id, st);
                        save(app);
                        return;
                    }
                }
                // A stop of this bot whose cancel failed is not the user's
                // order: cancel it first, and wait a pass if it stays.
                if st.synced_qty.abs() < tol && holds_own_stop(&st) {
                    let venue = LiveStops { app, bot_id: id, seq: st.seq, exchange: &exchange, cred, symbol: &symbol };
                    let _ = keep_stop(&venue, &mut st, 0.0, None, price, rules.tick, now_ms()).await;
                    if holds_own_stop(&st) {
                        note("liveExchangeCheckFailed", None);
                        st.blind_since.get_or_insert(now);
                        lmgr.put(id, st);
                        save(app);
                        return;
                    }
                }
                // A leftover order on the flat symbol (an old stop, the
                // user's own limit) would act on the position about to open.
                match exchange.open_order_count(cred, &symbol).await {
                    Ok(0) => {}
                    Ok(_) => {
                        st.halted = Some("liveSymbolHasOrders".into());
                        stop_bot(app, id);
                        note("liveSymbolHasOrders", None);
                        lmgr.put(id, st);
                        save(app);
                        return;
                    }
                    Err(_) => {
                        note("liveExchangeCheckFailed", None);
                        st.blind_since.get_or_insert(now);
                        lmgr.put(id, st);
                        save(app);
                        return;
                    }
                }
                let lev = bot.cfg.leverage.max(1);
                let setup = match exchange.set_isolated(cred, &symbol).await {
                    Ok(()) => exchange.set_leverage(cred, &symbol, lev).await,
                    Err(e) => Err(e),
                };
                // An account setting only the user can change (Bybit margin
                // mode, Gate left on cross): stop now and name it; a retry
                // cannot fix it.
                if let Some(key) = setup.as_ref().err().and_then(account_setup_key) {
                    st.halted = Some(key.into());
                    stop_bot(app, id);
                    note(key, None);
                    lmgr.put(id, st);
                    save(app);
                    return;
                }
                if setup.is_err() {
                    note("liveLeverageRejected", None);
                    st.fail_count += 1;
                    if st.fail_count >= MAX_ORDER_FAILURES {
                        st.halted = Some("liveLeverageRejected".into());
                        stop_bot(app, id);
                    }
                    lmgr.put(id, st);
                    save(app);
                    return;
                }
                st.prepared_seq = st.seq;
            }
            // The setup above can take seconds: a stop pressed meanwhile
            // still keeps the first order back.
            if smgr.stop_requested(id) {
                st.reduce_only_seq = Some(seq);
                note("liveStoppedNoOpens", None);
                lmgr.put(id, st);
                save(app);
                return;
            }
            // A new real exposure starts with this order: its time decides
            // whether a later vault reset holds the bot.
            if st.synced_qty.abs() < tol {
                st.exposure_since_ms = Some(now_ms());
            }
            // Split at MARKET_LOT_SIZE, like the closes.
            let parts = close_parts(qty, rules.market_max_qty, rules.lot);
            for part in parts {
                if smgr.stop_requested(id) {
                    st.reduce_only_seq = Some(seq);
                    note("liveStoppedNoOpens", None);
                    break;
                }
                st.order_n += 1;
                st.pending_check = true;
                let cid = client_id(id, st.seq, st.order_n);
                st.open_sent = Some(OpenSent { client_id: cid.clone(), sent_ms: now_ms(), long });
                lmgr.put(id, st.clone());
                save(app); // the intent survives a crash: the next pass adopts
                sent = true;
                let answer = exchange.open_market(cred, &symbol, long, part, &cid).await;
                if answer != Err(XErr::Unknown) {
                    st.open_sent = None;
                }
                match answer {
                    Ok(fill) => {
                        filled += if long { fill.executed_qty } else { -fill.executed_qty };
                        st.min_reject_ms = None;
                        // The order the note waited on went out: the wait is over.
                        smgr.retract_note(id, &["livePartialBelowMinimum", "liveOpenBelowMinimum"]);
                        record_fill(app, id, st.seq, Some(&cid), fill.order_id, "open", if long { fill.executed_qty } else { -fill.executed_qty }, fill.avg_price);
                    }
                    Err(e) if is_min_size_rejection(&e) => {
                        // Under Binance's minimum after all (its price, or
                        // filters newer than the cache, which this refusal
                        // dropped): wait like Step::Wait, not a failure.
                        note("liveOpenBelowMinimum", Some(format!("{e:?}")));
                        st.min_reject_ms = Some(now_ms());
                        min_rejected = true;
                        break;
                    }
                    // Sent and unanswered: the next pass looks it up before
                    // any new order (`settle_pending`).
                    Err(XErr::Unknown) => {
                        note("liveOrderUnconfirmed", None);
                        unknown = true;
                        failed = true;
                        break;
                    }
                    Err(e) => {
                        note("liveOrderFailed", Some(format!("{e:?}")));
                        failed = true;
                        break;
                    }
                }
            }
        }
        Step::Reduce { long, qty } => {
            st.pending_check = true;
            lmgr.put(id, st.clone());
            save(app);
            sent = true;
            let out = exchange.reduce_market_parts(cred, &symbol, long, qty).await;
            if let Some(fill) = out.fill {
                filled = if long { -fill.executed_qty } else { fill.executed_qty };
                record_fill(app, id, st.seq, None, fill.order_id, "reduce", filled, fill.avg_price);
            }
            if let Some(e) = out.err {
                note("livePartialFailed", Some(format!("{e:?}")));
                failed = true;
                unknown = e == XErr::Unknown;
            }
        }
        Step::Flatten { long, qty } => {
            st.pending_check = true;
            lmgr.put(id, st.clone());
            save(app);
            sent = true;
            let out = exchange.reduce_market_parts(cred, &symbol, long, qty).await;
            if let Some(fill) = out.fill {
                filled = if long { -fill.executed_qty } else { fill.executed_qty };
                record_fill(app, id, st.seq, None, fill.order_id, "close", filled, fill.avg_price);
            }
            if let Some(e) = out.err {
                note("liveCloseFailed", Some(format!("{e:?}")));
                failed = true;
                unknown = e == XErr::Unknown;
            }
        }
    }
    let mut halted_now = false;
    if failed {
        st.fail_count += 1;
        if st.fail_count >= MAX_ORDER_FAILURES && matches!(step, Step::Open { .. }) {
            // Rejected again and again (margin, size): stop rather than fill
            // the whole gap later at an unrelated price. Closes keep retrying.
            st.halted = Some("liveOrderFailed".into());
            stop_bot(app, id);
            halted_now = true;
        }
    } else if sent && !min_rejected {
        st.fail_count = 0;
    }
    // What the exchange now holds is what was sent: read, never assumed. A
    // failed read or a lost answer leaves `pending_check` set; the next pass
    // settles it, and the stop below uses the best known quantity meanwhile.
    if sent {
        let held = st.synced_qty + filled;
        if let Some((q, e, u)) = real_position(&exchange, cred, &symbol).await {
            (st.last_real_qty, st.last_entry_price, st.last_unrealized) = (q, e, u);
            if left_while_pending(held, closing, q, tol, &OpenFate::NoOrder) {
                // Gone while the order was out: the next pass reads it again
                // and takes it as an exit. A zero is never adopted here.
                st.synced_qty = held;
                lmgr.put(id, st);
                save(app);
                return;
            }
            // The account can answer from before a fill it has confirmed: a
            // read that disagrees is not taken as final, the next pass reads
            // again and adopts that (`settle_pending`).
            let disagrees = !unknown && (q - held).abs() > tol;
            st.synced_qty = if disagrees { held } else { q };
            st.pending_check = unknown || disagrees;
        } else {
            note("liveExchangeCheckFailed", None);
            st.synced_qty = held;
        }
    }

    if halted_now {
        // Halted with a real position: say so in plain words. It stays
        // under its exchange stop; the user closes it.
        note_open_position(&note, st.synced_qty, tol, &symbol);
    }

    // 3. The exchange stop follows the cycle's protective level.
    let real_now = if st.synced_qty.abs() < tol { 0.0 } else { st.synced_qty };
    run_stop(app, id, cred, &symbol, &mut st, Some(&bot), real_now, stop, price, (rules.tick, tol)).await;
    lmgr.put(id, st);
    save(app);
}

/// A bot that is not Live but left something behind (older versions could
/// switch it off too early). Its paper cycles are never mirrored: nothing
/// is opened here. Its stops go once its position is gone; a position it still
/// holds stays under its stop and is the user's to close.
#[allow(clippy::too_many_arguments)]
async fn finish_off(
    app: &AppHandle,
    id: &str,
    cred: &crate::vault::model::ExchangeCredential,
    symbol: &str,
    st: &mut LiveState,
    real: f64,
    price: f64,
    (tick, tol): (f64, f64),
) {
    if holds_leftover(st, real, tol) {
        st.synced_qty = real;
        app.state::<StrategyManager>().note(id, symbol, "liveMismatch", None, now_ms());
        run_stop(app, id, cred, symbol, st, None, real, None, price, (tick, tol)).await;
        return;
    }
    // Flat, or a position that is not this bot's: only its own ids go.
    (st.synced_qty, st.last_real_qty, st.unprotected) = (0.0, 0.0, false);
    run_stop(app, id, cred, symbol, st, None, 0.0, None, price, (tick, tol)).await;
}

/// Pure: whether the position on the symbol of a switched-off bot is one it
/// left behind, rather than one the user opened.
fn holds_leftover(st: &LiveState, real: f64, tol: f64) -> bool {
    real.abs() >= tol && (st.synced_qty.abs() >= tol || st.unprotected || st.pending_check)
}

/// After a halt: when a real position is still open, a note that says so
/// (quantity and symbol), so the user knows it is theirs to close.
fn note_open_position(note: &impl Fn(&str, Option<String>), qty: f64, tol: f64, symbol: &str) {
    if qty.abs() >= tol {
        note("liveHaltedPositionOpen", Some(format!("{} {symbol}", qty.abs())));
    }
}

/// When a restored Live bot counts as blind from (pure): while the app was
/// closed the mirror could not act, but the simulation replays those bars on
/// the first pass. The downtime is past the grace already, so a pass that
/// would trade halts instead of sending missed orders at today's price.
pub fn restored_blind_since(last_sync_ms: u64, now_ms: u64) -> u64 {
    last_sync_ms.min(now_ms.saturating_sub(BLIND_GRACE_MS + 1))
}

/// Why a live bot may not start new cycles now, or None. Pure: a Live bot
/// needs its typed LIVE this session (`armed`); a halted mirror would leave
/// the cycles unmirrored; a venue without a passed dry run never gets real
/// orders; with the vault locked the first orders would be missed (and halt
/// the bot two minutes later).
pub fn start_refusal_of(st: &LiveState, armed: bool, venue_allowed: bool, key_unlocked: bool) -> Option<&'static str> {
    if !st.enabled {
        return None;
    }
    if st.halted.is_some() {
        return Some("liveHaltedStart");
    }
    if !venue_allowed {
        return Some(crate::exchange::VENUE_NOT_DRY_RUN);
    }
    if !key_unlocked {
        return Some("liveVaultLocked");
    }
    if !armed {
        return Some("liveArmRequired");
    }
    None
}

pub fn start_refusal(app: &AppHandle, id: &str) -> Option<&'static str> {
    let lmgr = app.state::<StrategyLiveManager>();
    let st = lmgr.get(id)?;
    start_refusal_of(
        &st,
        lmgr.is_armed(id),
        crate::exchange::live_venue_allowed(st.venue()),
        app.state::<VaultManager>().credential(st.venue()).is_some(),
    )
}

/// Whether the bot's settings are locked: real money is on, or a real
/// position is still held. Edits and archiving wait for paper.
/// Bots the stored real-money state still ties to the exchange (switched on,
/// or holding a real quantity): read from disk before `restore` has run, so
/// the strategy restore can keep exactly these bots stopped. An entry that
/// no longer parses counts as tied. None: the stored state cannot be read at
/// all, so no bot can be told apart and none may resume.
pub fn stored_live_ids(app: &AppHandle) -> Option<std::collections::HashSet<String>> {
    live_ids(&read_stored(app).0)
}

fn live_ids(stored: &StoredLive) -> Option<std::collections::HashSet<String>> {
    if stored.whole_unreadable {
        return None;
    }
    let tied = stored
        .states
        .iter()
        .filter(|(_, s)| needs_mirror(s))
        .map(|(id, _)| id.clone());
    Some(tied.chain(stored.unreadable.iter().cloned()).collect())
}

pub fn locks_bot(app: &AppHandle, id: &str) -> bool {
    app.state::<StrategyLiveManager>()
        .get(id)
        .is_some_and(|s| needs_mirror(&s))
}

// ---------------------------------------------------------------- report

/// One real fill as recorded by the mirror.
#[derive(Clone, Debug, PartialEq)]
pub struct RealFill {
    pub seq: u32,
    pub ts: u64,
    pub kind: String,
    pub signed_qty: f64,
    pub price: f64,
}

/// One simulated fill (strategy_fills, kind "fill").
#[derive(Clone, Debug, PartialEq)]
pub struct SimFill {
    pub seq: u32,
    pub ts: u64,
    pub signed_qty: f64,
    pub price: f64,
}

/// A real fill against the simulated fills it mirrored.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiffRow {
    pub seq: u32,
    pub ts: u64,
    pub kind: String,
    /// "buy" | "sell"
    pub side: &'static str,
    pub real_qty: f64,
    pub real_price: f64,
    /// Volume-weighted simulated price; None when the exchange made the fill
    /// (its own stop) or no simulated fill matched.
    pub sim_price: Option<f64>,
    /// Positive = worse than the simulation (paid more, received less).
    pub slippage_bps: Option<f64>,
    pub slippage_usdt: Option<f64>,
    /// Seconds from the last matched simulated fill to the real one.
    pub delay_s: Option<f64>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DiffSummary {
    pub matched: u32,
    pub unmatched: u32,
    /// Notional-weighted mean slippage of the matched fills.
    pub avg_slippage_bps: Option<f64>,
    pub slippage_usdt: f64,
    pub avg_delay_s: Option<f64>,
    /// 0.05% taker estimate over every real fill.
    pub fees_est_usdt: f64,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiffReport {
    pub rows: Vec<DiffRow>,
    pub summary: DiffSummary,
}

/// Pure: each real fill against the simulated fills of the same cycle and
/// side made since the previous real fill of that cycle (one market order
/// can mirror several simulated fills: a grid crossing two levels in a bar).
pub fn diff_report(real: &[RealFill], sim: &[SimFill]) -> DiffReport {
    let mut real: Vec<RealFill> = real.to_vec();
    real.sort_by_key(|r| (r.seq, r.ts));
    let mut used = vec![false; sim.len()];
    let mut rows = Vec::with_capacity(real.len());
    let mut summary = DiffSummary::default();
    let (mut w_bps, mut w_notional, mut delay_sum) = (0.0, 0.0, 0.0);
    for r in &real {
        let sign = if r.signed_qty >= 0.0 { 1.0 } else { -1.0 };
        let notional = (r.signed_qty * r.price).abs();
        summary.fees_est_usdt += notional * 0.0005;
        let (mut q, mut v, mut last_ts) = (0.0, 0.0, 0u64);
        if r.kind != "external" {
            for (i, s) in sim.iter().enumerate() {
                if used[i] || s.seq != r.seq || s.ts > r.ts || (s.signed_qty >= 0.0) != (sign > 0.0) {
                    continue;
                }
                used[i] = true;
                q += s.signed_qty.abs();
                v += s.signed_qty.abs() * s.price;
                last_ts = last_ts.max(s.ts);
            }
        }
        let sim_price = (q > 0.0).then(|| v / q);
        let slippage_bps = sim_price.map(|p| sign * (r.price - p) / p * 10_000.0);
        let slippage_usdt = sim_price.map(|p| sign * (r.price - p) * r.signed_qty.abs());
        let delay_s = sim_price.map(|_| r.ts.saturating_sub(last_ts) as f64 / 1000.0);
        match (slippage_bps, slippage_usdt, delay_s) {
            (Some(b), Some(u), Some(d)) => {
                summary.matched += 1;
                w_bps += b * notional;
                w_notional += notional;
                summary.slippage_usdt += u;
                delay_sum += d;
            }
            _ => summary.unmatched += 1,
        }
        rows.push(DiffRow {
            seq: r.seq,
            ts: r.ts,
            kind: r.kind.clone(),
            side: if sign > 0.0 { "buy" } else { "sell" },
            real_qty: r.signed_qty.abs(),
            real_price: r.price,
            sim_price,
            slippage_bps,
            slippage_usdt,
            delay_s,
        });
    }
    summary.avg_slippage_bps = (w_notional > 0.0).then(|| w_bps / w_notional);
    summary.avg_delay_s = (summary.matched > 0).then(|| delay_sum / f64::from(summary.matched));
    rows.reverse(); // newest first
    DiffReport { rows, summary }
}

/// Real against simulated fills of one live DCA / Grid bot.
#[tauri::command]
pub fn strategy_live_report(app: AppHandle, id: String) -> Result<DiffReport, String> {
    let d = dir(&app).ok_or_else(|| "storeReadFailed".to_string())?;
    let (real, sim) = app.state::<StoreManager>().strategy(&d, |c| {
        ensure_table(c)?;
        let mut st = c
            .prepare("SELECT seq, ts, kind, signed_qty, price FROM strategy_live_fills WHERE bot_id = ?1 ORDER BY id DESC LIMIT 500")
            .map_err(|e| e.to_string())?;
        let real: Vec<RealFill> = st
            .query_map([&id], |r| {
                Ok(RealFill { seq: r.get(0)?, ts: r.get::<_, i64>(1)? as u64, kind: r.get(2)?, signed_qty: r.get(3)?, price: r.get(4)? })
            })
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        let first_seq = real.iter().map(|r| r.seq).min().unwrap_or(0);
        let mut st = c
            .prepare("SELECT seq, ts, qty, price FROM strategy_fills WHERE bot_id = ?1 AND kind = 'fill' AND seq >= ?2 ORDER BY ts")
            .map_err(|e| e.to_string())?;
        let sim: Vec<SimFill> = st
            .query_map(rusqlite::params![&id, first_seq], |r| {
                Ok(SimFill { seq: r.get(0)?, ts: r.get::<_, i64>(1)? as u64, signed_qty: r.get(2)?, price: r.get(3)? })
            })
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        Ok((real, sim))
    })?;
    Ok(diff_report(&real, &sim))
}

/// Every live bot's real-money view.
pub fn views(app: &AppHandle) -> Vec<LiveView> {
    let lmgr = app.state::<StrategyLiveManager>();
    let smgr = app.state::<StrategyManager>();
    let states = lmgr.snapshot();
    states
        .into_iter()
        .map(|(id, s)| {
            let (sums, cycles) = fill_summary(app, &id);
            let (pilot_cycles_left, cycle_factor) = pilot_display(&s, smgr.live_target(&id).map(|t| t.0));
            let armed = s.enabled && lmgr.is_armed(&id);
            let venue = s.venue().to_string();
            let label = dir(app)
                .and_then(|d| app.state::<StoreManager>().strategy(&d, |c| crate::store::strategy::bot_label(c, &id)).ok())
                .flatten();
            LiveView {
                label,
                bot_id: id,
                enabled: s.enabled,
                halted: s.halted,
                real_qty: s.last_real_qty,
                entry_price: s.last_entry_price,
                unrealized_usdt: s.last_unrealized,
                stop_price: s.stop_px,
                stop_confirmed: s.stop_confirmed && s.stop_px.is_some(),
                stop_algo_id: s.stop_algo_id,
                stale_stops: s.stale_stops.clone(),
                symbol: s.symbol.clone(),
                last_sync_ms: s.last_sync_ms,
                realized_gross_usdt: sums.gross,
                fees_est_usdt: sums.fees,
                fees_real: sums.fees_real,
                funding_usdt: sums.funding,
                fills: sums.fills,
                cycles,
                pilot_cycles_left,
                cycle_factor,
                venue,
                armed,
            }
        })
        .collect()
}

#[tauri::command]
pub fn strategy_live_status(app: AppHandle) -> Result<Vec<LiveView>, String> {
    Ok(views(&app))
}

/// Ends the pilot: from the next cycle the bot mirrors at full size. The
/// running cycle keeps its ratio (changing it mid-cycle would trade the
/// difference at an unrelated price).
#[tauri::command]
pub async fn strategy_end_pilot(app: AppHandle, id: String) -> Result<Vec<LiveView>, String> {
    // A mirror pass works on its own copy of the state: never beside it.
    let smgr = app.state::<StrategyManager>();
    let _guard = smgr.op_lock.lock().await;
    let lmgr = app.state::<StrategyLiveManager>();
    let mut st = lmgr.get(&id).ok_or_else(|| "botUnknown".to_string())?;
    st.pilot_cycles_left = 0;
    lmgr.put(&id, st);
    save(&app);
    Ok(views(&app))
}

/// Why one DCA / Grid bot may not switch to real money on `venue`, or None.
/// Pure (build switch and sandbox passed in); the key, cycle, symbol and
/// exchange checks follow in the command. Decisions come from Binance
/// futures prices; orders go only to a venue whose order path passed its
/// test-network dry run (`exchange::DRY_RUN_PASSED`), or to any order venue
/// while the app runs against the test networks for that dry run.
pub fn enable_refusal(live_build: bool, cfg: &StrategyConfig, venue: &str, confirmation: &str, sandbox: bool) -> Option<String> {
    if !live_build {
        return Some("liveBuildDisabled".into());
    }
    if cfg.exchange_id != "binance" || cfg.market != MarketKind::Futures || !crate::exchange::has_order_path_in(venue, sandbox) {
        return Some("liveFuturesBinanceOnly".into());
    }
    if let Err(code) = crate::exchange::live_venue_check_in(venue, sandbox) {
        return Some(code);
    }
    if confirmation.trim() != LIVE_WORD {
        return Some(format!("liveConfirmRequired|{LIVE_WORD}"));
    }
    None
}

/// The money the typed LIVE would put at risk for `config` on `venue`.
#[tauri::command]
pub fn strategy_live_terms(config: StrategyConfig, venue: Option<String>) -> Result<super::live_terms::LiveTerms, String> {
    let venue = venue.filter(|v| !v.is_empty()).unwrap_or_else(default_venue);
    Ok(super::live_terms::strategy_terms(&config, &venue))
}

/// Every check a bot must pass before its first real cycle, shared by a new
/// Live bot and "Go live" on a Paper bot (`id` = the bot, or the id the new
/// bot will get). Needs `op_lock` held.
async fn go_live_checks(
    app: &AppHandle,
    id: &str,
    cfg: &StrategyConfig,
    venue: &str,
    confirmation: &str,
    at_risk_usdt: Option<f64>,
) -> Result<(), String> {
    let smgr = app.state::<StrategyManager>();
    let lmgr = app.state::<StrategyLiveManager>();
    if let Some(code) = super::account_gate::live_refusal(app) {
        return Err(code.into());
    }
    let sandbox = crate::exchange::venue::ccxt::sandbox_from_env();
    if let Some(refusal) = enable_refusal(LIVE_TRADING_ENABLED, cfg, venue, confirmation, sandbox) {
        return Err(refusal);
    }
    if let Some(code) = crate::app::data_health::trading_blocked(app) {
        return Err(code);
    }
    match app.state::<VaultManager>().credential(venue).map(|c| c.permission) {
        Some(crate::vault::model::CredentialPermission::TradeOnly) => {}
        Some(_) => return Err("liveNeedsVerifiedKey".into()),
        None => return Err("liveNeedsTradeKey".into()),
    }
    // OKX: the key's region and the isolated go/no-go (venue::okx).
    if let Some(code) = app.state::<VaultManager>().credential(venue).and_then(|c| app.state::<crate::exchange::ExchangeManager>().okx_live_refusal(&c)) {
        return Err(code);
    }
    // The account's own settings, read (never switched): Bybit margin mode.
    if let Some(cred) = app.state::<VaultManager>().credential(venue) {
        if let Some(code) = app.state::<crate::exchange::ExchangeManager>().account_check_code(&cred).await {
            return Err(code);
        }
    }
    super::live_terms::confirmed(&super::live_terms::strategy_terms(cfg, venue), at_risk_usdt)?;
    // A paper cycle already running would be mirrored mid-way at today's
    // price; start real money on a fresh cycle.
    if smgr.has_open_cycle(id) {
        return Err("liveNeedsIdleBot".into());
    }
    if !has_protective_level(cfg) {
        return Err("liveNeedsStop".into());
    }
    // The mirror sends every change as a market order: the take profit and
    // the grid step must clear taker fees plus slippage, not the maker fees
    // paper fills with (owner sign-off, 7-8 Dec 2026).
    if let Some(refusal) = super::strategy::validate::live_cost_refusal(cfg) {
        return Err(refusal);
    }
    // One real position per symbol (one-way mode nets them).
    let busy_strategy = lmgr
        .enabled_ids()
        .into_iter()
        .filter(|other| other != id)
        .any(|other| smgr.bot(&other).is_some_and(|b| b.cfg.symbol == cfg.symbol));
    let busy_signal = app
        .state::<BotManager>()
        .positions_snapshot()
        .iter()
        .any(|p| p.live && p.symbol == cfg.symbol);
    if busy_strategy || busy_signal {
        return Err("liveSymbolBusy".into());
    }
    // The smallest order must clear the venue's minimum for this symbol.
    let exchange = app.state::<ExchangeManager>();
    let cred = app.state::<VaultManager>().credential(venue).ok_or_else(|| "liveNeedsTradeKey".to_string())?;
    let rules = exchange.symbol_rules(&cred, &cfg.symbol).await.map_err(|_| "liveExchangeCheckFailed".to_string())?;
    if !rules.trading {
        return Err("liveSymbolNotTrading".into());
    }
    // The smallest accepted order at today's price (lot step, minQty and
    // MIN_NOTIONAL with the drift margin), not MIN_NOTIONAL alone.
    let price = exchange
        .status(&cred.exchange_id, &cfg.symbol)
        .await
        .futures_price
        .or_else(|| smgr.feed(MarketKind::Futures, &cfg.symbol).map(|f| f.last_close))
        .filter(|p| *p > 0.0)
        .ok_or_else(|| "priceUnavailable".to_string())?;
    let min_order = rules.live_min_order_usdt(price).ok_or_else(|| "liveExchangeCheckFailed".to_string())?;
    below_symbol_minimum(cfg, min_order, price)?;
    // The coin's own maintenance margin: on thin coins Binance liquidates
    // earlier than the simulation's rate says.
    let notional = cfg.budget * f64::from(cfg.leverage.max(1));
    let maint = exchange.maint_rate(&cred, &cfg.symbol, notional).await.map_err(|_| "liveExchangeCheckFailed".to_string())?;
    if let Some(code) = maint.and_then(|m| super::strategy::stop_rule::live_margin_refusal(cfg, m)) {
        return Err(code);
    }
    // The symbol must be flat on the account: the mirror only ever trades
    // the difference from what it sent itself.
    let held = real_position(&exchange, &cred, &cfg.symbol)
        .await
        .ok_or_else(|| "liveExchangeCheckFailed".to_string())?;
    if held.0 != 0.0 {
        return Err("liveSymbolBusy".into());
    }
    Ok(())
}

/// The Live switch's minimum-order check: the config's smallest order (at
/// its own budget, full size) must reach the symbol's smallest accepted
/// order `min_order` at `price` (`SymbolRules::live_min_order_usdt`). The
/// refusal names both: `liveOrderBelowMinNotional|92.66|46327.7`.
pub(crate) fn below_symbol_minimum(cfg: &StrategyConfig, min_order: f64, price: f64) -> Result<(), String> {
    let smallest = super::strategy::validate::smallest_order_notional(cfg);
    if smallest + 1e-9 < min_order {
        return Err(format!("liveOrderBelowMinNotional|{min_order:.2}|{price}"));
    }
    Ok(())
}

/// A fresh Live state for a bot that passed `go_live_checks`.
fn fresh_live_state(cur: LiveState, symbol: &str, venue: String) -> LiveState {
    LiveState {
        enabled: true,
        halted: None,
        synced_qty: 0.0,
        stop_algo_id: None,
        stop_px: None,
        stop_confirmed: false,
        pending_check: false,
        closed_seq: None,
        blind_since: None,
        seen_bar_ms: None,
        fail_count: 0,
        symbol: Some(symbol.to_string()),
        unprotected: false,
        pilot_cycles_left: PILOT_CYCLES,
        cycle_factor: 0.0,
        venue,
        reduce_only_seq: None,
        min_reject_ms: None,
        pending_close: false,
        pending_ms: 0,
        open_sent: None,
        stop_sent: None,
        prev_stop: None,
        exit_unread_since: None,
        ..cur
    }
}

/// A NEW DCA / Grid bot in Live mode: the Paper create's checks, then every
/// go-live check, and only then is the bot saved, Live and armed (stopped:
/// the user starts it). Nothing is saved when a check fails.
#[tauri::command]
pub async fn strategy_create_live(
    app: AppHandle,
    config: StrategyConfig,
    confirmation: String,
    venue: Option<String>,
    at_risk_usdt: Option<f64>,
) -> Result<super::strategy::StrategyBotView, String> {
    use super::strategy::commands as sc;
    let venue = venue.filter(|v| !v.is_empty()).unwrap_or_else(default_venue);
    let smgr = app.state::<StrategyManager>();
    let lmgr = app.state::<StrategyLiveManager>();
    let _guard = smgr.op_lock.lock().await;
    let now = now_ms();
    let bot = sc::new_stopped_bot(config, sc::max_leverage(&app), smgr.bots().len(), sc::budget_limit(&app, &smgr), now)?;
    sc::check_symbol(&app, &bot.cfg).await?;
    go_live_checks(&app, &bot.id, &bot.cfg, &venue, &confirmation, at_risk_usdt).await?;
    let symbol = bot.cfg.symbol.clone();
    let id = sc::persist_new_bot(&app, &smgr, bot, now)?;
    lmgr.put(&id, fresh_live_state(LiveState::default(), &symbol, venue));
    lmgr.arm(&id);
    save(&app);
    app.state::<BotManager>().ensure_loop(app.clone());
    sc::view(&smgr, &id)
}

/// The per-session arm of a Live DCA / Grid bot (after a restart, or after
/// "Stop all live"): the typed LIVE with the money at risk shown, a verified
/// trade-only key, and a venue that passed its dry run. Its real position
/// and exchange stop are untouched; only new cycles wait for this.
#[tauri::command]
pub async fn strategy_arm_live(app: AppHandle, id: String, confirmation: String, at_risk_usdt: Option<f64>) -> Result<Vec<LiveView>, String> {
    let smgr = app.state::<StrategyManager>();
    let lmgr = app.state::<StrategyLiveManager>();
    let _guard = smgr.op_lock.lock().await;
    let bot = smgr.bot(&id).ok_or_else(|| "botUnknown".to_string())?;
    let st = lmgr.get(&id).filter(|s| s.enabled).ok_or_else(|| "botNotLive".to_string())?;
    if is_held_by_key_reset(&app, &id) {
        return Err(HELD_BY_KEY_RESET.into());
    }
    if let Some(code) = super::account_gate::live_refusal(&app) {
        return Err(code.into());
    }
    let sandbox = crate::exchange::venue::ccxt::sandbox_from_env();
    if let Some(refusal) = enable_refusal(LIVE_TRADING_ENABLED, &bot.cfg, st.venue(), &confirmation, sandbox) {
        return Err(refusal);
    }
    if let Some(code) = crate::app::data_health::trading_blocked(&app) {
        return Err(code);
    }
    match app.state::<VaultManager>().credential(st.venue()).map(|c| c.permission) {
        Some(crate::vault::model::CredentialPermission::TradeOnly) => {}
        Some(_) => return Err("liveNeedsVerifiedKey".into()),
        None => return Err("liveNeedsTradeKey".into()),
    }
    // OKX: the key's region and the isolated go/no-go (venue::okx).
    if let Some(code) = app.state::<VaultManager>().credential(st.venue()).and_then(|c| app.state::<crate::exchange::ExchangeManager>().okx_live_refusal(&c)) {
        return Err(code);
    }
    // The account's own settings, read (never switched): Bybit margin mode.
    if let Some(cred) = app.state::<VaultManager>().credential(st.venue()) {
        if let Some(code) = app.state::<crate::exchange::ExchangeManager>().account_check_code(&cred).await {
            return Err(code);
        }
    }
    super::live_terms::confirmed(&super::live_terms::strategy_terms(&bot.cfg, st.venue()), at_risk_usdt)?;
    lmgr.arm(&id);
    Ok(views(&app))
}

/// "Stop all live" for DCA / Grid: every Live bot stops starting cycles and
/// is disarmed. From the next pass no real order adds to an open cycle
/// (`opens_allowed`): the position stays under its exchange stop and is
/// closed at the cycle's take profit or stop. Returns how many were running.
pub async fn stop_all_live(app: &AppHandle) -> u32 {
    let smgr = app.state::<StrategyManager>();
    let lmgr = app.state::<StrategyLiveManager>();
    let _stop = smgr.request_stop(None);
    let _guard = smgr.op_lock.lock().await;
    let mut stopped = 0;
    for id in lmgr.enabled_ids() {
        lmgr.disarm(&id);
        if let Some(mut b) = smgr.bot(&id) {
            if super::strategy::driver::is_running(b.state) {
                b.state = BotRunState::Stopped;
                super::strategy::engine::save_bot(app, &b);
                smgr.put_bot(b);
                stopped += 1;
            }
        }
    }
    stopped
}

/// Switches one DCA / Grid bot between Paper and Live ("Go live" on a Paper
/// bot, or back to Paper once flat). On runs `go_live_checks` and arms it.
#[tauri::command]
pub async fn strategy_set_live(
    app: AppHandle,
    id: String,
    enabled: bool,
    confirmation: String,
    venue: Option<String>,
    at_risk_usdt: Option<f64>,
) -> Result<Vec<LiveView>, String> {
    let venue = venue.filter(|v| !v.is_empty()).unwrap_or_else(default_venue);
    let smgr = app.state::<StrategyManager>();
    let lmgr = app.state::<StrategyLiveManager>();
    let _guard = smgr.op_lock.lock().await;
    let bot = smgr.bot(&id).ok_or_else(|| "botUnknown".to_string())?;
    let cur = lmgr.get(&id).unwrap_or_default();
    if is_held_by_key_reset(&app, &id) {
        // Held by a vault reset: no exchange call. Back to Paper only as the
        // typed book-only close; going live again waits for it.
        if enabled {
            return Err(HELD_BY_KEY_RESET.into());
        }
        if confirmation.trim() != KEY_RESET_CLOSE_WORD {
            return Err("keyResetCloseConfirm".into());
        }
        close_held_in_book(&app, &id).await?;
        return Ok(views(&app));
    }
    if !enabled {
        // Off only once nothing is held and every order has its answer.
        let mut st = cur;
        let open = st.enabled && smgr.has_open_cycle(&id);
        if st.synced_qty != 0.0 || st.last_real_qty != 0.0 || open || st.pending_check || st.unprotected {
            return Err(unsettled_refusal(&st, open).unwrap_or("liveCloseFirst").into());
        }
        // A stop left on the flat symbol would act on the next position
        // anyone opens there: every one of them goes before live is off.
        if LIVE_TRADING_ENABLED && has_real_exposure(&st) {
            let cred = app.state::<VaultManager>().credential(st.venue()).ok_or_else(|| "liveNeedsTradeKey".to_string())?;
            run_stop(&app, &id, &cred, &bot.cfg.symbol, &mut st, None, 0.0, None, 0.0, (0.0, 0.0)).await;
            lmgr.put(&id, st.clone());
            save(&app);
            if let Some(code) = unsettled_refusal(&st, false) {
                return Err(code.into()); // not all confirmed: the next pass goes on
            }
        }
        lmgr.disarm(&id);
        lmgr.put(&id, LiveState { enabled: false, halted: None, ..st });
        save(&app);
        return Ok(views(&app));
    }
    // An earlier Live run must be settled first: switching on starts from an
    // empty state and would forget its position, order or stop.
    if let Some(code) = unsettled_refusal(&cur, false) {
        return Err(code.into());
    }
    go_live_checks(&app, &id, &bot.cfg, &venue, &confirmation, at_risk_usdt).await?;
    lmgr.put(&id, fresh_live_state(cur, &bot.cfg.symbol, venue));
    lmgr.arm(&id);
    save(&app);
    app.state::<BotManager>().ensure_loop(app.clone());
    Ok(views(&app))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOT: LotStep = LotStep { step: 0.001, min_qty: 0.001 };

    #[test]
    fn a_bot_is_paper_only_when_that_is_known() {
        let on = LiveState { enabled: true, ..LiveState::default() };
        let off = LiveState::default();
        let held = LiveState { synced_qty: 0.5, ..LiveState::default() };
        let none = Unread::Ids(Default::default());
        assert_eq!(mode_from(Some(&on), &none, "a"), Some(true));
        assert_eq!(mode_from(Some(&held), &none, "a"), Some(true), "a real position still open");
        assert_eq!(mode_from(Some(&off), &none, "a"), Some(false));
        assert_eq!(mode_from(None, &none, "a"), Some(false), "never had a live state");
        let some = Unread::Ids(["a".to_string()].into());
        assert_eq!(mode_from(None, &some, "a"), None, "its state could not be read");
        assert_eq!(mode_from(None, &some, "b"), Some(false));
        assert_eq!(mode_from(None, &Unread::All, "b"), None, "before the states were read");
        assert_eq!(StrategyLiveManager::default().mode_of("a"), None);
    }

    #[test]
    fn an_own_stop_fill_after_settle_paused_the_bot_is_still_the_bot_s_stop() {
        use crate::bot::strategy::{driver, model::{BotRunState, ExitReason}};
        let mut bot = driver::tests::sample_bot();
        assert!(own_stop_filled(true, &bot, 3), "running bot");
        assert!(!own_stop_filled(false, &bot, 3), "not our stop: an external close");
        // settle reached the stop first and paused the bot on cycle 3
        assert!(driver::pause_after_stop(&mut bot, ExitReason::Sl, 3, 1, Some(90.0), Some(-20.0)));
        assert_eq!(bot.state, BotRunState::Stopped);
        assert!(own_stop_filled(true, &bot, 3), "logged as liveStopFilled, not liveClosedOnExchange");
        assert!(!own_stop_filled(true, &bot, 4), "a pause from an earlier cycle does not count");
        // a stopped bot without a pause (paused by the user): external
        bot.stop_pause = None;
        assert!(!own_stop_filled(true, &bot, 3));
        let fns = functions(&live_src());
        let body = &fns.iter().find(|(n, _)| n == "position_left").expect("position_left").1;
        assert!(body.contains("if own_exit_filled {") && body.contains("own_stop_filled(own_stop, bot, st.seq)"));
        // the fill is booked as the exit the stop stood for, not always Sl
        assert!(body.contains("smgr.live_stop_exit(id)") && body.contains("if own_stop { own_exit } else { ExitReason::Stop }"));
        assert!(body.contains("pause_after_stop(&mut b, own_exit,"));
    }

    /// DCA Long Steady's smallest order is 14.10 USDT at a 1000 USDT budget:
    /// the Live switch refuses it on a symbol whose exchange minimum is
    /// higher (BTCUSDT 50 USDT and ETHUSDT 20 USDT on 27 Nov 2026) until the
    /// budget lifts the smallest order over it; the budget field shows that
    /// floor.
    #[test]
    fn steady_at_a_small_budget_is_refused_below_the_symbol_minimum() {
        use crate::bot::strategy::{commands::budget_floor, presets, validate};
        // the full ladder (rule L trims it at 1x and lifts the smallest order)
        let mut cfg = crate::bot::strategy::stop_rule::without_rule_l(presets::dca_long_steady().config);
        cfg.symbol = "BTCUSDT".into();
        assert_eq!(below_symbol_minimum(&cfg, 5.0, 100.0), Ok(()), "14.10 clears a 5 USDT minimum");
        assert_eq!(below_symbol_minimum(&cfg, 20.0, 100.0), Err("liveOrderBelowMinNotional|20.00|100".into()));
        assert_eq!(below_symbol_minimum(&cfg, 50.0, 46327.7), Err("liveOrderBelowMinNotional|50.00|46327.7".into()));
        // The floor the form shows for that symbol is exactly where it passes.
        let floor = budget_floor(&cfg, Some(Some((50.0, 100.0)))).live_min_budget.expect("floor");
        assert!((floor - 3545.82).abs() < 0.011, "{floor}");
        cfg.budget = floor;
        assert_eq!(below_symbol_minimum(&cfg, 50.0, 100.0), Ok(()));
        cfg.budget = floor - 1.0;
        assert!(below_symbol_minimum(&cfg, 50.0, 100.0).is_err());
        // Small budgets: the save itself refuses an order under 5 USDT.
        cfg.budget = 300.0;
        assert_eq!(validate::validate(&cfg, 2).err().map(|e| e.code), Some("budgetBelowMinNotional"));
        cfg.budget = validate::min_budget(&cfg).expect("save floor");
        assert_eq!(validate::validate(&cfg, 2), Ok(()));
    }

    // A vault reset while live: a bot whose real exposure began at or
    // before it is held (no exchange call); one flat at the reset, or whose
    // exposure began after it, behaves as before.
    #[test]
    fn a_bot_whose_exposure_began_before_a_vault_reset_is_held() {
        let reset_at = 2_000;
        let open = |since: Option<u64>| LiveState { enabled: true, synced_qty: 0.5, last_real_qty: 0.5, exposure_since_ms: since, ..LiveState::default() };
        assert!(held_by_key_reset(&open(Some(1_000)), reset_at));
        assert!(held_by_key_reset(&open(Some(2_000)), reset_at), "the reset's millisecond");
        assert!(held_by_key_reset(&open(None), reset_at), "a state saved before the start time existed");
        assert!(!held_by_key_reset(&open(Some(2_001)), reset_at), "began after the reset: as before");
        assert!(!held_by_key_reset(&open(Some(1_000)), 0), "no reset: as before");
        let flat = LiveState { enabled: true, ..LiveState::default() };
        assert!(!held_by_key_reset(&flat, reset_at), "flat at the reset: as before");
        // Every form of exposure the mirror would act on counts.
        for st in [
            LiveState { stop_algo_id: Some(7), ..flat.clone() },
            LiveState { pending_check: true, ..flat.clone() },
            LiveState { unprotected: true, ..flat.clone() },
            LiveState { last_real_qty: -1.0, ..flat.clone() },
        ] {
            assert!(held_by_key_reset(&st, reset_at), "{st:?}");
        }
        // Once halted for it, the hold stays until the user's book-only close.
        let halted = LiveState { halted: Some(HELD_BY_KEY_RESET.into()), ..flat.clone() };
        assert!(held_by_key_reset(&halted, reset_at));
        assert!(held_by_key_reset(&halted, 0));
    }

    #[test]
    fn the_book_only_close_leaves_a_paper_state_with_nothing_held() {
        let cur = LiveState {
            enabled: true,
            synced_qty: 0.5,
            last_real_qty: 0.5,
            stop_algo_id: Some(9),
            stop_px: Some(90.0),
            halted: Some(HELD_BY_KEY_RESET.into()),
            pending_check: true,
            unprotected: true,
            exposure_since_ms: Some(1_000),
            symbol: Some("BTCUSDT".into()),
            ..LiveState::default()
        };
        let after = book_closed_state(cur);
        assert!(!after.enabled && after.halted.is_none());
        assert!(!has_real_exposure(&after));
        assert!(!held_by_key_reset(&after, 2_000), "released: the next live start is a new exposure");
        assert_eq!(after.symbol.as_deref(), Some("BTCUSDT"));
    }

    fn live_src() -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bot/strategy_live.rs")).unwrap()
    }

    /// The source before the tests module, split per function. Read as LF
    /// text: a Windows checkout (core.autocrlf) has CRLF, and each body is
    /// cut at "\n}\n".
    fn functions(src: &str) -> Vec<(String, String)> {
        let src = src.replace("\r\n", "\n");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        let mut out = Vec::new();
        for (i, _) in code.match_indices("fn ") {
            let before = &code[..i];
            let line_start = before.rfind('\n').map_or(0, |n| n + 1);
            let head = &code[line_start..i];
            if !head.trim_start().is_empty() && !["pub ", "async ", "pub(crate) "].iter().any(|h| head.trim_start().starts_with(h)) {
                continue;
            }
            if head.starts_with(' ') && !head.starts_with("    pub fn") {
                // methods inside impl blocks are not exchange senders here
            }
            let name: String = code[i + 3..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let rest = &code[i..];
            let end = rest.find("\n}\n").map_or(rest.len(), |e| e + 2);
            out.push((name, rest[..end].to_string()));
        }
        out
    }

    /// No exchange seam exists to record calls in a test (ExchangeManager is
    /// a concrete client), so this pins every function of the mirror that
    /// can reach the exchange, and that each one sits behind the reset hold:
    /// sync_bot checks it before its first call, keep_stop and
    /// close_unprotected are reached only from sync_bot, real_position only
    /// from those, and strategy_set_live checks it before its cancel. A new
    /// exchange call in another function fails here.
    #[test]
    fn the_function_split_ignores_line_endings() {
        let lf = live_src().replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        let split = functions(&lf);
        assert!(split.len() > 10, "{} functions", split.len());
        assert_eq!(functions(&crlf), split);
    }

    #[test]
    fn every_mirror_exchange_call_sits_behind_the_reset_hold() {
        const CALLS: &[&str] = &[
            "exchange.futures_account(", "exchange.symbol_rules(", "exchange.status(", "exchange.algo_status(",
            "exchange.cancel_symbol_orders(", "exchange.hedge_mode(", "exchange.open_order_count(", "exchange.set_isolated(",
            "exchange.set_leverage(", "exchange.open_market(", "exchange.reduce_market_all(", "exchange.cancel_algo(",
            "exchange.place_stop_own(", "exchange.stop_by_client_id(", ".cancel_symbol_orders(",
            "exchange.reduce_market_parts(", "exchange.order_by_client_id(", "exchange.user_trades(",
            "exchange.place_protective(", "exchange.place_stop_read(", "exchange.algo_read(", ".cancel_algo(", "real_position(",
            "exchange.move_stop(",
        ];
        let src = live_src();
        let fns = functions(&src);
        let mut callers: Vec<&str> = fns
            .iter()
            .filter(|(_, body)| CALLS.iter().any(|c| body.contains(c)))
            .map(|(n, _)| n.as_str())
            .collect();
        callers.sort();
        callers.dedup();
        assert_eq!(
            callers,
            // The `LiveStops` methods (the split reads each to the end of its impl).
            vec![
                "book_difference",
                "cancel_stop",
                "clear_symbol",
                "close_unprotected",
                "find_stop",
                "go_live_checks",
                "move_stop",
                "one_stop_slot",
                "place_stop",
                "place_stop_as",
                "real_position",
                "run_stop",
                "settle_pending",
                "stop_move",
                "stop_status",
                "sync_bot"
            ],
            "a function that reaches the exchange was added or removed: guard it and update this list"
        );
        let body = |n: &str| fns.iter().find(|(f, _)| f == n).map(|(_, b)| b.clone()).unwrap();
        // sync_bot: the hold before every call.
        let sync = body("sync_bot");
        let hold = sync.find("if held_by_key_reset(&st, reset_at)").expect("hold in sync_bot");
        for c in CALLS {
            if let Some(at) = sync.find(c) {
                assert!(hold < at, "{c} before the hold in sync_bot");
            }
        }
        assert!(hold < sync.find("LiveStops {").expect("own leftover stop"), "the stop seam before the hold in sync_bot");
        // sync_all checks the hold before the key lookup and sync_bot.
        let all = body("sync_all");
        let pre = all.find("held_by_key_reset(&st, reset_at)").expect("hold in sync_all");
        assert!(pre < all.find("vault.credential(").unwrap() && pre < all.find("sync_bot(").unwrap());
        // Helpers are reached only from guarded functions.
        for (helper, allowed) in [
            ("keep_stop(", &["run_stop", "sync_bot"][..]),
            ("close_unprotected(", &["run_stop"][..]),
            ("run_stop(", &["sync_bot", "finish_off", "strategy_set_live"][..]),
            ("finish_off(", &["sync_bot"][..]),
            ("position_left(", &["sync_bot", "run_stop"][..]),
            ("clear_symbol(", &["sync_bot", "run_stop", "position_left", "close_unprotected"][..]),
            // go_live_checks: only for a bot going live (refused while held,
            // or a new bot that holds nothing).
            ("real_position(", &["sync_bot", "close_unprotected", "go_live_checks", "settle_pending", "run_stop"][..]),
            ("settle_pending(", &["sync_bot"][..]),
            ("book_difference(", &["settle_pending"][..]),
            // The live stop seam is built only after sync_bot's hold.
            ("LiveStops {", &["run_stop", "position_left", "sync_bot"][..]),
        ] {
            for (name, b) in &fns {
                let def = format!("fn {helper}");
                let calls = b.matches(helper).count() - b.matches(&def).count();
                if calls > 0 {
                    assert!(allowed.contains(&name.as_str()), "{helper} called from {name}");
                }
            }
        }
        // strategy_set_live: the hold (and its book-only close) before the cancel.
        let set = body("strategy_set_live");
        assert!(set.find("is_held_by_key_reset(&app, &id)").unwrap() < set.find("run_stop(").unwrap());
        // go_live_checks only reads rules for a bot going live, which a held
        // bot cannot (strategy_set_live refuses it before).
        assert!(set.find("is_held_by_key_reset(&app, &id)").unwrap() < set.find("go_live_checks(").unwrap());
        // The book-only close makes no exchange call.
        let book = body("close_held_in_book");
        for c in CALLS {
            assert!(!book.contains(c), "close_held_in_book reaches the exchange: {c}");
        }
    }

    // A real-money state that cannot be read must keep its bots stopped.
    #[test]
    fn an_unreadable_live_state_fails_closed() {
        let on = serde_json::to_value(LiveState { enabled: true, ..Default::default() }).unwrap();
        let off = serde_json::to_value(LiveState::default()).unwrap();
        let raw = serde_json::json!({ "sb_on": on, "sb_off": off, "sb_bad": {"enabled": "yes"} }).to_string();
        let got = parse_stored(Ok(Some(&raw)));
        assert!(!got.whole_unreadable);
        assert_eq!(got.unreadable, vec!["sb_bad".to_string()]);
        assert_eq!(got.states.len(), 2, "one bad entry does not take the others with it");
        let ids = live_ids(&got).expect("readable");
        assert!(ids.contains("sb_on") && ids.contains("sb_bad") && !ids.contains("sb_off"));

        for broken in [parse_stored(Ok(Some("{"))), parse_stored(Ok(Some("[1]"))), parse_stored(Err(()))] {
            assert!(broken.whole_unreadable);
            assert_eq!(live_ids(&broken), None, "no bot can be told apart");
        }
        let none = parse_stored(Ok(None));
        assert_eq!(live_ids(&none), Some(Default::default()), "nothing stored: nothing tied");
    }

    #[test]
    fn steps_follow_the_simulated_position() {
        // first buy
        assert_eq!(plan_step(0.0, 0.010, LOT, 100_000.0, 100.0), Step::Open { long: true, qty: 0.010 });
        // a safety order adds
        assert_eq!(plan_step(0.010, 0.025, LOT, 100_000.0, 100.0), Step::Open { long: true, qty: 0.015 });
        // take profit closes all
        assert_eq!(plan_step(0.025, 0.0, LOT, 100_000.0, 100.0), Step::Flatten { long: true, qty: 0.025 });
        // a grid sell reduces a long
        assert_eq!(plan_step(0.030, 0.020, LOT, 100_000.0, 100.0), Step::Reduce { long: true, qty: 0.010 });
        // short side mirrors
        assert_eq!(plan_step(0.0, -0.002, LOT, 100_000.0, 100.0), Step::Open { long: false, qty: 0.002 });
        assert_eq!(plan_step(-0.002, -0.001, LOT, 100_000.0, 100.0), Step::Reduce { long: false, qty: 0.001 });
        // crossing zero goes flat first
        assert_eq!(plan_step(0.002, -0.003, LOT, 100_000.0, 100.0), Step::Flatten { long: true, qty: 0.002 });
        // nothing to do
        assert_eq!(plan_step(0.010, 0.0104, LOT, 100_000.0, 100.0), Step::Nothing);
    }

    #[test]
    fn an_add_below_the_exchange_minimum_waits() {
        // 0.0019 floors to 0.001 BTC = 50 USDT at 50k, under a 100 minimum
        assert_eq!(plan_step(0.010, 0.0119, LOT, 50_000.0, 100.0), Step::Wait);
        // under one lot
        assert_eq!(plan_step(0.0, 0.0009, LOT, 100_000.0, 5.0), Step::Wait);
    }

    #[test]
    fn a_vault_lock_is_noted_only_for_a_bot_that_could_send_an_order() {
        // after a restart: unarmed, flat, no cycle -> nothing waits
        assert!(!vault_lock_stops_orders(false, false, 0.0, 0.0));
        // armed, or an open cycle, or a position here or on the exchange
        assert!(vault_lock_stops_orders(true, false, 0.0, 0.0));
        assert!(vault_lock_stops_orders(false, true, 0.0, 0.0));
        assert!(vault_lock_stops_orders(false, false, 0.001, 0.0));
        assert!(vault_lock_stops_orders(false, false, 0.0, -0.001));
    }

    #[test]
    fn a_held_position_within_one_lot_of_the_target_is_in_sync() {
        // The pilot's first order floors to the lot: 0.0011 held against
        // 0.00114 wanted. Nothing can be sent, and nothing is waited for
        // (it used to note "under the exchange minimum" every pass).
        const LOT4: LotStep = LotStep { step: 0.0001, min_qty: 0.0001 };
        assert_eq!(plan_step(0.0011, 0.00114, LOT4, 47_000.0, 50.0), Step::Nothing);
        assert_eq!(plan_step(-0.0011, -0.00114, LOT4, 47_000.0, 50.0), Step::Nothing);
        assert_eq!(plan_step(0.00114, 0.0011, LOT4, 47_000.0, 50.0), Step::Nothing);
        // a real add under the minimum still waits
        assert_eq!(plan_step(0.0011, 0.0016, LOT4, 47_000.0, 50.0), Step::Wait);
    }

    #[test]
    fn the_pilot_shrinks_a_cycle_but_keeps_orders_above_the_minimum() {
        // 1000 USDT at 2x = 2000 notional -> 100 / 2000 = 5%
        assert!((pilot_factor(1000.0, 2.0, 200.0, 5.0) - 0.05).abs() < 1e-12);
        // smallest order 200 x 5% = 10 < a 110 USDT smallest accepted order -> raised to 0.55
        assert!((pilot_factor(1000.0, 2.0, 200.0, 110.0) - 0.55).abs() < 1e-12);
        // a small bot is already under the pilot size -> full size
        assert_eq!(pilot_factor(40.0, 2.0, 20.0, 5.0), 1.0);
        // never above 1
        assert_eq!(pilot_factor(1000.0, 2.0, 50.0, 100.0), 1.0);
    }

    #[test]
    fn the_report_matches_each_real_fill_to_its_simulated_fills() {
        let sim = vec![
            SimFill { seq: 1, ts: 1_000, signed_qty: 0.01, price: 100.0 },
            SimFill { seq: 1, ts: 61_000, signed_qty: 0.01, price: 98.0 },
            SimFill { seq: 1, ts: 61_000, signed_qty: 0.01, price: 96.0 },
            SimFill { seq: 1, ts: 200_000, signed_qty: -0.03, price: 101.0 },
        ];
        let real = vec![
            RealFill { seq: 1, ts: 4_000, kind: "open".into(), signed_qty: 0.01, price: 100.1 },
            // one market order mirrored two grid levels: VWAP 97
            RealFill { seq: 1, ts: 65_000, kind: "open".into(), signed_qty: 0.02, price: 97.2 },
            RealFill { seq: 1, ts: 203_000, kind: "close".into(), signed_qty: -0.03, price: 100.9 },
            RealFill { seq: 2, ts: 300_000, kind: "external".into(), signed_qty: -0.01, price: 90.0 },
        ];
        let rep = diff_report(&real, &sim);
        assert_eq!(rep.rows.len(), 4);
        let by_ts = |ts| rep.rows.iter().find(|r| r.ts == ts).unwrap().clone();
        let a = by_ts(4_000);
        assert!((a.slippage_bps.unwrap() - 10.0).abs() < 1e-6, "bought 0.1 above: +10 bps worse");
        assert!((a.delay_s.unwrap() - 3.0).abs() < 1e-9);
        let b = by_ts(65_000);
        assert!((b.sim_price.unwrap() - 97.0).abs() < 1e-9);
        let c = by_ts(203_000);
        assert_eq!(c.side, "sell");
        assert!(c.slippage_bps.unwrap() > 0.0, "sold below the simulation: worse");
        assert!(by_ts(300_000).sim_price.is_none(), "an exchange-made fill has no simulated twin");
        assert_eq!(rep.summary.matched, 3);
        assert_eq!(rep.summary.unmatched, 1);
        assert!(rep.summary.slippage_usdt > 0.0);
        assert_eq!(rep.rows[0].ts, 300_000, "newest first");
    }

    #[test]
    fn stops_only_rest_on_the_adverse_side() {
        assert!(stop_is_placeable(true, 95.0, 100.0));
        assert!(!stop_is_placeable(true, 101.0, 100.0));
        assert!(stop_is_placeable(false, 105.0, 100.0));
        assert!(!stop_is_placeable(false, 99.0, 100.0));
        assert!(!stop_is_placeable(true, 0.0, 100.0));
    }

    #[test]
    fn real_money_goes_only_to_a_dry_run_venue() {
        let cfg = super::super::strategy::commands::default_config(
            super::super::strategy::model::StrategyKind::Dca,
            "binance".into(),
            "BTCUSDT".into(),
        );
        assert_eq!(enable_refusal(true, &cfg, "binance", "LIVE", false), None);
        for venue in crate::exchange::orders::dry_run_venues().filter(|v| !crate::exchange::venue::caps::testnet_only(v)) {
            assert_eq!(
                enable_refusal(true, &cfg, venue, "LIVE", false),
                Some(format!("liveVenueNotDryRun|{venue}")),
                "{venue}"
            );
        }
        // Hyperliquid has an order path only on the test network.
        assert_eq!(enable_refusal(true, &cfg, "hyperliquid", "LIVE", false), Some("liveFuturesBinanceOnly".into()));
        assert_eq!(enable_refusal(true, &cfg, "hyperliquid", "LIVE", true), None);
        // WOO X too: it is out of the 0.4.1 live target.
        assert_eq!(enable_refusal(true, &cfg, "woo", "LIVE", false), Some("liveFuturesBinanceOnly".into()));
        // MEXC has no order path (price data only), sandbox or not.
        for sandbox in [false, true] {
            assert_eq!(enable_refusal(true, &cfg, "mexc", "LIVE", sandbox), Some("liveFuturesBinanceOnly".into()));
        }
        // The sandbox dry run may send them (orders go to test networks).
        assert_eq!(enable_refusal(true, &cfg, "bybit", "LIVE", true), None);
        assert_eq!(enable_refusal(true, &cfg, "okx", "LIVE", true), None);
        assert_eq!(enable_refusal(true, &cfg, "mexc", "LIVE", true), Some("liveFuturesBinanceOnly".into()));
        assert_eq!(enable_refusal(true, &cfg, "binance", "", false), Some("liveConfirmRequired|LIVE".into()));
        assert_eq!(enable_refusal(false, &cfg, "binance", "LIVE", false), Some("liveBuildDisabled".into()));
    }

    #[test]
    fn client_ids_fit_binance_and_stay_apart_from_signal_ids() {
        let id = client_id("sb_abcdefghijkl", 12, 345);
        assert_eq!(id, "asefghijkl-12-345");
        assert!(id.starts_with("as"));
        assert!(id.len() <= 36);
    }

    #[test]
    fn realized_counts_only_flat_cycles() {
        let rows = vec![
            (1, 0.01, 100_000.0),
            (1, -0.01, 101_000.0), // +10 USDT
            (2, 0.02, 100_000.0),  // still open
        ];
        let (realized, fees, n) = summarize(&rows);
        assert!((realized - 10.0).abs() < 1e-9);
        assert_eq!(n, 3);
        assert!((fees - (1000.0 + 1010.0 + 2000.0) * 0.0005).abs() < 1e-9);
    }

    /// Owner's testnet, 14 Dec 2026: a closed Live cycle showed no result.
    /// Each mirrored cycle's real result is its own fills' cash flow less
    /// the fee estimate; a cycle still holding a position is not closed.
    // Settled cycles show Binance's own figures; the others keep the estimate
    // and no total claims to be exact while one of them is in it.
    #[test]
    fn settled_cycles_replace_the_estimate() {
        let day = 86_400_000u64;
        let flat = [(1, 1.0, 100.0), (1, -1.0, 110.0), (2, 1.0, 100.0), (2, -1.0, 90.0)];
        let cost = Costs { gross: 9.5, fees: 0.2, fee_asset: None, funding: -0.3 };
        let costs = HashMap::from([(1, cost.clone())]);
        let t = totals(&flat, &costs);
        assert!((t.gross - (9.5 - 10.0)).abs() < 1e-9);
        assert!((t.fees - (0.2 + 0.095)).abs() < 1e-9);
        assert_eq!((t.funding, t.fees_real, t.fills), (-0.3, false, 4));
        assert!(totals(&flat[..2], &costs).fees_real);
        assert!(!totals(&[], &costs).fees_real);

        let rows: Vec<(u32, f64, f64, u64)> = flat.iter().map(|(s, q, p)| (*s, *q, *p, day)).collect();
        let mut cycles = real_cycles(&rows);
        apply_costs(&mut cycles, &costs);
        let (two, one) = (&cycles[0], &cycles[1]);
        assert!((one.net_usdt - 9.0).abs() < 1e-9);
        assert_eq!((one.fees_real, one.funding_usdt), (true, Some(-0.3)));
        assert_eq!((two.fees_real, two.funding_usdt), (false, None));

        // The day's figure moves by exactly what settling changed.
        let by_bot: Vec<(String, u32, f64, f64, u64)> = rows.iter().map(|(s, q, p, ts)| ("b".to_string(), *s, *q, *p, *ts)).collect();
        let all = HashMap::from([(("b".to_string(), 1), cost)]);
        let sum = summarize_day(&by_bot, day) + settled_today(&by_bot, &all, day);
        assert!((sum - (9.0 - 10.0 - 0.095)).abs() < 1e-9);
        assert_eq!(settled_today(&by_bot, &all, 2 * day), 0.0, "closed on another day");
    }

    // A fill the store refused is written later, once and in order.
    #[test]
    fn a_refused_fill_is_written_later() {
        let row = |q: f64| FillRow { bot_id: "b".into(), seq: 1, ts: 5, client_id: None, order_id: 7, kind: "open".into(), signed_qty: q, price: 10.0 };
        let c = rusqlite::Connection::open_in_memory().unwrap();
        let rows = [row(1.0), row(-1.0)];
        assert_eq!(write_fills(&c, &rows).0, 0);
        ensure_table(&c).unwrap();
        assert_eq!(write_fills(&c, &rows), (2, None));
        let net: f64 = c.query_row("SELECT SUM(signed_qty) FROM strategy_live_fills", [], |r| r.get(0)).unwrap();
        assert_eq!(net, 0.0);
    }

    #[test]
    fn real_cycles_give_each_closed_cycle_its_own_result() {
        let rows = vec![
            (1, 0.01, 100_000.0, 10),
            (1, 0.01, 98_000.0, 20),   // safety order
            (1, -0.02, 99_500.0, 30),  // take profit: +10 gross
            (2, -0.01, 100_000.0, 40), // short, stopped out at a loss
            (2, 0.01, 101_000.0, 50),  // -10 gross
            (3, 0.01, 100_000.0, 60),  // still open
        ];
        let c = real_cycles(&rows);
        assert_eq!(c.iter().map(|c| c.seq).collect::<Vec<_>>(), vec![3, 2, 1], "newest first");
        let win = &c[2];
        assert!(win.closed);
        assert_eq!((win.fills, win.last_fill_ms), (3, 30));
        assert!((win.gross_usdt - 10.0).abs() < 1e-9);
        let fees = (1000.0 + 980.0 + 1990.0) * 0.0005;
        assert!((win.fees_est_usdt - fees).abs() < 1e-9);
        assert!((win.net_usdt - (10.0 - fees)).abs() < 1e-9);
        assert!((win.max_notional_usdt - 0.02 * 98_000.0).abs() < 1e-6);
        let loss = &c[1];
        assert!(loss.closed && loss.net_usdt < -10.0);
        assert!(!c[0].closed, "an open position has no result yet");
        // The per-cycle results add up to the bot's realized figure.
        let flat: Vec<(u32, f64, f64)> = rows.iter().map(|(s, q, p, _)| (*s, *q, *p)).collect();
        let (realized, _, _) = summarize(&flat);
        let sum: f64 = c.iter().filter(|c| c.closed).map(|c| c.gross_usdt).sum();
        assert!((realized - sum).abs() < 1e-9);
        // Only the newest cycles are sent.
        let many: Vec<(u32, f64, f64, u64)> = (1..=60).flat_map(|s| [(s, 1.0, 1.0, 0), (s, -1.0, 1.0, 1)]).collect();
        let c = real_cycles(&many);
        assert_eq!(c.len(), REAL_CYCLES_SHOWN);
        assert_eq!(c[0].seq, 60);
    }

    #[test]
    fn day_result_counts_cycles_closed_today_and_todays_fees() {
        const DAY: u64 = 1_000_000;
        let a = |seq, q, p, ts| ("a".to_string(), seq, q, p, ts);
        let rows = vec![
            a(1, 0.01, 100_000.0, DAY - 10), // opened yesterday
            a(1, -0.01, 101_000.0, DAY + 5), // closed today: +10
            a(2, 0.01, 100_000.0, DAY - 9),  // closed yesterday: not today
            a(2, -0.01, 99_000.0, DAY - 1),
            a(3, 0.02, 100_000.0, DAY + 6),  // still open: no result yet
            ("b".to_string(), 1, -0.01, 100_000.0, DAY + 7), // same seq, other bot
            ("b".to_string(), 1, 0.01, 99_500.0, DAY + 8),   // short closed today: +5
        ];
        let fees_today = (1010.0 + 2000.0 + 1000.0 + 995.0) * 0.0005;
        assert!((summarize_day(&rows, DAY) - (10.0 + 5.0 - fees_today)).abs() < 1e-9);
        assert_eq!(summarize_day(&[], DAY), 0.0);
    }
    // ------------------------------------------------ 0.3.26 safety patch

    use std::cell::{Cell, RefCell};

    /// A recording exchange for `keep_stop`: per-id statuses, scripted
    /// failures, every call logged.
    #[derive(Default)]
    struct FakeStops {
        status: RefCell<HashMap<i64, Result<String, XErr>>>,
        cancel_err: RefCell<HashMap<i64, XErr>>,
        place_errs: RefCell<Vec<XErr>>,
        next_id: Cell<i64>,
        log: RefCell<Vec<String>>,
        /// The trigger each stop holds on the "exchange".
        held: RefCell<HashMap<i64, f64>>,
        /// Place answers carry no trigger (an ACK without it).
        silent_answer: Cell<bool>,
        /// Bybit / OKX: the stop moves in one call (`StopMove::InPlace`).
        in_place: Cell<bool>,
        /// Bybit: one stop slot; a cancel of ANY id clears it (the venue's
        /// own rule, with no memory of which id wrote it: an app restart).
        slot: Cell<bool>,
        move_errs: RefCell<Vec<XErr>>,
        /// Binance: stops carry this app's own id. While an id rests, a
        /// second order under it is refused.
        own_ids: Cell<bool>,
        by_cid: RefCell<HashMap<String, i64>>,
        /// The next placements reach the exchange but their answer is lost.
        lose_answers: Cell<u32>,
        find_errs: RefCell<Vec<XErr>>,
    }

    impl FakeStops {
        /// The ids that still rest, with their levels.
        fn resting(&self) -> Vec<(i64, f64)> {
            let status = self.status.borrow();
            let mut v: Vec<(i64, f64)> = self
                .held
                .borrow()
                .iter()
                .filter(|(id, _)| matches!(status.get(id), Some(Ok(s)) if s == "NEW"))
                .map(|(id, px)| (*id, *px))
                .collect();
            v.sort_by_key(|x| x.0);
            v
        }
        fn clear_slot(&self) {
            for (_, s) in self.status.borrow_mut().iter_mut() {
                if matches!(s, Ok(x) if x == "NEW") {
                    *s = Ok("CANCELED".into());
                }
            }
        }
    }

    impl FakeStops {
        fn new() -> Self {
            let f = Self::default();
            f.next_id.set(100);
            f
        }
        fn calls(&self) -> Vec<String> {
            self.log.borrow().clone()
        }
    }

    impl StopVenue for FakeStops {
        fn stop_client_id(&self, now: u64) -> Option<String> {
            self.own_ids.get().then(|| stop_client_id("sb_abcdefgh", 1, now))
        }
        async fn place_stop_as(&self, long: bool, trigger: f64, cid: &str) -> Result<(i64, Option<f64>), XErr> {
            let resting = self.by_cid.borrow().get(cid).is_some_and(|id| matches!(self.status.borrow().get(id), Some(Ok(s)) if s == "NEW"));
            if resting {
                self.log.borrow_mut().push(format!("duplicate {trigger}"));
                return Err(XErr::Rejected { code: -4116, msg: "clientOrderId is duplicated".into() });
            }
            let placed = self.place_stop(long, trigger).await?;
            self.by_cid.borrow_mut().insert(cid.into(), placed.0);
            if self.lose_answers.get() > 0 {
                self.lose_answers.set(self.lose_answers.get() - 1);
                return Err(XErr::Unknown);
            }
            Ok(placed)
        }
        async fn find_stop(&self, cid: &str) -> Result<(i64, String, Option<f64>), XErr> {
            self.log.borrow_mut().push("find".into());
            if !self.find_errs.borrow().is_empty() {
                return Err(self.find_errs.borrow_mut().remove(0));
            }
            let id = self.by_cid.borrow().get(cid).copied().ok_or(XErr::Rejected { code: -2013, msg: "Order does not exist.".into() })?;
            let s = self.status.borrow().get(&id).cloned().expect("known")?;
            Ok((id, s, self.held.borrow().get(&id).copied()))
        }
        fn stop_move(&self) -> StopMove {
            if self.in_place.get() {
                StopMove::InPlace
            } else {
                StopMove::StopBeside
            }
        }
        fn one_stop_slot(&self) -> bool {
            self.slot.get()
        }
        async fn move_stop(&self, algo: i64, trigger: f64) -> Result<(i64, Option<f64>), XErr> {
            self.log.borrow_mut().push(format!("move {algo} {trigger}"));
            if !self.move_errs.borrow().is_empty() {
                return Err(self.move_errs.borrow_mut().remove(0));
            }
            if self.slot.get() {
                // Bybit: the slot takes the new level under a new id.
                self.clear_slot();
                let id = self.next_id.get() + 1;
                self.next_id.set(id);
                self.status.borrow_mut().insert(id, Ok("NEW".into()));
                self.held.borrow_mut().insert(id, trigger);
                return Ok((id, Some(trigger)));
            }
            // OKX: the same algo, amended.
            self.held.borrow_mut().insert(algo, trigger);
            Ok((algo, Some(trigger)))
        }
        async fn place_stop(&self, long: bool, trigger: f64) -> Result<(i64, Option<f64>), XErr> {
            self.log.borrow_mut().push(format!("place {long} {trigger}"));
            if !self.place_errs.borrow().is_empty() {
                return Err(self.place_errs.borrow_mut().remove(0));
            }
            if self.slot.get() {
                self.clear_slot();
            }
            let id = self.next_id.get() + 1;
            self.next_id.set(id);
            self.status.borrow_mut().insert(id, Ok("NEW".into()));
            let answered = if self.silent_answer.get() { None } else { Some(trigger) };
            self.held.borrow_mut().insert(id, trigger);
            Ok((id, answered))
        }
        async fn cancel_stop(&self, algo: i64) -> Result<(), XErr> {
            self.log.borrow_mut().push(format!("cancel {algo}"));
            if let Some(e) = self.cancel_err.borrow_mut().remove(&algo) {
                return Err(e);
            }
            if self.slot.get() {
                self.clear_slot();
            }
            self.status.borrow_mut().insert(algo, Ok("CANCELED".into()));
            Ok(())
        }
        async fn stop_status(&self, algo: i64) -> Result<(String, Option<f64>), XErr> {
            self.log.borrow_mut().push(format!("status {algo}"));
            let px = self.held.borrow().get(&algo).copied();
            self.status
                .borrow()
                .get(&algo)
                .cloned()
                .unwrap_or(Err(XErr::Rejected { code: -2013, msg: "Order does not exist.".into() }))
                .map(|s| (s, px))
        }
    }

    fn run<F: std::future::Future>(f: F) -> F::Output {
        tauri::async_runtime::block_on(f)
    }

    fn protected(algo: i64, px: f64) -> LiveState {
        LiveState { enabled: true, synced_qty: 0.01, stop_algo_id: Some(algo), stop_px: Some(px), ..LiveState::default() }
    }

    // "Use this stop" on a Live bot's open cycle (13 Dec 2026): no order
    // code of its own. Setting the cycle's level is the whole change; the
    // next pass reads it (`live_target` -> `protective_stop`) and places the
    // exchange stop there, as for any cycle.
    #[test]
    fn a_stop_added_to_an_open_cycle_is_placed_on_the_next_pass() {
        use crate::bot::strategy::driver::on_bar;
        use crate::bot::strategy::driver::tests::{dca_params, minute_bars, sample_bot};
        use crate::bot::strategy::model::{DcaParams, StrategyParams};
        let mut bot = sample_bot();
        bot.cfg.leverage = 3;
        bot.cfg.params = StrategyParams::Dca(DcaParams { max_so: 4, so_step_pct: 3.0, ..dca_params() });
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &minute_bars(&[(100.0, 100.1, 99.9, 100.0)])[0], None);
        let c = cyc.as_mut().expect("opened");
        // Before: no level, so a pass places nothing.
        let fake = FakeStops::new();
        let mut st = LiveState { enabled: true, synced_qty: 0.01, ..LiveState::default() };
        run(keep_stop(&fake, &mut st, 0.01, c.protective_stop(), 100.0, 0.01, 1_000));
        assert!(fake.calls().is_empty() && st.stop_algo_id.is_none());
        // After: the level is set and the next pass places it.
        let a = crate::bot::strategy::stop_rule::apply_to_open_cycle(c, 20.0, 100.0).expect("applied");
        let level = c.protective_stop().expect("a level now");
        assert_eq!(Some(level), a.price);
        let out = run(keep_stop(&fake, &mut st, 0.01, Some(level), 100.0, 0.01, 2_000));
        assert!(matches!(out, StopOutcome::Ok));
        assert_eq!(st.stop_algo_id, Some(101), "{:?}", fake.calls());
        assert_eq!(fake.calls().len(), 1);
        assert!(fake.calls()[0].starts_with("place true "), "{:?}", fake.calls());
    }

    // OKX keeps one full-position stop: a placement beside it moves it in
    // place and answers with the same id, which must never be cancelled.
    #[test]
    fn a_stop_moved_in_place_keeps_its_id_and_is_not_cancelled() {
        let fake = FakeStops::new();
        fake.next_id.set(6);
        let mut st = protected(7, 95.0);
        let out = run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000));
        assert!(matches!(out, StopOutcome::Ok));
        assert_eq!((st.stop_algo_id, st.stop_px), (Some(7), Some(97.0)));
        assert_eq!(fake.calls(), vec!["place true 97"], "no cancel of the moved stop");
        assert!(st.stale_stops.is_empty());
    }

    // H1: the user cancelled the stop in the Binance app. The minute check
    // finds it gone and places a new one at the cycle's level.
    #[test]
    fn a_vanished_stop_is_placed_again() {
        let fake = FakeStops::new();
        fake.status.borrow_mut().insert(7, Ok("CANCELED".into()));
        let mut st = protected(7, 95.0);
        let out = run(keep_stop(&fake, &mut st, 0.01, Some(95.0), 100.0, 0.1, STOP_CHECK_MS));
        assert!(matches!(out, StopOutcome::Ok));
        assert_eq!(st.stop_algo_id, Some(101), "{:?}", fake.calls());
        assert_eq!(st.stop_px, Some(95.0));
        assert_eq!(fake.calls(), vec!["status 7", "place true 95"]);
        // Read as -2013 (gone for over 3 days) it is gone too.
        let fake = FakeStops::new();
        let mut st = protected(7, 95.0);
        run(keep_stop(&fake, &mut st, 0.01, Some(95.0), 100.0, 0.1, STOP_CHECK_MS));
        assert_eq!(st.stop_algo_id, Some(101));
        // A stop that still stands is left alone, and not read again within the minute.
        let fake = FakeStops::new();
        fake.status.borrow_mut().insert(7, Ok("NEW".into()));
        let mut st = protected(7, 95.0);
        run(keep_stop(&fake, &mut st, 0.01, Some(95.0), 100.0, 0.1, STOP_CHECK_MS));
        assert_eq!((st.stop_algo_id, fake.calls()), (Some(7), vec!["status 7".to_string()]));
        run(keep_stop(&fake, &mut st, 0.01, Some(95.0), 100.0, 0.1, STOP_CHECK_MS + 1_000));
        assert_eq!(fake.calls().len(), 1, "checked at most once a minute");
    }

    // H1: a stop that vanished and cannot be placed again leaves the
    // position unprotected: the caller closes it and tells the user.
    #[test]
    fn a_vanished_stop_that_cannot_be_replaced_is_unprotected() {
        let fake = FakeStops::new();
        fake.status.borrow_mut().insert(7, Ok("EXPIRED".into()));
        fake.place_errs.borrow_mut().push(XErr::Rejected { code: -2021, msg: "would trigger".into() });
        let mut st = protected(7, 95.0);
        let out = run(keep_stop(&fake, &mut st, 0.01, Some(95.0), 100.0, 0.1, STOP_CHECK_MS));
        assert!(matches!(out, StopOutcome::Unprotected));
        assert_eq!(st.stop_algo_id, None);
        // Gone with the market already past its level: also unprotected.
        let fake = FakeStops::new();
        fake.status.borrow_mut().insert(7, Ok("CANCELED".into()));
        let mut st = protected(7, 95.0);
        assert!(matches!(run(keep_stop(&fake, &mut st, 0.01, Some(95.0), 94.0, 0.1, STOP_CHECK_MS)), StopOutcome::Unprotected));
    }

    // H1 (the audit's case): the level moved and the cancel of the old stop
    // fails because the user already cancelled it (-2011). Before 0.3.26
    // the old id was kept and no stop was ever placed again.
    #[test]
    fn a_failed_cancel_of_a_gone_stop_still_ends_with_a_new_stop() {
        // Binance refuses a second closePosition stop: cancel-first fallback.
        let fake = FakeStops::new();
        fake.place_errs.borrow_mut().push(XErr::Rejected { code: -4130, msg: "closePosition exists".into() });
        fake.cancel_err.borrow_mut().insert(7, XErr::Rejected { code: -2011, msg: "Unknown order sent.".into() });
        let mut st = LiveState { stop_checked_ms: 0, ..protected(7, 95.0) };
        let out = run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000));
        assert!(matches!(out, StopOutcome::Ok));
        assert_eq!(st.stop_algo_id, Some(101), "{:?}", fake.calls());
        assert_eq!(st.stop_px, Some(97.0));
        assert_eq!(fake.calls(), vec!["place true 97", "cancel 7", "place true 97"]);
        // The cancel fails for another reason and the stop reads back gone.
        let fake = FakeStops::new();
        fake.place_errs.borrow_mut().push(XErr::Rejected { code: -4130, msg: "x".into() });
        fake.cancel_err.borrow_mut().insert(7, XErr::NetworkUnavailable);
        fake.status.borrow_mut().insert(7, Ok("CANCELED".into()));
        let mut st = protected(7, 95.0);
        run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000));
        assert_eq!(st.stop_algo_id, Some(101), "{:?}", fake.calls());
        // The cancel fails and the old stop is still there: it keeps
        // protecting, the move is retried next pass.
        let fake = FakeStops::new();
        fake.place_errs.borrow_mut().push(XErr::Rejected { code: -4130, msg: "x".into() });
        fake.cancel_err.borrow_mut().insert(7, XErr::NetworkUnavailable);
        fake.status.borrow_mut().insert(7, Ok("NEW".into()));
        let mut st = protected(7, 95.0);
        assert!(matches!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Ok));
        assert_eq!((st.stop_algo_id, st.stop_px), (Some(7), Some(95.0)));
    }

    // H1/M1: the new stop goes on BEFORE the old one is cancelled; an old
    // one whose cancel does not confirm is retried until gone.
    #[test]
    fn a_moved_stop_is_placed_before_the_old_one_is_cancelled() {
        let fake = FakeStops::new();
        fake.cancel_err.borrow_mut().insert(7, XErr::RateLimited);
        fake.status.borrow_mut().insert(7, Ok("NEW".into()));
        let mut st = protected(7, 95.0);
        run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000));
        assert_eq!(fake.calls(), vec!["place true 97", "cancel 7", "status 7"]);
        assert_eq!((st.stop_algo_id, st.stale_stops.clone()), (Some(101), vec![7]), "old one kept for retry");
        assert!(has_real_exposure(&LiveState { stale_stops: vec![7], ..LiveState::default() }));
        run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 2_000));
        assert!(st.stale_stops.is_empty(), "{:?}", fake.calls());
        // Placement not sent (hold, network): the old stop stays, nothing cancelled.
        let fake = FakeStops::new();
        fake.place_errs.borrow_mut().push(XErr::NetworkUnavailable);
        let mut st = protected(7, 95.0);
        assert!(matches!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Ok));
        assert_eq!((st.stop_algo_id, fake.calls()), (Some(7), vec!["place true 97".to_string()]));
        // Flat: a stop the user already cancelled is cleared, not kept forever.
        let fake = FakeStops::new();
        fake.cancel_err.borrow_mut().insert(7, XErr::Rejected { code: -2011, msg: "Unknown order sent.".into() });
        let mut st = protected(7, 95.0);
        run(keep_stop(&fake, &mut st, 0.0, None, 100.0, 0.1, 1_000));
        assert_eq!(st.stop_algo_id, None);
    }

    // M8: the move was sent and its reply lost. The old stop stays (never
    // cancelled on an unknown outcome), nothing more is sent this pass, and
    // the outcome says so for the note.
    #[test]
    fn a_stop_move_with_a_lost_reply_keeps_the_old_stop_and_says_so() {
        let fake = FakeStops::new();
        fake.place_errs.borrow_mut().push(XErr::Unknown);
        let mut st = protected(7, 95.0);
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Unconfirmed);
        assert_eq!((st.stop_algo_id, st.stop_px), (Some(7), Some(95.0)));
        assert_eq!(fake.calls(), vec!["place true 97".to_string()], "no cancel, no second placement");
        // In place (Bybit / OKX): the old stop still rests.
        let fake = FakeStops::new();
        fake.in_place.set(true);
        fake.status.borrow_mut().insert(7, Ok("NEW".into()));
        fake.held.borrow_mut().insert(7, 95.0);
        fake.move_errs.borrow_mut().push(XErr::Unknown);
        let mut st = protected(7, 95.0);
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Unconfirmed);
        assert_eq!(st.stop_algo_id, Some(7));
        assert!(!fake.calls().iter().any(|c| c.starts_with("place") || c.starts_with("cancel")), "{:?}", fake.calls());
    }

    // Bybit after an app restart: the state still lists the stop a move
    // replaced (its cancel never confirmed) and the venue layer no longer
    // knows which id wrote the slot. Before 0.4.1 that cancel wrote "0"
    // into the slot and deleted the current stop.
    #[test]
    fn a_bybit_restart_mid_cycle_leaves_exactly_one_stop_after_a_move() {
        let fake = FakeStops::new();
        fake.in_place.set(true);
        fake.slot.set(true);
        fake.status.borrow_mut().insert(7, Ok("CANCELED".into()));
        fake.status.borrow_mut().insert(8, Ok("NEW".into()));
        fake.held.borrow_mut().insert(8, 96.0);
        // Persisted before the restart: current 8 at 96, superseded 7.
        let saved = LiveState { stale_stops: vec![7], ..protected(8, 96.0) };
        let mut st: LiveState = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        run(keep_stop(&fake, &mut st, 0.01, Some(96.0), 100.0, 0.1, STOP_CHECK_MS));
        assert!(st.stale_stops.is_empty());
        assert!(!fake.calls().iter().any(|c| c.starts_with("cancel")), "a superseded Bybit id is never cancelled: {:?}", fake.calls());
        assert_eq!(fake.resting(), vec![(8, 96.0)]);
        // The move: one trading-stop call, nothing cancelled.
        let out = run(keep_stop(&fake, &mut st, 0.01, Some(98.0), 100.0, 0.1, STOP_CHECK_MS + 1_000));
        assert_eq!(out, StopOutcome::Ok);
        assert_eq!(fake.resting(), vec![(101, 98.0)], "{:?}", fake.calls());
        assert_eq!((st.stop_algo_id, st.stop_px, st.stop_confirmed), (Some(101), Some(98.0), true));
        assert!(!fake.calls().iter().any(|c| c.starts_with("cancel") || c.starts_with("place")), "{:?}", fake.calls());
        // The old path (place beside, cancel the old id) on a slot that does
        // not remember: the cancel clears the new stop.
        let fake = FakeStops::new();
        fake.slot.set(true);
        fake.status.borrow_mut().insert(8, Ok("NEW".into()));
        fake.held.borrow_mut().insert(8, 96.0);
        let mut st = protected(8, 96.0);
        run(keep_stop(&fake, &mut st, 0.01, Some(98.0), 100.0, 0.1, 1_000));
        assert!(fake.resting().is_empty(), "place-then-cancel on one slot leaves nothing: {:?}", fake.calls());
    }

    // OKX: one whole-position algo per position. The move is one amend of
    // that algo; at no call is the position without a stop.
    #[test]
    fn an_okx_move_amends_the_one_algo_and_never_leaves_a_gap() {
        let fake = FakeStops::new();
        fake.in_place.set(true);
        fake.status.borrow_mut().insert(7, Ok("NEW".into()));
        fake.held.borrow_mut().insert(7, 95.0);
        let mut st = LiveState { stale_stops: vec![7], ..protected(7, 95.0) };
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Ok);
        assert_eq!(fake.calls(), vec!["move 7 97"], "the current id is never cancelled as stale");
        assert_eq!(fake.resting(), vec![(7, 97.0)]);
        assert_eq!((st.stop_algo_id, st.stop_px), (Some(7), Some(97.0)));
        // A refused amend: the old algo is read back at once and still
        // protects at its level; the move is retried next pass.
        let fake = FakeStops::new();
        fake.in_place.set(true);
        fake.status.borrow_mut().insert(7, Ok("NEW".into()));
        fake.held.borrow_mut().insert(7, 95.0);
        fake.move_errs.borrow_mut().push(XErr::Rejected { code: 51000, msg: "amend refused".into() });
        let mut st = protected(7, 95.0);
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Ok);
        assert_eq!(fake.calls(), vec!["move 7 97", "status 7"]);
        assert_eq!((st.stop_algo_id, st.stop_px), (Some(7), Some(95.0)));
        run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 2_000));
        assert_eq!(fake.resting(), vec![(7, 97.0)]);
        // A failed amend and the algo is gone (fired, or cancelled by the
        // user): a new one at the new level; if that fails, Unprotected.
        let fake = FakeStops::new();
        fake.in_place.set(true);
        fake.status.borrow_mut().insert(7, Ok("CANCELED".into()));
        fake.move_errs.borrow_mut().push(XErr::Rejected { code: 51000, msg: "x".into() });
        let mut st = protected(7, 95.0);
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Ok);
        assert_eq!((st.stop_algo_id, st.stop_px), (Some(101), Some(97.0)));
        let fake = FakeStops::new();
        fake.in_place.set(true);
        fake.status.borrow_mut().insert(7, Ok("CANCELED".into()));
        fake.move_errs.borrow_mut().push(XErr::NetworkUnavailable);
        fake.place_errs.borrow_mut().push(XErr::Rejected { code: 0, msg: "x".into() });
        let mut st = protected(7, 95.0);
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Unprotected);
        assert_eq!(st.stop_algo_id, None);
    }

    fn binance_fake() -> FakeStops {
        let fake = FakeStops::new();
        fake.own_ids.set(true);
        fake
    }

    // F2: the move landed, its answer was lost and the lookup failed too. The
    // next pass finds it by its id, takes it over and cancels the old one:
    // one stop is left, never an unknown second one.
    #[test]
    fn a_stop_that_landed_without_an_answer_is_found_and_no_orphan_is_left() {
        let fake = binance_fake();
        fake.status.borrow_mut().insert(7, Ok("NEW".into()));
        fake.held.borrow_mut().insert(7, 95.0);
        fake.lose_answers.set(1);
        fake.find_errs.borrow_mut().push(XErr::RateLimited);
        let mut st = protected(7, 95.0);
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Unconfirmed);
        assert_eq!(st.stop_algo_id, Some(7), "the old one still protects");
        assert!(has_real_exposure(&LiveState { stop_sent: st.stop_sent.clone(), ..LiveState::default() }));
        // Kept over a restart.
        let mut st: LiveState = serde_json::from_str(&serde_json::to_string(&st).unwrap()).unwrap();
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(98.0), 100.0, 0.1, 6_000)), StopOutcome::Ok);
        assert_eq!(fake.resting(), vec![(102, 98.0)], "{:?}", fake.calls());
        assert_eq!((st.stop_algo_id, st.stop_px), (Some(102), Some(98.0)));
        assert!(st.stop_sent.is_none() && st.stale_stops.is_empty());
        // The cycle ends before the lookup worked: the stop goes with it.
        let fake = binance_fake();
        fake.lose_answers.set(1);
        fake.find_errs.borrow_mut().push(XErr::RateLimited);
        fake.status.borrow_mut().insert(7, Ok("NEW".into()));
        let mut st = protected(7, 95.0);
        run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000));
        run(keep_stop(&fake, &mut st, 0.0, None, 100.0, 0.1, 6_000));
        assert!(fake.resting().is_empty(), "{:?}", fake.calls());
        assert!(!has_real_exposure(&LiveState { synced_qty: 0.0, ..st }));
    }

    #[test]
    fn a_lost_stop_that_arrives_late_is_never_doubled() {
        let fake = binance_fake();
        fake.status.borrow_mut().insert(7, Ok("NEW".into()));
        fake.place_errs.borrow_mut().push(XErr::Unknown);
        let mut st = protected(7, 95.0);
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Unconfirmed);
        let cid = st.stop_sent.clone().expect("kept").client_id;
        // It arrives after the lookup of the next pass: the resend is
        // refused as a duplicate and the one that rests is taken over.
        let late = fake.next_id.get() + 1;
        fake.next_id.set(late);
        fake.status.borrow_mut().insert(late, Ok("NEW".into()));
        fake.held.borrow_mut().insert(late, 97.0);
        fake.by_cid.borrow_mut().insert(cid, late);
        fake.find_errs.borrow_mut().push(XErr::Rejected { code: -2013, msg: "x".into() });
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(98.0), 100.0, 0.1, 6_000)), StopOutcome::Ok);
        assert_eq!(fake.resting(), vec![(late, 97.0)], "{:?}", fake.calls());
        assert_eq!((st.stop_algo_id, st.stop_px), (Some(late), Some(97.0)), "moved to 98 on the next pass");
        // Ruled out only once it is too old to arrive.
        let fake = binance_fake();
        let mut st = LiveState { stop_sent: Some(StopSent { client_id: "x".into(), sent_ms: 1_000, trigger: 97.0 }), ..LiveState::default() };
        run(keep_stop(&fake, &mut st, 0.0, None, 100.0, 0.1, 2_000));
        assert!(st.stop_sent.is_some(), "it may still arrive");
        run(keep_stop(&fake, &mut st, 0.0, None, 100.0, 0.1, 1_000 + LATE_ORDER_MS));
        assert!(st.stop_sent.is_none());
    }

    // F3: one timeout or rate limit on the first stop must not sell the
    // position that was just opened.
    #[test]
    fn a_first_stop_survives_a_brief_error() {
        let bare = || LiveState { enabled: true, synced_qty: 0.01, ..LiveState::default() };
        for e in [XErr::NetworkUnavailable, XErr::RateLimited, XErr::Unknown] {
            let fake = binance_fake();
            fake.place_errs.borrow_mut().push(e.clone());
            let mut st = bare();
            assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(95.0), 100.0, 0.1, 1_000)), StopOutcome::Ok, "{e:?}");
            assert_eq!(fake.resting(), vec![(101, 95.0)]);
            assert!(st.stop_sent.is_none());
        }
        // Binance took it and the answer was lost: found, not sent twice.
        let fake = binance_fake();
        fake.lose_answers.set(1);
        let mut st = bare();
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(95.0), 100.0, 0.1, 1_000)), StopOutcome::Ok);
        assert_eq!(fake.calls(), vec!["place true 95", "find"]);
        assert_eq!((st.stop_algo_id, st.stop_px), (Some(101), Some(95.0)));
        // Still failing after every try: unprotected, and an id that may rest is kept.
        let fake = binance_fake();
        fake.place_errs.borrow_mut().extend([XErr::Unknown, XErr::Unknown, XErr::Unknown]);
        let mut st = bare();
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(95.0), 100.0, 0.1, 1_000)), StopOutcome::Unprotected);
        assert!(st.stop_sent.is_some());
        // A refusal is final at once.
        let fake = binance_fake();
        fake.place_errs.borrow_mut().push(XErr::Rejected { code: -2021, msg: "would trigger".into() });
        assert_eq!(run(keep_stop(&fake, &mut bare(), 0.01, Some(95.0), 100.0, 0.1, 1_000)), StopOutcome::Unprotected);
        assert_eq!(fake.calls().len(), 1);
    }

    // A key refused while the stop is moved: the old stop is not touched.
    #[test]
    fn a_refused_key_never_cancels_the_old_stop() {
        let fake = binance_fake();
        fake.place_errs.borrow_mut().push(XErr::InvalidCredentials { code: -2015, msg: "x".into() });
        let mut st = protected(7, 95.0);
        assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(97.0), 100.0, 0.1, 1_000)), StopOutcome::Ok);
        assert_eq!((st.stop_algo_id, fake.calls()), (Some(7), vec!["place true 97".to_string()]));
    }

    // F10: a stop that fired after the position was read is not a missing one.
    #[test]
    fn a_stop_that_fired_is_not_placed_again() {
        for s in ["TRIGGERED", "FINISHED"] {
            let fake = FakeStops::new();
            fake.status.borrow_mut().insert(7, Ok(s.into()));
            let mut st = protected(7, 95.0);
            assert_eq!(run(keep_stop(&fake, &mut st, 0.01, Some(95.0), 100.0, 0.1, STOP_CHECK_MS)), StopOutcome::Fired);
            assert_eq!(fake.calls(), vec!["status 7"]);
            assert_eq!(st.stop_algo_id, Some(7), "kept: it tells who closed the position");
        }
    }

    // F10: a status read that failed is not "somebody else closed it".
    #[test]
    fn an_exit_waits_for_an_unread_stop_and_knows_a_replaced_one() {
        let with = |s: Result<String, XErr>| {
            let fake = binance_fake();
            fake.status.borrow_mut().insert(7, s);
            fake
        };
        let st = protected(7, 95.0);
        assert_eq!(run(who_closed(&with(Ok("FINISHED".into())), &st)), Closer::OwnStop(Some(95.0)));
        assert_eq!(run(who_closed(&with(Ok("NEW".into())), &st)), Closer::Outside);
        assert_eq!(run(who_closed(&with(Err(XErr::RateLimited)), &st)), Closer::Unread);
        assert_eq!(run(who_closed(&with(Err(XErr::Rejected { code: -2013, msg: "x".into() })), &st)), Closer::Outside);
        // The old stop fired while its replacement went on.
        let fake = with(Ok("FINISHED".into()));
        fake.status.borrow_mut().insert(8, Ok("NEW".into()));
        let moved = LiveState { prev_stop: Some(PrevStop { id: 7, px: 95.0 }), ..protected(8, 97.0) };
        assert_eq!(run(who_closed(&fake, &moved)), Closer::OwnStop(Some(95.0)));
    }

    #[test]
    fn stop_ids_fit_binance_and_read_as_this_app_s() {
        use crate::exchange::providers::binance_income::{client_id_owner, ClientIdOwner};
        let id = stop_client_id("sb_abcdefghijkl", u32::MAX, 1_792_000_000_000);
        assert!(id.len() <= 36, "{id}");
        assert_eq!(client_id_owner(&id), ClientIdOwner::App);
        assert_eq!(stop_client_id("sb_abcdefghijkl", 3, 17), "asefghijkl-3-17");
    }

    #[test]
    fn each_venue_moves_its_stop_its_own_way() {
        assert_eq!(venue_stop_move("binance"), StopMove::StopBeside);
        assert_eq!(venue_stop_move("bybit"), StopMove::InPlace);
        assert_eq!(venue_stop_move("okx"), StopMove::InPlace);
        assert_eq!(venue_stop_move("gate"), StopMove::PlaceThenCancel);
        assert_eq!(venue_stop_move("nope"), StopMove::StopBeside);
        assert!(crate::exchange::venue::caps::one_stop_slot("bybit"));
        assert!(!crate::exchange::venue::caps::one_stop_slot("okx"));
    }

    #[test]
    fn stop_statuses_and_errors_that_mean_gone() {
        for s in ["CANCELED", "EXPIRED", "REJECTED", "FINISHED", "TRIGGERED"] {
            assert!(stop_gone(s), "{s}");
        }
        for s in ["NEW", "TRIGGERING"] {
            assert!(!stop_gone(s), "{s}");
        }
        assert!(gone_error(&XErr::Rejected { code: -2011, msg: String::new() }));
        assert!(gone_error(&XErr::Rejected { code: -2013, msg: String::new() }));
        assert!(!gone_error(&XErr::NetworkUnavailable) && !gone_error(&XErr::RateLimited) && !gone_error(&XErr::Unknown));
    }

    // H3 (audit): a blind spell over 2 minutes that spans a cycle boundary.
    // Pass 1 flattens the old cycle's position (allowed) but must not end
    // the spell; pass 2 would open the new cycle's accumulated ladder at
    // today's price and halts instead.
    #[test]
    fn a_blind_spell_across_a_cycle_boundary_halts_and_flatten_does_not_clear_it() {
        let since = Some(1_000);
        let now = 1_000 + BLIND_GRACE_MS + 1;
        assert_eq!(blind_guard(since, now, &Step::Flatten { long: true, qty: 0.02 }), BlindGuard::Act { clear_blind: false });
        assert_eq!(blind_guard(since, now + 4_000, &Step::Open { long: true, qty: 0.05 }), BlindGuard::Halt);
        assert_eq!(blind_guard(since, now, &Step::Reduce { long: true, qty: 0.01 }), BlindGuard::Halt);
        // Real already matches the simulation: the spell ends.
        assert_eq!(blind_guard(since, now, &Step::Nothing), BlindGuard::Act { clear_blind: true });
        assert_eq!(blind_guard(since, now, &Step::Wait), BlindGuard::Act { clear_blind: true });
        assert_eq!(blind_guard(since, now, &Step::Withheld), BlindGuard::Act { clear_blind: false });
        // A blip under the grace is caught up; it ends on the next matching pass.
        assert_eq!(blind_guard(Some(now - 4_000), now, &Step::Open { long: true, qty: 0.01 }), BlindGuard::Act { clear_blind: false });
        assert_eq!(blind_guard(None, now, &Step::Open { long: true, qty: 0.01 }), BlindGuard::Act { clear_blind: false });
        // A restart counts as a long spell from the first pass.
        let restored = restored_blind_since(now - 10, now);
        assert_eq!(blind_guard(Some(restored), now, &Step::Open { long: true, qty: 0.01 }), BlindGuard::Halt);
    }

    // The PC slept three hours with an open cycle: no pass failed, but the
    // missed bars are walked at once on waking.
    #[test]
    fn a_jump_of_the_simulation_is_a_blind_spell() {
        let t = 10_000_000;
        let wake = t + 3 * 3_600_000;
        let (gap, seen) = walk_gap(Some(t), wake - 20_000, true, wake);
        assert_eq!((gap, seen), (Some(t + 60_000), Some(wake - 20_000)));
        assert_eq!(blind_guard(gap, wake, &Step::Open { long: true, qty: 0.1 }), BlindGuard::Halt);
        assert_eq!(blind_guard(gap, wake, &Step::Reduce { long: true, qty: 0.1 }), BlindGuard::Halt);
        // First pass after waking, before the bars arrive: nothing is settled yet.
        assert_eq!(walk_gap(Some(t), t, true, wake), (None, Some(t)));
        // Normal minutes, and one late bar.
        assert_eq!(walk_gap(Some(t), t + 60_000, true, t + 64_000), (None, Some(t + 60_000)));
        assert_eq!(walk_gap(Some(t), t + 120_000, true, t + 125_000), (None, Some(t + 120_000)));
        // A bot started after days of rest has missed nothing.
        assert_eq!(walk_gap(None, t - 9_000_000, true, t), (None, Some(t)));
        assert_eq!(walk_gap(Some(t), t + 30_000, true, t + 32_000), (None, Some(t + 30_000)));
        assert_eq!(walk_gap(Some(t), wake, false, wake), (None, None));
    }

    #[test]
    fn an_exit_is_priced_from_the_newest_trades_of_its_size() {
        let tr = |id: i64, side: Side, qty: f64, price: f64| UserTrade { id, order_id: id, side, price, qty, commission: 0.0, commission_asset: "USDT".into(), time: id as u64 };
        // An earlier reduce at 110 is not part of the stop's fill at 99.2.
        let trades = [tr(1, Side::Sell, 1.0, 110.0), tr(2, Side::Buy, 5.0, 50.0), tr(3, Side::Sell, 1.0, 99.4), tr(4, Side::Sell, 1.0, 99.0)];
        assert!((exit_price(&trades, false, 2.0, 1e-9).unwrap() - 99.2).abs() < 1e-9);
        assert!((exit_price(&trades, true, -5.0, 1e-9).unwrap() - 50.0).abs() < 1e-9);
        assert_eq!(exit_price(&trades, false, 4.0, 1e-9), None, "trades not all there yet");
        assert_eq!(exit_price(&[], false, 1.0, 1e-9), None);
    }

    #[test]
    fn a_second_live_period_gets_all_its_pilot_cycles() {
        let used = LiveState { order_n: 5, cycle_factor: 1.0, ..Default::default() };
        let mut st = fresh_live_state(used, "BTCUSDT", default_venue());
        assert!(!finished_pilot_cycle(&st), "orders of the earlier period do not count");
        st.cycle_factor = 0.5;
        assert!(finished_pilot_cycle(&st));
    }

    #[test]
    fn own_stops_are_told_apart_from_a_clean_symbol() {
        let mut st = LiveState::default();
        assert!(!holds_own_stop(&st));
        st.stale_stops = vec![7];
        assert!(holds_own_stop(&st));
    }

    // M2 (owner's option a): a stopped live bot sends no opening order; its
    // open position is only reduced or closed.
    // F1: a safety order's position read failed and the exchange stop closed
    // everything before the next pass. The zero is an exit, not an answer.
    #[test]
    fn a_position_that_left_while_an_order_was_pending_is_never_bought_back() {
        let tol = 0.0005;
        let fill = OpenFate::Filled(OrderFill { order_id: 1, avg_price: 100.0, executed_qty: 1.0 });
        assert!(left_while_pending(3.0, false, 0.0, tol, &OpenFate::NoOrder), "held 3, now flat");
        assert!(left_while_pending(-3.0, false, 0.0, tol, &OpenFate::Unsettled), "a short too");
        assert!(left_while_pending(0.0, false, 0.0, tol, &fill), "the first order filled and is gone again");
        assert!(!left_while_pending(3.0, true, 0.0, tol, &OpenFate::NoOrder), "the pending close ended flat");
        assert!(!left_while_pending(0.0, false, 0.0, tol, &OpenFate::NotFilled), "nothing was ever held");
        assert!(!left_while_pending(3.0, false, 5.0, tol, &OpenFate::NoOrder), "the order filled: adopted");
        // What adopting the zero would have sent.
        assert_eq!(plan_step(0.0, 3.0, LOT, 100.0, 5.0), Step::Open { long: true, qty: 3.0 });
        let fns = functions(&live_src());
        let body = &fns.iter().find(|(n, _)| n == "sync_bot").expect("sync_bot").1;
        assert!(body.find("settle_pending(").unwrap() < body.find("(real - st.synced_qty).abs() > tol").unwrap());
        assert!(body.contains("left_while_pending(held, closing, q, tol,"), "the read after sending too");
    }

    #[test]
    fn an_unanswered_opening_order_is_settled_by_its_client_id() {
        let gone = || Err(XErr::Rejected { code: -2013, msg: "Order does not exist.".into() });
        let state = |s: &str, fill| Ok(OrderState { status: s.into(), fill });
        let f = OrderFill { order_id: 9, avg_price: 100.0, executed_qty: 2.0 };
        assert_eq!(open_fate(state("FILLED", Some(f)), 0), OpenFate::Filled(f));
        assert_eq!(open_fate(state("EXPIRED", Some(f)), 0), OpenFate::Filled(f), "part of it filled");
        assert_eq!(open_fate(state("EXPIRED", None), 0), OpenFate::NotFilled);
        assert_eq!(open_fate(state("NEW", None), 0), OpenFate::Unsettled);
        assert_eq!(open_fate(gone(), 5_000), OpenFate::Unsettled, "it may still arrive");
        assert_eq!(open_fate(gone(), LATE_ORDER_MS), OpenFate::NotFilled);
        assert_eq!(open_fate(Err(XErr::RateLimited), LATE_ORDER_MS), OpenFate::Unsettled, "no answer is not a no");
        assert_eq!(open_fate(Err(XErr::RateLimited), LOOKUP_GIVE_UP_MS), OpenFate::NotFilled);
    }

    // F13: a safety order of 2 filled without an answer. Its row is written
    // when the position is adopted, so the cycle nets to zero at the close.
    #[test]
    fn an_adopted_quantity_is_booked_so_the_cycle_has_a_result() {
        let mut rows = vec![(4, 1.0, 100.0)];
        let diff = unbooked(1.0, 3.0, 0.0005).expect("2 without a fill");
        assert_eq!(diff, 2.0);
        assert_eq!(unbooked(3.0, 3.0, 0.0005), None);
        rows.push((4, -3.0, 110.0));
        assert_eq!(summarize(&rows).0, 0.0, "without the row the cycle never nets and has no result");
        rows.push((4, diff, 90.0));
        assert!((summarize(&rows).0 - 50.0).abs() < 1e-9);
        let t = |side, price, qty| UserTrade { id: 1, order_id: 1, side, price, qty, commission: 0.0, commission_asset: "USDT".into(), time: 1 };
        let trades = [t(Side::Buy, 90.0, 1.0), t(Side::Buy, 92.0, 1.0), t(Side::Sell, 200.0, 5.0)];
        assert_eq!(side_price(&trades, true), Some(91.0));
        assert_eq!(side_price(&trades[..2], false), None);
    }

    // F4: a flat bot whose old stop could not be cancelled, or whose order
    // has no answer, is not finished.
    #[test]
    fn a_bot_with_a_leftover_stop_is_still_visited_and_locked() {
        let base = LiveState::default();
        assert!(!needs_mirror(&base));
        let left = [
            LiveState { stop_algo_id: Some(7), ..base.clone() },
            LiveState { stale_stops: vec![7], ..base.clone() },
            LiveState { pending_check: true, ..base.clone() },
            LiveState { unprotected: true, ..base.clone() },
            LiveState { stop_sent: Some(StopSent { client_id: "x".into(), sent_ms: 1, trigger: 1.0 }), ..base.clone() },
        ];
        for st in &left {
            assert!(needs_mirror(st), "{st:?}");
            // F5: neither switched off nor on over it.
            assert_eq!(unsettled_refusal(st, false), Some("liveOffPending"), "{st:?}");
        }
        assert_eq!(unsettled_refusal(&base, false), None);
        assert_eq!(unsettled_refusal(&base, true), Some("liveCloseFirst"));
        assert_eq!(unsettled_refusal(&LiveState { synced_qty: 0.1, stale_stops: vec![7], ..base.clone() }, false), Some("liveCloseFirst"));
        // Every place that asks uses the one rule.
        let fns = functions(&live_src());
        for f in ["sync_all", "has_exposure", "owns_symbol", "live_ids", "locks_bot"] {
            let body = &fns.iter().find(|(n, _)| n == f).expect(f).1;
            assert!(body.contains("needs_mirror"), "{f}");
        }
    }

    // F4: a switched-off bot trades on paper; the visit must not mirror it.
    #[test]
    fn a_switched_off_bot_is_cleaned_up_and_never_mirrored() {
        let fns = functions(&live_src());
        let body = |n: &str| fns.iter().find(|(f, _)| f == n).expect("fn").1.clone();
        let sync = body("sync_bot");
        assert!(sync.find("if !st.enabled {").unwrap() < sync.find("plan_step(").unwrap());
        for order in ["open_market(", "reduce_market"] {
            assert!(!body("finish_off").contains(order), "{order}");
        }
        let off = LiveState::default();
        assert!(!holds_leftover(&LiveState { stale_stops: vec![7], ..off.clone() }, 1.0, 0.1), "the user's own position");
        assert!(holds_leftover(&LiveState { synced_qty: 1.0, ..off.clone() }, 1.0, 0.1));
        assert!(!holds_leftover(&LiveState { synced_qty: 1.0, ..off }, 0.0, 0.1));
    }

    // F5: an old stop that could not be cancelled stays on record.
    #[test]
    fn switching_off_cancels_every_stop_or_refuses() {
        let fake = FakeStops::new();
        fake.status.borrow_mut().insert(5, Ok("CANCELED".into()));
        fake.status.borrow_mut().insert(7, Ok("CANCELED".into()));
        let mut st = LiveState { enabled: true, stale_stops: vec![5], ..protected(7, 95.0) };
        st.synced_qty = 0.0;
        run(keep_stop(&fake, &mut st, 0.0, None, 0.0, 0.0, 1));
        assert_eq!(unsettled_refusal(&st, false), None, "{st:?}");
        let fake = FakeStops::new();
        fake.status.borrow_mut().insert(5, Err(XErr::NetworkUnavailable));
        fake.cancel_err.borrow_mut().insert(5, XErr::NetworkUnavailable);
        let mut st = LiveState { enabled: true, stale_stops: vec![5], ..LiveState::default() };
        run(keep_stop(&fake, &mut st, 0.0, None, 0.0, 0.0, 1));
        assert_eq!((st.stale_stops.clone(), unsettled_refusal(&st, false)), (vec![5], Some("liveOffPending")));
        let fns = functions(&live_src());
        let set = &fns.iter().find(|(n, _)| n == "strategy_set_live").expect("set").1;
        assert!(set.find("run_stop(").unwrap() < set.find("lmgr.disarm(").unwrap());
        assert!(set.find("unsettled_refusal(&cur").unwrap() < set.find("fresh_live_state(").unwrap());
    }

    // F8: the lock is taken per bot, and a stop that waits for it already
    // keeps further opening orders back.
    #[test]
    fn a_waiting_stop_holds_the_next_order_and_waits_for_one_bot_only() {
        let fns = functions(&live_src());
        let body = |n: &str| fns.iter().find(|(f, _)| f == n).expect("fn").1.clone();
        let all = body("sync_all");
        assert!(all.find("for id in ids").unwrap() < all.find("op_lock.lock()").unwrap());
        assert!(all.find("op_lock.lock()").unwrap() < all.rfind("needs_mirror(").unwrap(), "read again under the lock");
        let sync = body("sync_bot");
        let parts = sync.find("for part in parts").unwrap();
        assert!(sync[parts..].find("stop_requested(id)").unwrap() < sync[parts..].find("open_market(").unwrap());
        let mgr = StrategyManager::new();
        assert!(!mgr.stop_requested("a"));
        {
            let _one = mgr.request_stop(Some("a"));
            assert!(mgr.stop_requested("a") && !mgr.stop_requested("b"));
            let _all = mgr.request_stop(None);
            {
                let _again = mgr.request_stop(Some("a"));
            }
            assert!(mgr.stop_requested("a") && mgr.stop_requested("b"), "one command ending does not end another");
        }
        assert!(!mgr.stop_requested("a") && !mgr.stop_requested("b"));
    }

    #[test]
    fn the_new_state_fields_default_and_stay_out_of_an_untouched_state() {
        let v = serde_json::to_value(LiveState::default()).unwrap();
        for k in ["pendingClose", "pendingMs", "openSent", "stopSent", "prevStop", "exitUnreadSince"] {
            assert!(v.get(k).is_none(), "{k}");
        }
        let old: LiveState = serde_json::from_value(v).unwrap();
        assert_eq!(old, LiveState::default());
    }

    #[test]
    fn a_stopped_live_bot_sends_no_opens() {
        let open = Step::Open { long: true, qty: 0.01 };
        assert!(opens_allowed(true, None, 3));
        assert!(!opens_allowed(false, None, 3), "stopped");
        assert!(!opens_allowed(true, Some(3), 3), "started again inside a withheld cycle");
        assert!(opens_allowed(true, Some(3), 4), "the next cycle is normal");
        assert_eq!(filter_step(open.clone(), false, false, false), (Step::Withheld, true));
        assert_eq!(filter_step(Step::Wait, true, false, false), (Step::Withheld, false), "no cycle close for a stopped bot");
        for close in [Step::Flatten { long: true, qty: 0.02 }, Step::Reduce { long: true, qty: 0.01 }, Step::Nothing] {
            assert_eq!(filter_step(close.clone(), false, false, false), (close, false), "closes still go out");
        }
        assert_eq!(filter_step(open.clone(), false, true, false), (open.clone(), false));
        // F6: right after a too-small refusal, opens wait (not resent every pass).
        assert_eq!(filter_step(open, false, true, true), (Step::Withheld, false));
        assert!(is_min_size_rejection(&XErr::Rejected { code: -4164, msg: String::new() }));
        assert!(!is_min_size_rejection(&XErr::Rejected { code: -2019, msg: String::new() }));
    }

    // F1 (audit): BTCUSDT step 0.001 at 46,327.7, MIN_NOTIONAL 50. The old
    // pilot sized the first order at 1.1 x 50 = 55 USDT, which floors to
    // 0.001 BTC = 46.33 < 50: Wait, cycle closed, bot stopped, forever.
    #[test]
    fn the_btc_pilot_order_clears_the_minimum_and_the_cycle_lives() {
        use crate::exchange::providers::binance_rules::{fixtures, parse_symbol_rules};
        let rules = parse_symbol_rules(fixtures::FUT_7DEC, "BTCUSDT").unwrap();
        let px = fixtures::BTC_PRICE;
        let live_min = rules.live_min_order_usdt(px).unwrap();
        assert_eq!(live_min, 92.66);
        let min = rules.min_notional_with_margin();
        let mut cfg = super::super::strategy::commands::default_config(
            super::super::strategy::model::StrategyKind::Dca,
            "binance".into(),
            "BTCUSDT".into(),
        );
        // A budget the Live check passes (smallest order >= 92.66).
        let smallest_at_1000 = { cfg.budget = 1000.0; super::super::strategy::validate::smallest_order_notional(&cfg) };
        cfg.budget = (live_min / smallest_at_1000 * 1000.0 * 100.0).ceil() / 100.0;
        assert_eq!(below_symbol_minimum(&cfg, live_min, px), Ok(()));
        let smallest = super::super::strategy::validate::smallest_order_notional(&cfg);
        let f = pilot_factor(cfg.budget, f64::from(cfg.leverage), smallest, live_min);
        assert!(f < 1.0, "the pilot shrinks it: {f}");
        // The first order is the smallest one: its simulated quantity at px.
        let desired = smallest / px;
        let step = plan_step(0.0, desired * f, rules.lot, px, min);
        let Step::Open { qty, .. } = step else { panic!("{step:?}") };
        assert!(qty * px >= 50.0, "{} USDT", qty * px);
        assert_eq!(qty, 0.002);
        // The old x1.1 sizing: Wait (the bug).
        let old = (50.0 * 1.1 / smallest).max(100.0 / cfg.budget).min(1.0);
        assert_eq!(plan_step(0.0, desired * old, rules.lot, px, 50.0), Step::Wait);
        // Rounding below the minimum anyway (a pilot ratio from an older
        // state): the first order is resized, never the cycle closed.
        let sim = 0.004; // 185.31 USDT simulated
        assert_eq!(plan_step(0.0, sim * 0.25, rules.lot, px, min), Step::Wait);
        let bumped = first_order_factor(sim, px, live_min);
        assert!((bumped - 0.5).abs() < 1e-4, "{bumped}");
        assert_eq!(plan_step(0.0, sim * bumped, rules.lot, px, min), Step::Open { long: true, qty: 0.002 });
        assert_eq!(first_order_factor(0.001, px, live_min), 1.0, "capped at full size");
    }

    // Owner's testnet, 14 Dec 2026: DCA Long Classic on BTCUSDT, one paper
    // cycle, "Stop and close position", leverage 1x -> 3x, Live, Resume.
    // The mirror sized the first real cycle right (0.0011 BTC, about 52
    // USDT, against the simulated 878 USDT base order); what misled was the
    // panel: "3 cycles left at 100%" before the cycle, and screens showing
    // the simulated cycle as the bot's money.
    #[test]
    fn the_owner_s_first_live_cycle_after_a_closed_paper_cycle_gets_the_pilot() {
        use crate::exchange::providers::binance_rules::{fixtures, parse_symbol_rules};
        let rules = parse_symbol_rules(fixtures::FUT_7DEC, "BTCUSDT").unwrap();
        let px = 46_850.0;
        let live_min = rules.live_min_order_usdt(px).unwrap();
        let mut cfg = super::super::strategy::presets::dca_long_classic().config;
        cfg.symbol = "BTCUSDT".into();
        cfg.leverage = 3;
        // Rule L at 3x keeps two safety orders: base 3000 / (1 + 1 + 1.4).
        let smallest = super::super::strategy::validate::smallest_order_notional(&cfg);
        assert!((smallest - 3000.0 / 3.4).abs() < 1.0, "{smallest}");
        let f = pilot_factor(cfg.budget, 3.0, smallest, live_min);
        assert!(f > 0.0 && f < 0.2, "pilot ratio {f}");
        // The base order mirrored at that ratio: the smallest valid BTC order.
        let desired = smallest / px;
        let Step::Open { qty, .. } = plan_step(0.0, desired * f, rules.lot, px, rules.min_notional_with_margin()) else {
            panic!("the pilot's first order opens");
        };
        assert!(qty * px < 150.0 && qty * px >= rules.min_notional_with_margin(), "{} USDT", qty * px);

        // The Live switch after the closed paper cycle: a fresh state.
        let st = fresh_live_state(LiveState::default(), "BTCUSDT", "binance".into());
        assert_eq!((st.seq, st.order_n, st.pilot_cycles_left, st.cycle_factor), (0, 0, PILOT_CYCLES, 0.0));
        // Before Resume, and after the simulated cycle 2 opened but before
        // the mirror sized it: no ratio is shown (it was "100%").
        assert_eq!(pilot_display(&st, None), (3, None));
        assert_eq!(pilot_display(&st, Some(2)), (3, None));
        // The mirror's pass: seq 2 != 0, so the cycle gets the pilot ratio.
        let sized = LiveState { seq: 2, order_n: 1, cycle_factor: f, ..st.clone() };
        assert_eq!(pilot_display(&sized, Some(2)), (3, Some(f)));
        // Cycle 2 closed: this ratio is history, and the next cycle is the
        // second of three.
        assert_eq!(pilot_display(&sized, None), (2, None));
        // The last pilot cycle closed: nothing left, the next runs full size.
        let last = LiveState { pilot_cycles_left: 1, ..sized };
        assert_eq!(pilot_display(&last, None), (0, None));
    }

    #[test]
    fn the_live_view_never_shows_an_unsized_ratio_as_full_size() {
        let v = serde_json::to_value(pilot_display(&LiveState { pilot_cycles_left: 3, ..LiveState::default() }, None)).unwrap();
        assert_eq!(v, serde_json::json!([3, null]));
    }

    // Testnet 9 Dec: the app showed one stop price, Binance another. The
    // shown price is now the exchange's own: the place answer's trigger,
    // and the read-back every minute after.
    #[test]
    fn the_stop_shown_is_the_trigger_the_exchange_holds() {
        let fake = FakeStops::new();
        let mut st = LiveState { enabled: true, synced_qty: 0.0011, ..LiveState::default() };
        run(keep_stop(&fake, &mut st, 0.0011, Some(42724.44), 50000.0, 0.1, 1_000));
        assert_eq!((st.stop_algo_id, st.stop_px, st.stop_confirmed), (Some(101), Some(42724.4), true));
        // An answer without a trigger: the sent price, marked unconfirmed,
        // until the read-back a minute later confirms it.
        let fake = FakeStops::new();
        fake.silent_answer.set(true);
        let mut st = LiveState { enabled: true, synced_qty: 0.0011, ..LiveState::default() };
        run(keep_stop(&fake, &mut st, 0.0011, Some(42724.4), 50000.0, 0.1, 1_000));
        assert_eq!((st.stop_px, st.stop_confirmed), (Some(42724.4), false));
        run(keep_stop(&fake, &mut st, 0.0011, Some(42724.4), 50000.0, 0.1, 1_000 + STOP_CHECK_MS));
        assert_eq!((st.stop_px, st.stop_confirmed), (Some(42724.4), true));
        // The exchange holds another trigger than the app believed: it is
        // shown, and moved to the cycle's level.
        let fake = FakeStops::new();
        fake.status.borrow_mut().insert(7, Ok("NEW".into()));
        fake.held.borrow_mut().insert(7, 42754.3);
        let mut st = protected(7, 42724.4);
        run(keep_stop(&fake, &mut st, 0.0011, Some(42724.4), 50000.0, 0.1, STOP_CHECK_MS));
        assert_eq!(fake.calls(), vec!["status 7", "place true 42724.4", "cancel 7"]);
        assert_eq!((st.stop_algo_id, st.stop_px, st.stop_confirmed), (Some(101), Some(42724.4), true));
    }
}
