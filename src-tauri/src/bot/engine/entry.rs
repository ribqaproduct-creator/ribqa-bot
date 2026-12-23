//! Entry planning on the desktop's managers: a request through the gates
//! (cheap, pure) → fill model (live price) → network prechecks. New trade
//! and the TradingView / Pine entries plan here (`prepare_entry`).
//!
//! The signal bots' automatic open phase, which ran every buffered signal
//! through this for each running bot, was removed in 0.3.24 with the
//! signals. A skip is judged only on a FINAL outcome (see
//! `precheck::is_final`).

use tauri::{AppHandle, Manager};

use crate::exchange::ExchangeManager;
use crate::market::model::DepthMarket;
use crate::market::MarketManager;
use crate::membership::MembershipManager;
use crate::risk::RiskManager;
use crate::signal::model::Signal;

use super::super::model::{BotConfig, BotKind};
use super::super::BotManager;
use super::btc_break::BtcRegime;
use super::pipeline::{self, EntryFeeds};
use super::precheck::Skip;
use super::live_price;

// The sequence itself is `pipeline.rs` (shared with the headless bot farm);
// this file supplies the desktop's managers as its data source.
pub use super::pipeline::Prepared;
#[cfg(test)]
pub use super::pipeline::market_mismatch;

// The pure decisions live in `entry_rules.rs` (shared with the headless paper
// runner); re-exported so every existing `entry::` path keeps working (some
// only from the tests, hence the allow).
#[allow(unused_imports)]
pub use super::entry_rules::{
    finish_position, new_position, plan_entry, pre_price_gate, price_gate, EntryMode, GateInput, PlannedEntry,
};

/// The desktop's managers as the entry pipeline's data source. The Sentinel
/// session token is read at most once per entry, at the first feed that
/// needs it (funding or depth), as the precheck always did.
struct DeskFeeds<'a> {
    exchange: &'a ExchangeManager,
    membership: &'a MembershipManager,
    market: &'a MarketManager,
    bots: &'a BotManager,
    token: tokio::sync::OnceCell<Option<String>>,
}

impl DeskFeeds<'_> {
    /// Both market feeds sit behind the API's session check, so no token
    /// means no data at all -- the same condition as an unreachable feed.
    async fn token(&self) -> Option<&str> {
        self.token
            .get_or_init(|| self.membership.fresh_access_token())
            .await
            .as_deref()
    }
}

impl EntryFeeds for DeskFeeds<'_> {
    // No Sentinel signal stream since v0.4: nothing voids or vetoes an
    // entry from the server, and no pending list says whether a signal is
    // still open. The same answers the never-connected stream gave.
    fn is_invalidated(&self, _signal_id: &str) -> bool {
        false
    }
    fn is_regime_vetoed(&self, _signal_id: &str) -> bool {
        false
    }
    fn open_status(&self, _sig: &Signal, _now_ms: u64) -> crate::signal::model::OpenStatus {
        crate::signal::model::OpenStatus::Unknown
    }
    fn futures_supported(&self, exchange_id: &str) -> bool {
        self.exchange.supports_futures(exchange_id)
    }
    fn membership_active(&self) -> bool {
        self.membership.view().active
    }
    fn market_data_session(&self) -> bool {
        self.membership.access_token().is_some()
    }
    fn open_count_for(&self, kind: BotKind) -> usize {
        self.bots.open_count_for(kind)
    }
    async fn live_price(&self, exchange_id: &str, symbol: &str, kind: BotKind) -> Option<f64> {
        live_price(self.exchange, exchange_id, symbol, kind).await
    }
    async fn funding(&self, symbol: &str) -> Result<Option<f64>, ()> {
        let base = self.membership.base_url();
        match self.token().await {
            Some(token) => self
                .market
                .funding_for(&base, token, symbol)
                .await
                .map(|rate| rate.map(|r| r.rate))
                .map_err(|_| ()),
            None => Err(()),
        }
    }
    async fn depth(&self, symbol: &str, market: DepthMarket) -> Result<(f64, f64), ()> {
        let base = self.membership.base_url();
        match self.token().await {
            Some(token) => self
                .market
                .depth(&base, token, symbol, market)
                .await
                .map(|d| (d.bid_depth_usd, d.ask_depth_usd))
                .map_err(|_| ()),
            None => Err(()),
        }
    }
}

/// Everything between a buffered signal and its opening, shared by the
/// bot's loop (`EntryMode::Auto`) and the user's manual entry
/// (`EntryMode::Manual`, see manual.rs): market fit → pre-price gate → live
/// price → fill model, take-profit, sizing, liquidation gate → exchange
/// minimum → the §5.4 prechecks (membership, validity, Sentinel status,
/// funding, depth, risk budget). Ok(None) = the fill model waits (Auto
/// only: a manual entry fills at the live price inside the stop–target band).
/// `holds_market` is the caller's held-market rule.
pub async fn prepare_entry(
    app: &AppHandle,
    cfg: &BotConfig,
    sig: &Signal,
    regime: BtcRegime,
    mode: EntryMode,
    holds_market: bool,
    now: u64,
) -> Result<Option<Prepared>, Skip> {
    let risk = app.state::<RiskManager>();
    let (limits, balance) = (risk.limits(), risk.balance());
    let feeds = DeskFeeds {
        exchange: &app.state::<ExchangeManager>(),
        membership: &app.state::<MembershipManager>(),
        market: &app.state::<MarketManager>(),
        bots: &app.state::<BotManager>(),
        token: tokio::sync::OnceCell::new(),
    };
    pipeline::prepare_entry_with(&feeds, cfg, sig, regime, mode, holds_market, &limits, balance, now).await
}

/// The risk level's position limit applies per signal bot: Spot, Futures and
/// Pump are separate categories, so Spot holding 5
/// must not stop Futures. judge_budget's "global" ceiling therefore counts
/// this bot only here (the bot farm runs each bot as its own account).
#[cfg(test)]
pub(crate) fn signal_bot_budget(bots: &BotManager, kind: BotKind, balance: f64, notional: f64) -> super::precheck::Budget {
    pipeline::signal_bot_budget(bots.open_count_for(kind), balance, notional)
}

