//! The plan of an entry whose levels come from the user: a TradingView alert
//! (`tv_trade`) or the Pine bot's script (`pinebot`), both through
//! `user_entry::open`.
//!
//! No new pipeline: the request becomes a synthetic `Signal` (entry = live
//! price, the user's take-profit as its single target, the user's stop as its
//! stop) and goes through `entry::prepare_entry` in `EntryMode::Manual`. The
//! fill, sizing, liquidation gate, exchange minimum, membership, funding,
//! depth and risk-budget checks, management, P&L, history and alerts are
//! therefore the existing code. The position is flagged `manual`, so its
//! trade lands in `manual_trades` and History labels it.
//!
//! Kept apart from Sentinel's signals: its id carries `ID_PREFIX`, which the
//! precheck reads to skip the "has Sentinel resolved it" lookup (it was never
//! published) and the UI reads to label the trade as the user's own.
//!
//! "New trade", a form that opened one position on a signal bot, was removed
//! in 0.4.3: those bots were retired in 0.3.24. Positions it opened are
//! managed and closed as before.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::exchange::ExchangeManager;
use crate::risk::RiskManager;
use crate::signal::model::{Direction, Signal};

use super::super::model::{
    BotConfig, BotKind, OpenPosition, SizingMode, TakeProfitTarget, TradeMode, EXCHANGE_MIN_ORDER_USDT, FUTURES_FEE_RATE,
    SPOT_FEE_RATE,
};
use super::super::BotManager;
use super::entry::{self, EntryMode, Prepared};
use super::manual::{reward_risk, skip_code};
use super::{entry_rules, live_price, now_ms, precheck};

/// Every synthetic signal id starts with this; Sentinel's ids never do.
pub use super::entry_rules::USER_TRADE_ID_PREFIX as ID_PREFIX;
/// The synthetic signal's `mode`.
pub const MODE: &str = "manual";
/// How long the synthetic signal counts as valid for the entry gates. The
/// open position has no time limit (`horizon_ms` = 0): it exits at the
/// user's take-profit or stop (or by hand, or the bot's loss cap).
const ENTRY_VALID_MS: u64 = 60 * 60 * 1000;

// Refusal codes (besides the skip keys the shared pipeline returns).
/// The Pump bot (or any bot other than Futures / Spot).
pub const BOT_KIND: &str = "tradeBotKind";
/// Not a USDT pair in plain letters and digits.
pub const SYMBOL_INVALID: &str = "tradeSymbolInvalid";
/// Not on the exchange's tradable list for the bot's market.
pub const SYMBOL_NOT_LISTED: &str = "tradeSymbolNotListed";
/// Take-profit or stop missing, zero, negative or not a number.
pub const LEVELS_INVALID: &str = "tradeLevelsInvalid";
/// Size not a positive number.
pub const SIZE_INVALID: &str = "tradeSizeInvalid";
/// Take-profit not beyond the live price in the trade's direction.
pub const TARGET_WRONG_SIDE: &str = "tradeTargetWrongSide";
/// Stop not on the losing side of the live price.
pub const STOP_WRONG_SIDE: &str = "tradeStopWrongSide";
/// Stop closer than both fees: the stop would lose about the fees alone.
pub const STOP_INSIDE_FEES: &str = "tradeStopInsideFees";
/// Take-profit closer than both fees: reaching it books a loss.
pub const TARGET_INSIDE_FEES: &str = "tradeTargetInsideFees";
/// A Live trade asked of a Paper bot.
pub const BOT_IS_PAPER: &str = "tradeBotIsPaper";
/// Real money only on the Futures bot (the order path is futures only).
pub const LIVE_FUTURES_ONLY: &str = "liveFuturesBinanceOnly";

/// Whether `id` names a trade the user set up by hand, not a Sentinel
/// signal (defined with the pure entry rules, which the precheck reads).
pub use super::entry_rules::is_user_trade_id;

/// One entry the user's alert or script asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct TradeRequest {
    pub kind: BotKind,
    pub symbol: String,
    pub direction: Direction,
    /// USDT notional; None = the bot's own sizing (fixed or risk).
    pub notional_usdt: Option<f64>,
    pub take_profit: f64,
    pub stop_loss: f64,
    /// The bot's own mode.
    pub mode: TradeMode,
}

/// A take-profit or stop as an alert gave it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum Level {
    Price(f64),
    /// Positive distance from the reference price, in percent.
    Pct(f64),
}

/// Take-profit and stop as prices from `price` for percents.
///
/// Long:  tp = price × (1 + tp_pct/100), sl = price × (1 − sl_pct/100).
/// Short: tp = price × (1 − tp_pct/100), sl = price × (1 + sl_pct/100).
pub fn resolve_levels(direction: Direction, price: f64, tp: Level, sl: Level) -> (f64, f64) {
    let up = |pct: f64| price * (1.0 + pct / 100.0);
    let down = |pct: f64| price * (1.0 - pct / 100.0);
    let tp = match (tp, direction) {
        (Level::Price(p), _) => p,
        (Level::Pct(p), Direction::Long) => up(p),
        (Level::Pct(p), Direction::Short) => down(p),
    };
    let sl = match (sl, direction) {
        (Level::Price(p), _) => p,
        (Level::Pct(p), Direction::Long) => down(p),
        (Level::Pct(p), Direction::Short) => up(p),
    };
    (tp, sl)
}

/// `BTCUSDT` from " btcusdt ": upper case, a USDT pair of letters and digits.
pub fn normalize_symbol(raw: &str) -> Result<String, String> {
    let s = raw.trim().to_ascii_uppercase();
    let ok = s.len() > 4 && s.ends_with("USDT") && s.chars().all(|c| c.is_ascii_alphanumeric());
    if ok {
        Ok(s)
    } else {
        Err(SYMBOL_INVALID.to_string())
    }
}

/// Both taker fees as a fraction of notional on `kind`'s market.
pub fn round_trip_fee(kind: BotKind) -> f64 {
    2.0 * if kind.uses_futures_market() { FUTURES_FEE_RATE } else { SPOT_FEE_RATE }
}

/// The levels against the live `price`: the take-profit beyond it and the
/// stop behind it in the trade's direction, each farther away than both fees
/// (`fee_frac`, a fraction of notional). Details are the distance needed.
pub fn level_refusal(direction: Direction, price: f64, take_profit: f64, stop: f64, fee_frac: f64) -> Result<(), String> {
    let (tp_ok, sl_ok) = match direction {
        Direction::Long => (take_profit > price, stop < price),
        Direction::Short => (take_profit < price, stop > price),
    };
    if !tp_ok {
        return Err(TARGET_WRONG_SIDE.to_string());
    }
    if !sl_ok {
        return Err(STOP_WRONG_SIDE.to_string());
    }
    let need = format!("{:.2}%", fee_frac * 100.0);
    if (price - stop).abs() / price <= fee_frac {
        return Err(format!("{STOP_INSIDE_FEES}|{need}"));
    }
    if (take_profit - price).abs() / price <= fee_frac {
        return Err(format!("{TARGET_INSIDE_FEES}|{need}"));
    }
    Ok(())
}

/// The bot's config as this one trade uses it: the take-profit is the
/// user's own level (TP1 of the synthetic signal, no custom % or per-symbol
/// override moves it), and a set USDT size is fixed sizing at the bot's
/// risk-clamped leverage (`leverage_cap`), margin = notional / leverage.
pub fn trade_config(cfg: &BotConfig, req: &TradeRequest, leverage_cap: u8) -> BotConfig {
    let mut c = cfg.clone();
    c.take_profit = TakeProfitTarget::Tp1;
    c.take_profit_overrides.clear();
    if let Some(n) = req.notional_usdt {
        c.sizing = SizingMode::Fixed;
        c.capital = n / f64::from(leverage_cap.max(1));
    }
    c
}

/// An id as "New trade" gave it before 0.4.3 (`manual-<ms>-<8 hex>`): open
/// and closed positions with such an id are still in users' books.
#[cfg(test)]
pub fn new_id(now_ms: u64, seq: u32) -> String {
    format!("{ID_PREFIX}{now_ms}-{seq:08x}")
}

/// UTC RFC3339 with millis ("2026-10-16T09:30:00.123Z") of UNIX `ms`.
pub fn rfc3339_utc(ms: u64) -> String {
    let secs = ms / 1000;
    let days = (secs / 86_400) as i64;
    let sod = secs % 86_400;
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        sod / 3600,
        (sod / 60) % 60,
        sod % 60,
        ms % 1000
    )
}

/// The synthetic signal for `req` at the live `price`: entry = price, the
/// user's take-profit as the single target, the user's stop. No timeframe,
/// no confluence, no management plan (no breakeven or partial: the user's
/// two levels are the whole plan).
pub fn synthetic_signal(req: &TradeRequest, symbol: &str, price: f64, now_ms: u64, id: String) -> Signal {
    Signal {
        id,
        symbol: symbol.to_string(),
        timeframe: None,
        market_type: Some(if req.kind.uses_futures_market() { "futures" } else { "spot" }.to_string()),
        direction: req.direction,
        mode: MODE.to_string(),
        entry: price,
        tp: vec![req.take_profit],
        sl: req.stop_loss,
        confidence: 0.0,
        regime: None,
        confluence: Vec::new(),
        combo: None,
        rr: reward_risk(price, req.take_profit, req.stop_loss),
        investment_score: None,
        regenerated: false,
        regenerated_at: None,
        management_plan: None,
        instrumentation: None,
        expires_at: rfc3339_utc(now_ms + ENTRY_VALID_MS),
        created_at: rfc3339_utc(now_ms),
    }
}

/// The open position as the book keeps it: manual, and no time limit.
pub fn mark_user_position(pos: &mut OpenPosition) {
    pos.manual = true;
    pos.horizon_ms = 0;
}

/// The pre-network checks of an alert entry on the TradingView bot, or of a
/// script entry on the Pine bot (pure): a saved config, the daily stop, a
/// valid config, the bot of the request's kind,
/// the symbol, the levels, the size, and no position of this bot on it.
pub fn alert_refusal(cfg: Option<&BotConfig>, tripped: bool, req: &TradeRequest, held: bool) -> Result<String, String> {
    // The TradingView bot's codes, or the Pine bot's for a Pine entry.
    let codes = super::user_entry::codes(req.kind);
    let Some(cfg) = cfg else {
        return Err(codes.bot_required.to_string());
    };
    if tripped {
        return Err("botDailyLossTripped".to_string());
    }
    cfg.validate()?;
    if !req.kind.is_user_driven() || cfg.kind != req.kind {
        return Err(BOT_KIND.to_string());
    }
    let symbol = normalize_symbol(&req.symbol)?;
    let level_ok = |v: f64| v.is_finite() && v > 0.0;
    if !(level_ok(req.take_profit) && level_ok(req.stop_loss)) {
        return Err(LEVELS_INVALID.to_string());
    }
    match req.notional_usdt {
        Some(n) if n.is_finite() && n >= EXCHANGE_MIN_ORDER_USDT => {}
        Some(n) if n.is_finite() && n > 0.0 => return Err(format!("belowExchangeMinimum|{n:.2}")),
        _ => return Err(SIZE_INVALID.to_string()),
    }
    if held {
        return Err(codes.already_open.to_string());
    }
    Ok(symbol)
}

/// The paper position the request would open now, or the refusal code (`key`
/// or `key|detail`). `id`: the synthetic id, derived from the relay event or
/// the bar, so a lost order can be looked up by its client id.
pub(crate) async fn plan(app: &AppHandle, req: &TradeRequest, id: &str) -> Result<OpenPosition, String> {
    let bots = app.state::<BotManager>();
    let cfg = bots.config_for(req.kind);
    let held = bots.holds_symbol(req.kind, req.symbol.trim());
    let symbol = alert_refusal(cfg.as_ref(), bots.kill_switch_tripped(), req, held)?;
    let Some(cfg) = cfg else {
        return Err("botNotConfigured".to_string());
    };
    let exchange = app.state::<ExchangeManager>();
    // The list the strategy form's symbol picker reads; empty when the
    // exchange has none to give (then the live quote decides).
    let listed = exchange.symbols(&cfg.exchange_id, req.kind.uses_futures_market()).await;
    if !listed.is_empty() && !listed.iter().any(|s| s.eq_ignore_ascii_case(&symbol)) {
        return Err(SYMBOL_NOT_LISTED.to_string());
    }
    let price = live_price(&exchange, &cfg.exchange_id, &symbol, req.kind)
        .await
        .filter(|p| p.is_finite() && *p > 0.0)
        .ok_or_else(|| "priceUnavailable".to_string())?;
    level_refusal(req.direction, price, req.take_profit, req.stop_loss, round_trip_fee(req.kind))?;
    let leverage = precheck::effective_leverage(&cfg, &app.state::<RiskManager>().limits());
    let tcfg = trade_config(&cfg, req, leverage);
    let now = now_ms();
    let sig = synthetic_signal(req, &symbol, price, now, id.to_string());
    let Prepared { plan, ctx } = entry::prepare_entry(app, &tcfg, &sig, bots.btc_regime(), EntryMode::Manual, held, now)
        .await
        .map_err(|s| skip_code(&s))?
        // A manual entry never waits (`entry_rules::plan_entry_in`).
        .ok_or_else(|| "priceUnavailable".to_string())?;
    let mut pos = entry_rules::finish_position(&tcfg, &sig, plan.price, &plan.tp, &plan, now, &ctx);
    mark_user_position(&mut pos);
    Ok(pos)
}
