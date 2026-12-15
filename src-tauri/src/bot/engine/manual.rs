//! Helpers of the manual entry, shared by "New trade" (user_trade.rs) and
//! the user-driven bots (user_entry.rs): the paper-only refusal, the refusal
//! code a skip becomes, and the outcome figures a preview shows.
//!
//! "Take this signal now" (Execute on the Signals page) was removed in
//! 0.3.24 with the signals; its preview and open lived here.
//! Desktop only: the bot farm never compiles this file.

use super::super::model::{OpenPosition, FUTURES_FEE_RATE, SPOT_FEE_RATE};
use super::pnl;

/// Refusal: the bot trades real money. Manual entries are paper only.
pub const PAPER_ONLY: &str = "manualTakePaperOnly";

/// A refusal as the command returns it: `key` or `key|detail`.
pub fn skip_code(skip: &super::precheck::Skip) -> String {
    match &skip.detail {
        Some(d) => format!("{}|{d}", skip.key),
        None => skip.key.to_string(),
    }
}

/// Loss at the stop, gain at the target and both fees for `pos`, in USDT,
/// on the book's own NET PnL formula.
pub fn outcome_usdt(pos: &OpenPosition) -> (f64, f64, f64) {
    let at = |price: f64| pos.capital * pnl::unrealized_net_pnl_pct(pos, price) / 100.0;
    let fee_rate = if pos.bot_kind.uses_futures_market() { FUTURES_FEE_RATE } else { SPOT_FEE_RATE };
    let notional = pos.capital * super::sizing::leverage_of(pos);
    (at(pos.sl), at(pos.tp), 2.0 * fee_rate * notional)
}

/// Reward:risk of `entry` against `target` and `stop` (0 when the risk is 0).
pub fn reward_risk(entry: f64, target: f64, stop: f64) -> f64 {
    let risk = (entry - stop).abs();
    if risk > 0.0 && risk.is_finite() {
        (target - entry).abs() / risk
    } else {
        0.0
    }
}
