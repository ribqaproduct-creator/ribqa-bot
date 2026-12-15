//! Strategy-bot caps, kept out of the shared `risk/model.rs` on purpose (the
//! bot farm mounts that file). Pure; the risk level enters as its table
//! values so this file never imports the risk module.

use serde::{Deserialize, Serialize};

/// No venue inside this subtree trades real money (the real-money mirror is
/// `bot::strategy_live`). Any live venue adapter here must also pass this
/// constant; flipping it is a release decision, never a setting.
pub const STRATEGY_LIVE_ALLOWED: bool = false;

/// Strategy bots per install (paper).
pub const MAX_STRATEGY_BOTS: usize = 10;
pub const MAX_DCA_SO: u8 = 25;
pub const MAX_GRID_LEVELS: u16 = 100;
pub const MIN_GRID_LEVELS: u16 = 2;
pub const MAX_NAME_CHARS: usize = 40;

/// Per-bot drawdown stop offered by default in the form, % of budget.
pub const DEFAULT_BOT_DD_STOP_PCT: f64 = 25.0;
/// Portfolio breaker: all strategy equity this % below its peak closes all.
pub const PORTFOLIO_DD_STOP_PCT: f64 = 15.0;

/// The app's own smallest order (5 USDT, Binance's most common minimum).
/// Every order of the ladder or grid must clear it. Since 8 Dec 2026 paper
/// and backtest apply the symbol's own minimum (`SymbolMinimum`) when its
/// rules can be read: BTCUSDT futures takes nothing under 0.002 BTC (92.66
/// USDT on 7 Dec 2026). This flat floor is then only the FALLBACK, used
/// when the rules could not be read, and it is labelled so.
pub const MIN_ORDER_NOTIONAL: f64 = 5.0;

/// A symbol's order-size rules as paper and backtest apply them: LOT_SIZE
/// step and minQty, and MIN_NOTIONAL (USDT). Read from the shared
/// exchangeInfo cache by the caller; this file stays pure (the bot farm
/// mounts it).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SymbolMinimum {
    pub min_qty: f64,
    pub step: f64,
    pub min_notional: f64,
}

/// The smallest order (USDT notional) on a symbol at `price`: the smallest
/// quantity on the lot step that is at least `min_qty` and whose notional
/// reaches `min_notional`, rounded up to the cent. The one copy of this
/// math: `binance_rules::min_order_usdt` delegates here. None without a
/// usable price or step.
pub fn min_order_usdt(min_qty: f64, step: f64, min_notional: f64, price: f64) -> Option<f64> {
    if !(price.is_finite() && price > 0.0 && step.is_finite() && step > 0.0) {
        return None;
    }
    let by_notional = if min_notional > 0.0 { min_notional / price } else { 0.0 };
    let need = min_qty.max(by_notional).max(step);
    let qty = ((need / step) - 1e-9).ceil() * step;
    Some(((qty * price) * 100.0 - 1e-6).ceil() / 100.0)
}

impl SymbolMinimum {
    /// The symbol's smallest order at `price`, never below the app's own
    /// 5 USDT floor (the save refuses anything under it).
    pub fn floor_at(&self, price: f64) -> f64 {
        min_order_usdt(self.min_qty, self.step, self.min_notional, price)
            .map_or(MIN_ORDER_NOTIONAL, |m| m.max(MIN_ORDER_NOTIONAL))
    }
}

/// The smallest-order floor at `price`: the symbol's own minimum when its
/// rules are known, else the 5 USDT fallback.
pub fn order_floor(rules: Option<&SymbolMinimum>, price: f64) -> f64 {
    rules.map_or(MIN_ORDER_NOTIONAL, |r| r.floor_at(price))
}

/// `qty` rounded DOWN to the lot step (paper and backtest fill whole steps,
/// as the exchange does). `None` = no step known: unchanged.
pub fn floor_to_step(qty: f64, step: Option<f64>) -> f64 {
    match step.filter(|s| s.is_finite() && *s > 0.0) {
        Some(s) => ((qty / s) + 1e-9).floor() * s,
        None => qty,
    }
}

/// Price feed older than this holds fills and new cycles.
pub const PRICE_STALE_MS: u64 = 3 * 60_000;

/// Level index 0..=4 (Cautious..Greedy) -> share of the declared balance
/// all strategy budgets together may reserve, %.
pub const STRATEGY_BUDGET_CAP_PCT: [f64; 5] = [20.0, 30.0, 40.0, 60.0, 80.0];

/// Budget cap for a level index (out of range -> the strictest).
pub fn budget_cap_pct(level_index: usize) -> f64 {
    STRATEGY_BUDGET_CAP_PCT
        .get(level_index)
        .copied()
        .unwrap_or(STRATEGY_BUDGET_CAP_PCT[0])
}

/// Leverage ceiling: the risk level's max leverage; spot is always 1.
pub fn leverage_ceiling(level_max_leverage: u8, spot: bool) -> u8 {
    if spot {
        1
    } else {
        level_max_leverage.max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strategy_live_is_structurally_off() {
        // The test exists so flipping the constant is a reviewed decision.
        const _: () = assert!(!STRATEGY_LIVE_ALLOWED);
    }

    #[test]
    fn btc_minimum_counts_the_step_and_qty_floors_to_it() {
        // BTCUSDT futures, 7 Dec 2026: step 0.001, minQty 0.001, MIN_NOTIONAL 50.
        let btc = SymbolMinimum { min_qty: 0.001, step: 0.001, min_notional: 50.0 };
        assert!((btc.floor_at(46_327.7) - 92.66).abs() < 1e-9);
        assert_eq!(order_floor(None, 46_327.7), MIN_ORDER_NOTIONAL);
        assert!((floor_to_step(0.0029, Some(0.001)) - 0.002).abs() < 1e-12);
        assert!((floor_to_step(0.003, Some(0.001)) - 0.003).abs() < 1e-12);
        assert_eq!(floor_to_step(0.0029, None), 0.0029);
        // A symbol whose minimum is under the app's own floor keeps 5 USDT.
        let doge = SymbolMinimum { min_qty: 1.0, step: 1.0, min_notional: 1.0 };
        assert_eq!(doge.floor_at(0.1), MIN_ORDER_NOTIONAL);
    }

    #[test]
    fn caps_by_level() {
        assert_eq!(budget_cap_pct(0), 20.0);
        assert_eq!(budget_cap_pct(4), 80.0);
        assert_eq!(budget_cap_pct(9), 20.0);
        assert_eq!(leverage_ceiling(20, true), 1);
        assert_eq!(leverage_ceiling(5, false), 5);
    }
}
