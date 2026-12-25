//! Leverage-proportional stop (pre-registration `prereg-stop-leverage`,
//! locked 12 Dec 2026).
//!
//! L is the largest loss on the position's margin the stop allows, fees
//! excluded. The stop sits L / leverage from the average entry (above it
//! for a short), never farther than 0.8 x the liquidation distance at that
//! leverage (`liquidation.rs`); when L / leverage is farther, the cap wins.
//!
//! - DCA: a safety order the stop would reach first is dropped, from the
//!   deep end; the spacing is kept. The same holds for a stop loss the user
//!   typed (owner's testnet, 14 Dec 2026: a 1% stop with the first safety
//!   order at 1.5% was refused, while rule L's own 1% stop at 20x dropped
//!   the orders and said "0 safety orders"). With the weight form the budget is then
//!   spread over the orders that are left (the same ladder with a smaller
//!   `max_so`).
//! - Grid: buy levels the long stop would reach first, and sell levels the
//!   short stop would reach first, get no order. The stop follows the
//!   average entry of the inventory held.
//!
//! The one copy of this math. `dca::open` and `grid::open` call it, and
//! paper, backtest and the live mirror (which rests the paper cycle's
//! `protective_stop` on the exchange) all open their cycles there, so the
//! three cannot place the stop differently. `validate` and the preview read
//! the same plan.

use std::borrow::Cow;

use serde::Serialize;

use super::costs::CostModel;
use super::dca;
use super::liquidation::dca_liq_price;
use super::model::{DcaParams, GridParams, Side, StrategyConfig, StrategyParams};

/// L chosen by the locked rule of the stop-leverage pre-registration (run
/// 12 Dec 2026): the default for every DCA and Grid template and for a new
/// bot. The run also found L20 worse than the old stops on the held-aside part.
pub const DEFAULT_STOP_MARGIN_PCT: f64 = 20.0;

/// Test helper: the config with rule L switched off, for tests about the
/// full template ladder (budget floors, order counts) rather than the stop.
#[cfg(test)]
pub fn without_rule_l(mut cfg: StrategyConfig) -> StrategyConfig {
    match &mut cfg.params {
        StrategyParams::Dca(p) => p.stop_margin_pct = None,
        StrategyParams::Grid(p) => p.stop_margin_pct = None,
    }
    cfg
}

/// A stop-loss exit can end a cycle of `cfg`: a DCA stop loss, a grid
/// stop-out, or rule L on either (the drawdown stop is not one).
pub fn has_stop_loss(cfg: &StrategyConfig) -> bool {
    let on = |v: Option<f64>| v.is_some_and(|x| x > 0.0);
    match &cfg.params {
        StrategyParams::Dca(p) => on(p.sl_pct) || on(p.stop_margin_pct),
        StrategyParams::Grid(p) => on(p.stop_out_pct) || on(p.stop_margin_pct),
    }
}

/// The stop may use at most this share of the liquidation distance.
pub const LIQ_CAP: f64 = 0.8;

/// Maintenance margin rate the 0.8 x liquidation line is drawn with. The
/// simulation liquidates at `CostModel::mmr` (0.5%, the first Binance
/// bracket), but alts at high leverage sit in brackets near 2%, where a
/// stop inside 0.8 x the 0.5% distance can lie past the real liquidation.
/// 2.5% (the same figure as `engine::sizing::MAINT_MARGIN_FRAC`) keeps the
/// line on the near side for those too (review of 13 Dec 2026).
pub const CAP_MMR: f64 = 0.025;

/// The rate the cap uses: `known` (a symbol's own bracket rate, or the cost
/// model's) when it is higher than `CAP_MMR`, else `CAP_MMR`. No exchange
/// rules the app reads today carry the bracket rate, so every path passes
/// the cost model's figure and gets `CAP_MMR`.
pub fn cap_mmr(known: f64) -> f64 {
    if known.is_finite() { known.max(CAP_MMR) } else { CAP_MMR }
}

/// The largest L (% of margin) the cap lets through at `leverage` on side
/// `s`: 0.8 x the liquidation distance x leverage, rounded down to 0.1.
/// None when the position cannot be liquidated (no cap).
pub fn max_stop_margin_pct(leverage: f64, s: f64) -> Option<f64> {
    let lev = leverage.max(1.0);
    liq_distance(lev, CAP_MMR, s).map(|d| (LIQ_CAP * d * lev * 1000.0).floor() / 10.0)
}

/// Fraction of the average entry between the entry and the liquidation
/// price of an isolated position whose margin is its notional / leverage
/// (a DCA ladder at any rung, a fully deployed grid). `s` = +1 long, -1
/// short. None: the position cannot be liquidated (a 1x long, spot). 0
/// when the margin is already below the maintenance margin at the entry.
pub fn liq_distance(leverage: f64, mmr: f64, s: f64) -> Option<f64> {
    let lev = leverage.max(1.0);
    let p = dca_liq_price(1.0, 1.0 / lev, 1.0, s, mmr)?;
    let d = s * (1.0 - p);
    d.is_finite().then_some(d.max(0.0))
}

/// Where a stop sits and what it costs, independent of the price.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StopDistance {
    /// From the average entry, % of the price.
    pub distance_pct: f64,
    /// A fill exactly at the stop loses this share of the position's
    /// margin, % (distance x leverage, fees excluded).
    pub margin_loss_pct: f64,
    /// The liquidation cap set the distance (the asked distance was
    /// farther than 0.8 x the liquidation distance).
    pub capped_by_liquidation: bool,
}

fn capped(want: f64, leverage: f64, mmr: f64, s: f64) -> StopDistance {
    let lev = leverage.max(1.0);
    let cap = liq_distance(lev, cap_mmr(mmr), s).map(|d| LIQ_CAP * d);
    let (d, hit) = match cap {
        Some(c) if want > c => (c, true),
        _ => (want, false),
    };
    StopDistance { distance_pct: d * 100.0, margin_loss_pct: d * lev * 100.0, capped_by_liquidation: hit }
}

/// The stop of rule L (% of margin) at `leverage`. None when L is not a
/// positive number.
pub fn distance(l_pct: f64, leverage: f64, mmr: f64, s: f64) -> Option<StopDistance> {
    (l_pct.is_finite() && l_pct > 0.0).then(|| capped(l_pct / 100.0 / leverage.max(1.0), leverage, mmr, s))
}

/// A stop the user typed (% from the average entry). It is kept as typed
/// (safety orders past it are dropped, as under rule L); `validate`
/// refuses one at or past the liquidation price
/// ("slBeyondLiquidation"). `capped_by_liquidation` here says it lies past
/// rule L's 0.8 x line, for the screens to show.
pub fn manual(sl_pct: f64, leverage: f64, mmr: f64, s: f64) -> Option<StopDistance> {
    (sl_pct.is_finite() && sl_pct > 0.0).then(|| {
        let lev = leverage.max(1.0);
        let past = liq_distance(lev, cap_mmr(mmr), s).is_some_and(|d| sl_pct / 100.0 > LIQ_CAP * d);
        StopDistance { distance_pct: sl_pct, margin_loss_pct: sl_pct * lev, capped_by_liquidation: past }
    })
}

/// The share of the real liquidation distance a Live stop may use.
const LIVE_LIQ_CAP: f64 = 0.9;

/// Pure: whether the stop of `cfg` at `leverage` is reached before Binance
/// liquidates, with the coin's own maintenance rate `mmr`. A grid's
/// stop-out is measured from its range, not the entry, and is not judged here.
fn stop_before_liquidation(cfg: &StrategyConfig, leverage: f64, mmr: f64) -> bool {
    let sides: &[f64] = match cfg.side {
        Side::Long => &[1.0],
        Side::Short => &[-1.0],
        Side::Neutral => &[1.0, -1.0],
    };
    let (typed, l) = match &cfg.params {
        StrategyParams::Dca(p) => (p.sl_pct.filter(|v| *v > 0.0), p.stop_margin_pct),
        StrategyParams::Grid(p) => (None, p.stop_margin_pct),
    };
    sides.iter().all(|s| {
        let d = typed.or_else(|| distance(l?, leverage, 0.0, *s).map(|d| d.distance_pct));
        match (d, liq_distance(leverage, mmr, *s)) {
            (Some(d), Some(liq)) => d / 100.0 < LIVE_LIQ_CAP * liq,
            _ => true,
        }
    })
}

/// Refuses Live when the coin is liquidated before the bot's stop:
/// `liveStopPastLiquidation|<leverage>x|<highest leverage that works>x`.
pub fn live_margin_refusal(cfg: &StrategyConfig, mmr: f64) -> Option<String> {
    if stop_before_liquidation(cfg, f64::from(cfg.leverage), mmr) {
        return None;
    }
    let works = (1..cfg.leverage).rev().find(|l| stop_before_liquidation(cfg, f64::from(*l), mmr)).unwrap_or(1);
    Some(format!("liveStopPastLiquidation|{}x|{works}x", cfg.leverage))
}

/// Safety orders a stop `dist_pct` from the average entry leaves room for.
/// The stop follows the average entry: safety order k+1 stays only when the
/// stop of the position held through order k has not been reached first
/// (the same test as `validate`'s "slInsideLadder"). The ladder's
/// proportions do not depend on the budget, so neither does the answer.
pub fn kept_safety_orders(p: &DcaParams, dist_pct: f64, s: f64, slippage: f64) -> u8 {
    let rungs = dca::build_ladder(p, 100.0, s, 1000.0, 1.0, slippage, 0.0);
    let mut kept = 0u8;
    for w in rungs.windows(2) {
        let stop = dca::sl_price(w[0].avg_entry, dist_pct, s);
        let reached_first = if s > 0.0 { stop >= w[1].price } else { stop <= w[1].price };
        if reached_first {
            break;
        }
        kept += 1;
    }
    kept
}

/// What the rule did to one config: the stop and the orders it left.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StopPlan {
    /// "leverage" (rule L) or "manual" (the user's own stop loss).
    pub source: &'static str,
    /// L, % of margin (rule L only).
    pub margin_pct: Option<f64>,
    pub leverage: u8,
    pub stop: StopDistance,
    /// DCA safety orders, or grid levels holding an order on the stop's
    /// side, in the settings and after the rule.
    pub orders_before: u32,
    pub orders_after: u32,
    /// A neutral grid's short side (the fields above are its long side).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_side: Option<StopPlanSide>,
}

/// One side of a neutral grid's plan.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StopPlanSide {
    pub stop: StopDistance,
    pub orders_before: u32,
    pub orders_after: u32,
}

/// The DCA ladder a cycle actually runs: the stop resolved to `sl_pct` and
/// `max_so` trimmed to the orders the stop leaves room for, whether the stop
/// is rule L's or the user's own. None when the config has no stop at all
/// (nothing to resolve).
pub fn dca_effective(p: &DcaParams, leverage: f64, costs: &CostModel, s: f64) -> Option<(DcaParams, StopPlan)> {
    let lev = leverage.max(1.0);
    let (source, margin_pct, stop) = match (p.sl_pct.filter(|v| *v > 0.0), p.stop_margin_pct.filter(|v| *v > 0.0)) {
        (Some(sl), _) => ("manual", None, manual(sl, lev, costs.mmr, s)?),
        (None, Some(l)) => ("leverage", Some(l), distance(l, lev, costs.mmr, s)?),
        (None, None) => return None,
    };
    let kept = kept_safety_orders(p, stop.distance_pct, s, costs.slippage).min(p.max_so);
    let mut q = p.clone();
    q.sl_pct = Some(stop.distance_pct);
    q.max_so = kept;
    let plan = StopPlan {
        source,
        margin_pct,
        leverage: lev as u8,
        stop,
        orders_before: u32::from(p.max_so),
        orders_after: u32::from(kept),
        short_side: None,
    };
    Some((q, plan))
}

/// Levels of a grid that keep no order under rule L: the bottom `drop_lo`
/// levels (below the long stop) and the top `drop_hi` (above the short
/// stop), with the two stop distances (fractions of the average entry).
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct GridStops {
    pub long: Option<f64>,
    pub short: Option<f64>,
    pub drop_lo: usize,
    pub drop_hi: usize,
}

/// Rule L on a grid opened at `start` with `levels` and initial orders
/// `sides` (+1 buy, -1 sell, 0 none; `grid::initial_orders`). The walk
/// fills the buys one by one from the start down (a long grid starts with
/// one unit per sell level bought at the start) and stops at the first buy
/// the stop of the inventory held before it reaches first; the same upward
/// for the sells of a short or neutral grid. Equal quantity per level, so
/// the answer does not depend on the size. None without rule L.
pub fn grid_stops(p: &GridParams, side: Side, levels: &[f64], sides: &[i8], start: f64, leverage: f64, costs: &CostModel) -> Option<GridStops> {
    let l = p.stop_margin_pct.filter(|v| v.is_finite() && *v > 0.0)?;
    let n = levels.len();
    let mut out = GridStops::default();
    if matches!(side, Side::Long | Side::Neutral) {
        let d = distance(l, leverage, costs.mmr, 1.0)?.distance_pct / 100.0;
        out.long = Some(d);
        let mut pos = if side == Side::Long { sides.iter().filter(|z| **z == -1).count() as f64 } else { 0.0 };
        let mut avg = start;
        for i in (0..n).rev().filter(|i| sides[*i] == 1) {
            // Equal ties go to the stop, as in the fill walk.
            if pos > 0.0 && levels[i] <= avg * (1.0 - d) {
                out.drop_lo = i + 1;
                break;
            }
            avg = (avg * pos + levels[i]) / (pos + 1.0);
            pos += 1.0;
        }
    }
    if matches!(side, Side::Short | Side::Neutral) {
        let d = distance(l, leverage, costs.mmr, -1.0)?.distance_pct / 100.0;
        out.short = Some(d);
        let mut pos = if side == Side::Short { sides.iter().filter(|z| **z == 1).count() as f64 } else { 0.0 };
        let mut avg = start;
        for i in (0..n).filter(|i| sides[*i] == -1) {
            if pos > 0.0 && levels[i] >= avg * (1.0 + d) {
                out.drop_hi = n - i;
                break;
            }
            avg = (avg * pos + levels[i]) / (pos + 1.0);
            pos += 1.0;
        }
    }
    Some(out)
}

/// `cfg` with its DCA stop resolved (`dca_effective`); a grid, or a DCA
/// bot without a stop, comes back unchanged. What `validate`, the preview
/// and the minimum-order checks read, so they see the ladder that runs.
pub fn effective(cfg: &StrategyConfig) -> Cow<'_, StrategyConfig> {
    let StrategyParams::Dca(p) = &cfg.params else { return Cow::Borrowed(cfg) };
    let s = match cfg.side {
        Side::Long => 1.0,
        Side::Short => -1.0,
        Side::Neutral => return Cow::Borrowed(cfg),
    };
    let costs = CostModel::for_market(cfg.market);
    match dca_effective(p, f64::from(cfg.leverage.max(1)), &costs, s) {
        Some((q, _)) if &q != p => {
            let mut c = cfg.clone();
            c.params = StrategyParams::Dca(q);
            Cow::Owned(c)
        }
        _ => Cow::Borrowed(cfg),
    }
}

/// The plan of `cfg`'s stop for the screens: DCA from `dca_effective`,
/// grid from `grid_stops` at a reference start of 100 (relative ranges are
/// scale-free; an absolute range at its own geometric mid).
pub fn plan(cfg: &StrategyConfig) -> Option<StopPlan> {
    let costs = CostModel::for_market(cfg.market);
    let lev = f64::from(cfg.leverage.max(1));
    match &cfg.params {
        StrategyParams::Dca(p) => {
            let s = match cfg.side {
                Side::Long => 1.0,
                Side::Short => -1.0,
                Side::Neutral => return None,
            };
            dca_effective(p, lev, &costs, s).map(|x| x.1)
        }
        StrategyParams::Grid(p) => {
            let l = p.stop_margin_pct.filter(|v| *v > 0.0)?;
            let (lower, upper, start) = match p.range {
                super::model::GridRange::Absolute { lower, upper } => (lower, upper, (lower * upper).sqrt()),
                r @ super::model::GridRange::Relative { .. } => {
                    let (lo, hi) = super::grid::range_at(r, 100.0);
                    (lo, hi, 100.0)
                }
            };
            if !(lower > 0.0 && lower < upper) || p.n_grids < 1 {
                return None;
            }
            let lv = super::grid::levels(lower, upper, p.n_grids, p.spacing);
            let sides = super::grid::initial_orders(&lv, start);
            let gs = grid_stops(p, cfg.side, &lv, &sides, start, lev, &costs)?;
            // Buys below the long stop, sells above the short stop.
            let side_plan = |s: f64| -> Option<StopPlanSide> {
                let before = sides.iter().filter(|z| **z == if s > 0.0 { 1 } else { -1 }).count() as u32;
                let dropped = if s > 0.0 {
                    (0..gs.drop_lo).filter(|i| sides[*i] == 1).count()
                } else {
                    (lv.len() - gs.drop_hi..lv.len()).filter(|i| sides[*i] == -1).count()
                } as u32;
                Some(StopPlanSide { stop: distance(l, lev, costs.mmr, s)?, orders_before: before, orders_after: before - dropped })
            };
            // The long side of a long or neutral grid first; a neutral grid
            // reports its short side too.
            let main = side_plan(if cfg.side == Side::Short { -1.0 } else { 1.0 })?;
            let short_side = if cfg.side == Side::Neutral { Some(side_plan(-1.0)?) } else { None };
            Some(StopPlan {
                source: "leverage",
                margin_pct: Some(l),
                leverage: lev as u8,
                stop: main.stop,
                orders_before: main.orders_before,
                orders_after: main.orders_after,
                short_side,
            })
        }
    }
}

/// Rule L added to a bot whose cycle is already open ("Use this stop",
/// 13 Dec 2026): the stop of L at the cycle's leverage, from its average
/// entry, capped as at an open. Orders already resting are not trimmed (a
/// safety order or grid level past the stop simply never fills first); the
/// next cycle opens with the full rule. Paper, the backtest and the Live
/// mirror read the stop from the cycle (`protective_stop`), so the next
/// Live pass rests it on the exchange; no order code is involved here.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppliedStop {
    /// The stop's trigger now; None when the cycle holds no position yet
    /// (a neutral grid that is flat: the stop follows its first fill).
    pub price: Option<f64>,
    pub stop: StopDistance,
    pub avg_entry: Option<f64>,
    /// +1 long, -1 short (the side the stop protects now; a flat neutral
    /// grid reports +1).
    pub side: f64,
}

/// Why rule L could not go onto the open cycle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ApplyRefusal {
    /// L is not a positive number.
    NoRule,
    /// The mark is already at or past where the stop would sit: it would
    /// fire at once. The user closes or waits; nothing is closed for them.
    PricePast { stop: f64 },
}

/// Puts rule L (`l_pct`, % of margin) on an open cycle, judged against
/// `mark`. Nothing changes on a refusal.
pub fn apply_to_open_cycle(c: &mut super::cycle::CycleState, l_pct: f64, mark: f64) -> Result<AppliedStop, ApplyRefusal> {
    use super::cycle::Engine;
    let lev = c.core.leverage.max(1.0);
    let mmr = c.core.costs.mmr;
    let past = |stop: f64, s: f64| if s > 0.0 { mark <= stop } else { mark >= stop };
    match &mut c.engine {
        Engine::Dca(d) => {
            let s = d.s;
            let dist = distance(l_pct, lev, mmr, s).ok_or(ApplyRefusal::NoRule)?;
            let has_pos = d.q > 0.0;
            let price = has_pos.then(|| dca::sl_price(d.a, dist.distance_pct, s));
            if let Some(p) = price {
                if past(p, s) {
                    return Err(ApplyRefusal::PricePast { stop: p });
                }
            }
            // `recompute` keeps the stop on the average entry from here on.
            d.sl_pct = Some(dist.distance_pct);
            d.sl = price;
            Ok(AppliedStop { price, stop: dist, avg_entry: has_pos.then_some(d.a), side: s })
        }
        Engine::Grid(g) => {
            let side = c.core.side;
            let long = matches!(side, Side::Long | Side::Neutral).then(|| distance(l_pct, lev, mmr, 1.0)).flatten();
            let short = matches!(side, Side::Short | Side::Neutral).then(|| distance(l_pct, lev, mmr, -1.0)).flatten();
            if long.is_none() && short.is_none() {
                return Err(ApplyRefusal::NoRule);
            }
            let s = if g.pos < 0.0 { -1.0 } else { 1.0 };
            let dist = if s > 0.0 { long.or(short) } else { short.or(long) }.ok_or(ApplyRefusal::NoRule)?;
            let mut next = g.clone();
            next.stop_long = long.map(|d| d.distance_pct / 100.0).or(next.stop_long);
            next.stop_short = short.map(|d| d.distance_pct / 100.0).or(next.stop_short);
            let price = next.avg_stop();
            if let Some(p) = price {
                if past(p, s) {
                    return Err(ApplyRefusal::PricePast { stop: p });
                }
            }
            let avg = (g.pos != 0.0).then_some(g.a);
            *g = next;
            Ok(AppliedStop { price, stop: dist, avg_entry: avg, side: s })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::strategy::costs::FUTURES_SIM;
    use crate::bot::strategy::grid;
    use crate::bot::strategy::model::{GridRange, Spacing};
    use crate::bot::strategy::presets;

    fn classic() -> DcaParams {
        // Classic's ladder without its default L (the tests set L themselves)
        let StrategyParams::Dca(p) = without_rule_l(presets::dca_long_classic().config).params else { panic!() };
        p
    }

    #[test]
    fn the_stop_is_l_over_leverage_on_both_sides() {
        for (lev, want) in [(1.0, 20.0), (2.0, 10.0), (3.0, 20.0 / 3.0)] {
            for s in [1.0, -1.0] {
                let d = distance(20.0, lev, FUTURES_SIM.mmr, s).unwrap();
                assert!((d.distance_pct - want).abs() < 1e-9, "lev {lev} s {s}: {d:?}");
                assert!((d.margin_loss_pct - 20.0).abs() < 1e-9);
                assert!(!d.capped_by_liquidation);
            }
        }
        assert_eq!(distance(0.0, 2.0, 0.005, 1.0), None);
        assert_eq!(distance(f64::NAN, 2.0, 0.005, 1.0), None);
    }

    #[test]
    fn a_long_and_a_short_stop_sit_on_opposite_sides_of_the_entry() {
        assert!((dca::sl_price(100.0, 10.0, 1.0) - 90.0).abs() < 1e-9);
        assert!((dca::sl_price(100.0, 10.0, -1.0) - 110.0).abs() < 1e-9);
    }

    #[test]
    fn liquidation_distance_matches_liquidation_rs() {
        assert_eq!(liq_distance(1.0, 0.005, 1.0), None, "a 1x long cannot be liquidated");
        for lev in [2.0, 3.0, 10.0] {
            for s in [1.0, -1.0] {
                let d = liq_distance(lev, 0.005, s).unwrap();
                let liq = dca_liq_price(1000.0, 1000.0 / lev, 10.0, s, 0.005).unwrap();
                assert!((liq - 100.0 * (1.0 - s * d)).abs() < 1e-9, "lev {lev} s {s}");
            }
        }
        // a 1x short is liquidated near +99%
        assert!((liq_distance(1.0, 0.005, -1.0).unwrap() - (2.0 / 1.005 - 1.0)).abs() < 1e-12);
    }

    #[test]
    fn the_liquidation_cap_wins_when_l_over_leverage_is_farther() {
        // 3x long: the cap is drawn at 2.5% MMR (liquidation ~31.6% below;
        // 0.8 x = ~25.3%). L = 90% asks 30%.
        let d = distance(90.0, 3.0, 0.005, 1.0).unwrap();
        let cap = 0.8 * liq_distance(3.0, CAP_MMR, 1.0).unwrap() * 100.0;
        assert!(d.capped_by_liquidation);
        assert!((d.distance_pct - cap).abs() < 1e-9);
        assert!(d.margin_loss_pct < 90.0);
        // the four arms never touch the cap at 1x to 3x
        for l in [15.0, 20.0, 25.0, 30.0] {
            for lev in [1.0, 2.0, 3.0] {
                for s in [1.0, -1.0] {
                    assert!(!distance(l, lev, 0.005, s).unwrap().capped_by_liquidation);
                }
            }
        }
        // a typed stop stays as typed; past the 0.8 line it is flagged
        let typed = manual(30.0, 3.0, 0.005, 1.0).unwrap();
        assert!(typed.capped_by_liquidation && typed.distance_pct == 30.0);
        assert!(!manual(60.0, 1.0, 0.005, 1.0).unwrap().capped_by_liquidation);
        // and the capped stop fires before liquidation
        let stop = dca::sl_price(100.0, d.distance_pct, 1.0);
        let liq = dca_liq_price(1000.0, 1000.0 / 3.0, 10.0, 1.0, 0.005).unwrap();
        assert!(stop > liq);
    }

    #[test]
    fn the_cap_holds_on_an_alt_bracket_at_high_leverage() {
        // 20x, L 40%: 2% from the entry. An alt bracket of 2% MMR liquidates
        // a 20x long ~3.06% below; the old 0.5% line (0.8 x 4.52%) let a
        // stop at 3.6% through, past that liquidation.
        let real = liq_distance(20.0, 0.02, 1.0).unwrap();
        let old_line = 0.8 * liq_distance(20.0, 0.005, 1.0).unwrap();
        assert!(old_line > real, "the old line sat past an alt liquidation");
        for s in [1.0, -1.0] {
            let d = distance(100.0, 20.0, FUTURES_SIM.mmr, s).unwrap();
            assert!(d.capped_by_liquidation);
            assert!(d.distance_pct / 100.0 < liq_distance(20.0, 0.02, s).unwrap(), "s {s}: {d:?}");
        }
        assert_eq!(cap_mmr(0.005), CAP_MMR);
        assert_eq!(cap_mmr(0.05), 0.05, "a known higher bracket rate wins");
        assert_eq!(cap_mmr(f64::NAN), CAP_MMR);
        // the largest L at each leverage, both sides
        assert_eq!(max_stop_margin_pct(1.0, 1.0), None);
        assert_eq!(max_stop_margin_pct(20.0, 1.0), Some(41.0));
        assert_eq!(max_stop_margin_pct(20.0, -1.0), Some(39.0));
        // margin below the cap's maintenance rate: nothing fits
        assert_eq!(max_stop_margin_pct(50.0, 1.0), Some(0.0));
        assert!(distance(5.0, 50.0, FUTURES_SIM.mmr, 1.0).unwrap().capped_by_liquidation);
        for lev in [2.0, 5.0, 10.0, 20.0, 25.0] {
            for s in [1.0, -1.0] {
                let m = max_stop_margin_pct(lev, s).unwrap();
                assert!(!distance(m, lev, FUTURES_SIM.mmr, s).unwrap().capped_by_liquidation, "lev {lev} s {s} max {m}");
                assert!(distance(m + 0.2, lev, FUTURES_SIM.mmr, s).unwrap().capped_by_liquidation);
            }
        }
    }

    #[test]
    fn the_ladder_is_trimmed_from_the_deep_end() {
        let p = classic();
        // 3x, L 15%: stop 5% below the average. SO1 -2.5%, SO2 -5.75% fit;
        // after SO2 the average is ~-3.0% and the stop ~-7.9%, short of
        // SO3 at -9.975%.
        assert_eq!(kept_safety_orders(&p, 5.0, 1.0, 0.0002), 2);
        assert!(dca_effective(&p, 3.0, &FUTURES_SIM, 1.0).is_none(), "no stop, nothing resolved");
        for t in presets::all() {
            let l = match &t.config.params {
                StrategyParams::Dca(q) => (q.stop_margin_pct, q.sl_pct),
                StrategyParams::Grid(q) => (q.stop_margin_pct, q.stop_out_pct),
            };
            assert_eq!(l, (Some(DEFAULT_STOP_MARGIN_PCT), None), "{} ships with the default L and no old stop", t.id);
        }
        let mut x = p.clone();
        x.stop_margin_pct = Some(15.0);
        let (q, plan) = dca_effective(&x, 3.0, &FUTURES_SIM, 1.0).unwrap();
        assert_eq!((q.max_so, plan.orders_before, plan.orders_after), (2, 8, 2));
        assert!((q.sl_pct.unwrap() - 5.0).abs() < 1e-9);
        // spacing kept: the kept orders sit where they sat
        assert_eq!(dca::deviations(&q), dca::deviations(&p)[..2].to_vec());
        // every kept order is reached before the stop of the position held before it
        let rungs = dca::build_ladder(&q, 100.0, 1.0, 1000.0, 3.0, 0.0002, 0.005);
        for w in rungs.windows(2) {
            assert!(w[1].price > dca::sl_price(w[0].avg_entry, 5.0, 1.0));
        }
        // a wide stop keeps the whole ladder; one tighter than SO1 keeps none
        assert_eq!(kept_safety_orders(&p, 70.0, 1.0, 0.0002), 8);
        assert_eq!(kept_safety_orders(&p, 2.0, 1.0, 0.0002), 0);
    }

    #[test]
    fn a_short_ladder_is_trimmed_above_the_entry() {
        let mut p = classic();
        p.stop_margin_pct = Some(15.0);
        let (q, plan) = dca_effective(&p, 3.0, &FUTURES_SIM, -1.0).unwrap();
        assert_eq!(plan.orders_after, u32::from(q.max_so));
        assert!(q.max_so < 8);
        let rungs = dca::build_ladder(&q, 100.0, -1.0, 1000.0, 3.0, 0.0002, 0.005);
        for w in rungs.windows(2) {
            assert!(w[1].price < dca::sl_price(w[0].avg_entry, q.sl_pct.unwrap(), -1.0));
        }
    }

    #[test]
    fn rule_l_trims_by_leverage_and_a_manual_stop_wins() {
        let mut p = classic();
        p.stop_margin_pct = Some(20.0);
        let kept: Vec<u8> = [1.0, 2.0, 3.0].iter().map(|lev| dca_effective(&p, *lev, &FUTURES_SIM, 1.0).unwrap().0.max_so).collect();
        assert!(kept[0] >= kept[1] && kept[1] >= kept[2], "{kept:?}");
        assert!(kept[0] < 8, "20% at 1x does not reach SO8 at -59.6%");
        // The user's own stop wins over L, and (since 14 Dec 2026) drops the
        // safety orders past it the same way.
        p.sl_pct = Some(12.0);
        let (q, plan) = dca_effective(&p, 1.0, &FUTURES_SIM, 1.0).unwrap();
        let room = kept_safety_orders(&p, 12.0, 1.0, FUTURES_SIM.slippage);
        assert!(room < 8);
        assert_eq!((plan.source, q.sl_pct, q.max_so, plan.orders_after), ("manual", Some(12.0), room, u32::from(room)));
        // Past the last safety order (-59.6%): every order stays.
        p.sl_pct = Some(65.0);
        let (q, plan) = dca_effective(&p, 1.0, &FUTURES_SIM, 1.0).unwrap();
        assert_eq!((plan.source, q.max_so, plan.orders_after), ("manual", 8, 8));
        let mut none = classic();
        none.sl_pct = None;
        assert!(dca_effective(&none, 2.0, &FUTURES_SIM, 1.0).is_none());
    }

    fn grid_p(lower: f64, upper: f64, n: u16, l: Option<f64>) -> GridParams {
        GridParams {
            range: GridRange::Relative { lower_pct: lower, upper_pct: upper },
            n_grids: n,
            spacing: Spacing::Geom,
            stop_out_pct: None,
            trailing_up: false,
            trail_up_limit: None,
            take_profit_pct: None,
            max_duration_min: None,
            stop_margin_pct: l,
        }
    }

    #[test]
    fn grid_levels_past_the_stop_are_dropped() {
        let p = grid_p(20.0, 20.0, 20, Some(15.0));
        let (lo, hi) = grid::range_at(p.range, 100.0);
        let lv = grid::levels(lo, hi, 20, Spacing::Geom);
        let sides = grid::initial_orders(&lv, 100.0);
        // 1x: stop 15% from the average; the deepest buy is 20% down and
        // the average is ~10% down by then
        let one = grid_stops(&p, Side::Neutral, &lv, &sides, 100.0, 1.0, &FUTURES_SIM).unwrap();
        assert_eq!((one.drop_lo, one.drop_hi), (0, 0));
        // 3x: 5% from the average drops the deep buys and the high sells
        let three = grid_stops(&p, Side::Neutral, &lv, &sides, 100.0, 3.0, &FUTURES_SIM).unwrap();
        assert!(three.drop_lo > 0 && three.drop_hi > 0, "{three:?}");
        // every kept buy is above the stop of the inventory bought before it
        let (mut pos, mut avg) = (0.0, 100.0);
        for i in (three.drop_lo..lv.len()).rev().filter(|i| sides[*i] == 1) {
            if pos > 0.0 {
                assert!(lv[i] > avg * (1.0 - three.long.unwrap()));
            }
            avg = (avg * pos + lv[i]) / (pos + 1.0);
            pos += 1.0;
        }
        // the next one down would have been reached after the stop
        let first_dropped = three.drop_lo - 1;
        assert_eq!(sides[first_dropped], 1);
        assert!(lv[first_dropped] <= avg * (1.0 - three.long.unwrap()));
        // a long grid only drops below, a short one only above
        let long = grid_stops(&p, Side::Long, &lv, &sides, 100.0, 3.0, &FUTURES_SIM).unwrap();
        let short = grid_stops(&p, Side::Short, &lv, &sides, 100.0, 3.0, &FUTURES_SIM).unwrap();
        assert!(long.drop_hi == 0 && long.short.is_none() && long.drop_lo > 0);
        assert!(short.drop_lo == 0 && short.long.is_none() && short.drop_hi > 0);
        // without rule L nothing is computed
        assert!(grid_stops(&grid_p(20.0, 20.0, 20, None), Side::Neutral, &lv, &sides, 100.0, 3.0, &FUTURES_SIM).is_none());
    }

    #[test]
    fn the_effective_config_is_what_validate_sees() {
        let mut cfg = without_rule_l(presets::dca_long_classic().config);
        cfg.symbol = "BTCUSDT".into();
        cfg.leverage = 3;
        // 3x Classic: SO8 at -59.6% lies past liquidation (-33%), refused today
        assert!(crate::bot::strategy::validate::validate(&cfg, 3).is_err());
        if let StrategyParams::Dca(p) = &mut cfg.params {
            p.stop_margin_pct = Some(20.0);
        }
        assert_eq!(crate::bot::strategy::validate::validate(&cfg, 3), Ok(()));
        let eff = effective(&cfg);
        let StrategyParams::Dca(q) = &eff.params else { panic!() };
        assert!(q.max_so < 8 && q.sl_pct.is_some());
        let pl = plan(&cfg).unwrap();
        assert_eq!((pl.source, pl.margin_pct, pl.leverage), ("leverage", Some(20.0), 3));
        assert_eq!(pl.orders_after, u32::from(q.max_so));
    }
}

/// "Use this stop" on an open cycle (13 Dec 2026).
#[cfg(test)]
mod apply_tests {
    use super::*;
    use crate::bot::strategy::cycle::{CycleState, Engine};
    use crate::bot::strategy::driver::on_bar;
    use crate::bot::strategy::driver::tests::{dca_params, minute_bars, sample_bot};
    use crate::bot::strategy::model::StrategyBot;

    /// A 3x DCA bot without any stop, its cycle opened at 100.
    fn open_dca(side: Side) -> (StrategyBot, Option<CycleState>) {
        let mut bot = sample_bot();
        bot.cfg.side = side;
        bot.cfg.leverage = 3;
        bot.cfg.params = StrategyParams::Dca(DcaParams { max_so: 4, so_step_pct: 3.0, ..dca_params() });
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &minute_bars(&[(100.0, 100.1, 99.9, 100.0)])[0], None);
        assert!(cyc.as_ref().is_some_and(|c| c.protective_stop().is_none()), "opened without a stop");
        (bot, cyc)
    }

    fn so_left(c: &CycleState) -> u8 {
        match &c.engine {
            Engine::Dca(d) => d.max_so,
            Engine::Grid(_) => 0,
        }
    }

    #[test]
    fn a_long_open_cycle_gets_the_stop_from_its_average_entry() {
        let (_, mut cyc) = open_dca(Side::Long);
        let c = cyc.as_mut().unwrap();
        let avg = c.avg_entry().unwrap();
        let before = so_left(c);
        let a = apply_to_open_cycle(c, 20.0, 100.0).expect("applied");
        // 20% of margin at 3x: 6.67% below the average entry.
        let want = avg * (1.0 - 0.2 / 3.0);
        assert!((a.price.unwrap() - want).abs() < 1e-6, "{a:?} vs {want}");
        assert!((a.stop.margin_loss_pct - 20.0).abs() < 1e-9);
        assert_eq!(c.protective_stop(), a.price);
        // Resting safety orders are not trimmed mid-cycle.
        assert_eq!(so_left(c), before);
    }

    #[test]
    fn a_short_open_cycle_gets_the_stop_above_its_average_entry() {
        let (_, mut cyc) = open_dca(Side::Short);
        let c = cyc.as_mut().unwrap();
        let avg = c.avg_entry().unwrap();
        let a = apply_to_open_cycle(c, 20.0, 100.0).expect("applied");
        assert!((a.price.unwrap() - avg * (1.0 + 0.2 / 3.0)).abs() < 1e-6, "{a:?}");
        assert_eq!(a.side, -1.0);
        assert_eq!(c.protective_stop(), a.price);
    }

    #[test]
    fn the_stop_follows_the_average_entry_after_a_safety_order_fills() {
        let (mut bot, mut cyc) = open_dca(Side::Long);
        apply_to_open_cycle(cyc.as_mut().unwrap(), 20.0, 100.0).unwrap();
        // The config now carries L too (the command saves both).
        if let StrategyParams::Dca(p) = &mut bot.cfg.params {
            p.stop_margin_pct = Some(20.0);
        }
        // Down 3.5%: the first safety order (-3%) fills, above the stop (-6.67%).
        on_bar(&mut bot, &mut cyc, &minute_bars(&[(100.0, 100.0, 96.5, 97.0)])[0], None);
        let c = cyc.as_ref().expect("still open");
        let avg = c.avg_entry().unwrap();
        assert!(avg < 100.0);
        assert!((c.protective_stop().unwrap() - avg * (1.0 - 0.2 / 3.0)).abs() < 1e-6);
    }

    #[test]
    fn a_mark_past_the_stop_is_refused_and_nothing_changes() {
        let (_, mut cyc) = open_dca(Side::Long);
        let c = cyc.as_mut().unwrap();
        let before = c.clone();
        match apply_to_open_cycle(c, 20.0, 90.0) {
            Err(ApplyRefusal::PricePast { stop }) => assert!(stop > 90.0, "stop {stop}"),
            other => panic!("expected a refusal, got {other:?}"),
        }
        assert_eq!(c.protective_stop(), before.protective_stop());
        assert_eq!(serde_json::to_string(c).unwrap(), serde_json::to_string(&before).unwrap());
        // A short: the mark above the stop.
        let (_, mut cyc) = open_dca(Side::Short);
        assert!(matches!(apply_to_open_cycle(cyc.as_mut().unwrap(), 20.0, 110.0), Err(ApplyRefusal::PricePast { .. })));
    }

    #[test]
    fn the_next_cycle_opens_with_the_full_rule() {
        let (mut bot, _) = open_dca(Side::Long);
        if let StrategyParams::Dca(p) = &mut bot.cfg.params {
            p.stop_margin_pct = Some(20.0);
        }
        let mut cyc = None;
        bot.next_decision_ms = 0;
        on_bar(&mut bot, &mut cyc, &minute_bars(&[(100.0, 100.1, 99.9, 100.0)])[0], None);
        let c = cyc.expect("opened");
        // Safety orders at -3, -6, -9, -12%: the stop near -6.67% leaves 2.
        let plan = plan(&bot.cfg).expect("rule L");
        assert_eq!(so_left(&c), plan.orders_after as u8);
        assert!(plan.orders_after < plan.orders_before, "{plan:?}");
        assert!(c.protective_stop().is_some());
    }

    #[test]
    fn a_grid_cycle_gets_the_inventory_stop() {
        use crate::bot::strategy::model::{GridParams, GridRange, Spacing};
        let mut bot = sample_bot();
        bot.cfg.leverage = 3;
        bot.cfg.params = StrategyParams::Grid(GridParams {
            range: GridRange::Absolute { lower: 90.0, upper: 110.0 },
            n_grids: 10,
            spacing: Spacing::Arith,
            stop_out_pct: None,
            trailing_up: false,
            trail_up_limit: None,
            take_profit_pct: None,
            max_duration_min: None,
            stop_margin_pct: None,
        });
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &minute_bars(&[(100.0, 100.1, 99.9, 100.0)])[0], None);
        let c = cyc.as_mut().expect("opened");
        assert!(c.protective_stop().is_none());
        let a = apply_to_open_cycle(c, 20.0, 100.0).expect("applied");
        let avg = c.avg_entry().unwrap();
        assert!((a.price.unwrap() - avg * (1.0 - 0.2 / 3.0)).abs() < 1e-6, "{a:?}");
        assert_eq!(c.protective_stop(), a.price);
    }
}
