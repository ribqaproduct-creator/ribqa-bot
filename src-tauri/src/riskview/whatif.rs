//! What-if before a bot starts (pure): the candidate DCA / Grid bot
//! as one more exposure of the paper book, so the form can show the
//! portfolio stress at BTC -20% before and after it.

use serde::{Deserialize, Serialize};

use super::exposure::{Body, Dir, Exposure, Source, shock_bar};
use crate::bot::strategy::costs::CostModel;
use crate::bot::strategy::cycle::{step_bar, CycleStart, CycleState};
use crate::bot::strategy::model::{MarketKind, Side, StrategyConfig, StrategyParams};

/// A DCA / Grid config at the preview's reference price.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub config: Box<StrategyConfig>,
    pub price: f64,
}

/// Paper book stress at one BTC move, compact.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    pub pnl: f64,
    pub pct_of_capital: Option<f64>,
    pub capital: f64,
    pub included: u32,
    pub excluded: u32,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WhatIf {
    pub btc_move_pct: f64,
    /// The book the candidate joins (the form's preview is paper).
    pub live: bool,
    pub before: Option<Brief>,
    pub after: Option<Brief>,
    /// The candidate alone at that move, USDT.
    pub candidate_pnl: Option<f64>,
    pub candidate_beta: Option<super::beta::BetaInfo>,
    /// Why after/candidate are unavailable (`riskview.errors.*` / backtest code).
    pub error: Option<String>,
    pub sample: bool,
}

impl Candidate {
    pub fn symbol(&self) -> String {
        self.config.symbol.trim().to_uppercase()
    }

    pub fn market(&self) -> MarketKind {
        self.config.market
    }

    /// The candidate as an exposure at its entry price, or the i18n code of
    /// why it cannot be built. `max_leverage`: the risk level's ceiling.
    pub fn exposure(&self, max_leverage: u8, t0: u64) -> Result<Exposure, String> {
        strategy_exposure(&self.config, self.price, max_leverage, t0)
    }
}

fn strategy_exposure(cfg: &StrategyConfig, price: f64, max_leverage: u8, t0: u64) -> Result<Exposure, String> {
    if !(price.is_finite() && price > 0.0) {
        return Err("whatifNoPrice".into());
    }
    let cfg = StrategyConfig { symbol: cfg.symbol.trim().to_uppercase(), ..cfg.clone() };
    crate::bot::strategy::validate::validate(&cfg, max_leverage).map_err(|e| e.to_string())?;
    let st = CycleStart {
        bot_id: "sb_whatifwhatif",
        seq: 1,
        side: cfg.side,
        budget: cfg.budget,
        leverage: f64::from(cfg.leverage.max(1)),
        size_factor: 1.0,
        costs: CostModel::for_market(cfg.market),
        max_duration_min: None,
        lot_step: None,
    };
    let bar = shock_bar(price, price, t0);
    let mut cycle = match &cfg.params {
        StrategyParams::Dca(p) => CycleState::open_dca(&st, p, &bar),
        StrategyParams::Grid(p) => CycleState::open_grid(&st, p, &bar),
    }
    .map_err(|e| e.to_string())?;
    step_bar(&mut cycle, &bar, true);
    let dd = cfg.max_drawdown_pct.filter(|p| *p > 0.0).map(|pct| super::exposure::DdStop {
        pct,
        peak_equity: cfg.budget,
        budget: cfg.budget,
        realized: 0.0,
    });
    Ok(Exposure {
        id: "candidate".into(),
        source: match cfg.params {
            StrategyParams::Dca(_) => Source::Dca,
            StrategyParams::Grid(_) => Source::Grid,
        },
        label: cfg.name.trim().to_string(),
        symbol: cfg.symbol.clone(),
        market: cfg.market,
        live: false,
        scale: 1.0,
        direction: match cfg.side {
            Side::Long => Dir::Long,
            Side::Short => Dir::Short,
            Side::Neutral => Dir::Neutral,
        },
        capital: cycle.core.budget,
        mark: price,
        body: Body::Cycle { cycle: Box::new(cycle), dd },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::strategy::validate::tests::dca_cfg;

    #[test]
    fn a_dca_candidate_fills_its_ladder_and_needs_a_price() {
        let cfg = dca_cfg();
        let c = Candidate { config: Box::new(cfg.clone()), price: 100.0 };
        let e = c.exposure(5, 0).unwrap();
        assert_eq!(c.market(), MarketKind::Futures);
        // 2 safety orders 2% apart, no stop: -20% fills both.
        let out = e.shock(1.0, -20.0, 0);
        assert!(out.pnl < -50.0 && out.exit.is_none(), "{out:?}");
        assert_eq!(Candidate { config: Box::new(cfg), price: 0.0 }.exposure(5, 0).unwrap_err(), "whatifNoPrice");
    }
}
