//! PnL formulas shared by the close decision and the trade record, so the
//! max-loss cap and the recorded trade can never disagree.
//!
//! A banked partial makes the trade two legs:
//! realised = partial_fraction·leg1 + (1 − partial_fraction)·leg2.
//! Fees are linear in notional, so blending per-leg NET figures is exact.

use crate::signal::model::Direction;

use super::super::model::{OpenPosition, FUTURES_FEE_RATE, SPOT_FEE_RATE};

/// The old flat costs, in % of the UNLEVERED move: 0.10 round trip and
/// 0.02 funding. They were Sentinel's ledger costs ("ledger parity"); the
/// signal bots are retired, so they no longer bind. They stay only for the
/// retired signal rows and their recalculation (`unlevered_net_pct`), so
/// those rows read as they were booked. TradingView and Pine paper closes
/// use the holding-time costs below (`held_unlevered_net_pct`).
pub const LEDGER_ROUND_TRIP_PCT: f64 = 0.10;
pub const LEDGER_FUNDING_PCT: f64 = 0.02;

/// Funding over a paper position's hold (TradingView / Pine paper, 8 Dec
/// 2026): the sum of the funding rates settled while it was open, read from
/// the same public source the DCA / Grid paper engine uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HoldFunding {
    /// Sum of the rates settled during the hold (fractions; a long pays a
    /// positive rate, a short receives it).
    Known(f64),
    /// The funding history could not be read: charged 0 and flagged.
    Missing,
    /// Spot: no funding exists.
    NotApplicable,
}

fn fee_rate_of(pos: &OpenPosition) -> f64 {
    if pos.bot_kind.uses_futures_market() {
        FUTURES_FEE_RATE
    } else {
        SPOT_FEE_RATE
    }
}

/// Funding the position paid over its hold, % of capital (positive = paid):
/// direction x rate sum x leveraged notional.
pub fn funding_paid_pct(pos: &OpenPosition, rate_sum: f64) -> f64 {
    let sign = if is_long(pos) { 1.0 } else { -1.0 };
    sign * rate_sum * super::sizing::leverage_of(pos) * 100.0
}

/// Unlevered net move by holding time: the blended move minus taker fees on
/// both market fills, minus the funding actually settled over the hold (a
/// long pays a positive rate, a short receives it). Missing funding counts
/// 0 here and is flagged on the record.
pub fn held_unlevered_net_pct(pos: &OpenPosition, exit: f64, funding: HoldFunding) -> f64 {
    let funding_pct = match funding {
        HoldFunding::Known(rate_sum) => {
            let sign = if is_long(pos) { 1.0 } else { -1.0 };
            sign * rate_sum * 100.0
        }
        HoldFunding::Missing | HoldFunding::NotApplicable => 0.0,
    };
    blended_move_pct(pos, exit) - 2.0 * fee_rate_of(pos) * 100.0 - funding_pct
}

fn is_long(pos: &OpenPosition) -> bool {
    pos.direction == Direction::Long
}

/// Unlevered price move in % from the fill entry, favourable positive.
fn move_pct(pos: &OpenPosition, price: f64) -> f64 {
    if pos.entry <= 0.0 {
        return 0.0;
    }
    let raw = (price - pos.entry) / pos.entry * 100.0;
    if is_long(pos) {
        raw
    } else {
        -raw
    }
}

/// Partial-blended unlevered move %: the banked leg at its fraction, the
/// remainder at `price`.
pub fn blended_move_pct(pos: &OpenPosition, price: f64) -> f64 {
    let f = pos.partial_fraction.clamp(0.0, 1.0);
    let leg1 = pos.partial_price.map(|p| move_pct(pos, p)).unwrap_or(0.0);
    f * leg1 + (1.0 - f) * move_pct(pos, price)
}

/// User-facing NET PnL % of capital: leveraged blended move minus both taker
/// fees on the leveraged notional (the existing desk fee model). The leverage
/// is the SIZED one (notional / capital), so in risk mode this is the real
/// share of capital; in fixed mode it equals the configured leverage exactly.
pub fn unrealized_net_pnl_pct(pos: &OpenPosition, price: f64) -> f64 {
    let lev = super::sizing::leverage_of(pos);
    let fee_rate = if pos.bot_kind.uses_futures_market() {
        FUTURES_FEE_RATE
    } else {
        SPOT_FEE_RATE
    };
    let raw = blended_move_pct(pos, price) * lev - 2.0 * fee_rate * lev * 100.0;
    // An isolated futures position can never lose more than its margin: the
    // exchange liquidates it first. Without this floor a paper stop gapped
    // through (or a pre-gate 20x / 7% stop) booked −140% of capital.
    match super::sizing::isolated_margin_pct(pos) {
        Some(margin) => raw.max(-margin),
        None => raw,
    }
}

/// A liquidation loses the whole isolated margin (what is left of it at the
/// liquidation price goes to the exchange's insurance fund).
pub fn liquidation_pnl_pct(pos: &OpenPosition) -> f64 {
    super::sizing::isolated_margin_pct(pos).map_or(-100.0, |margin| -margin)
}

/// The retired signal bots' figure: unlevered blended move − 0.10 round
/// trip − 0.02 funding (a long pays it, a short receives it), Sentinel's
/// flat ledger costs. Kept for those rows; new TV / Pine paper closes use
/// `held_unlevered_net_pct`.
pub fn unlevered_net_pct(pos: &OpenPosition, exit: f64) -> f64 {
    let funding = if is_long(pos) {
        LEDGER_FUNDING_PCT
    } else {
        -LEDGER_FUNDING_PCT
    };
    blended_move_pct(pos, exit) - LEDGER_ROUND_TRIP_PCT - funding
}

/// True when the unrealized net loss reaches the user's cap (`cap_pct` is
/// positive, e.g. 2.0 = "close at −2%"). Non-positive caps are ignored.
pub fn breaches_cap(pos: &OpenPosition, price: f64, cap_pct: f64) -> bool {
    cap_pct > 0.0 && unrealized_net_pnl_pct(pos, price) <= -cap_pct
}
