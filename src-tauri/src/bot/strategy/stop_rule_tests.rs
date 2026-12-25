//! Rule L reaches paper, backtest and the live mirror through one function.
//!
//! Paper (`engine.rs`) and backtest (`backtest::run_with`) both step bots
//! with `driver::on_bar`, which opens cycles with `CycleState::open_*` ->
//! `dca::open` / `grid::open` -> `stop_rule`. The live mirror rests
//! `CycleState::protective_stop` of that same paper cycle on the exchange
//! (`StrategyManager::live_target`). These tests pin both halves: the
//! behaviour on one price path, and the call sites in the source.

use super::backtest;
use super::cycle::{CycleStart, CycleState};
use super::driver::{self, tests::{minute_bars, sample_bot}};
use super::model::{GridParams, GridRange, Side, Spacing, StrategyParams};
use super::{dca, stop_rule};
use crate::bot::strategy::costs::FUTURES_SIM;

fn start(side: Side, lev: f64) -> CycleStart<'static> {
    CycleStart {
        bot_id: "sb_stoprule0000",
        seq: 1,
        side,
        budget: 1000.0,
        leverage: lev,
        size_factor: 1.0,
        costs: FUTURES_SIM,
        max_duration_min: None,
        lot_step: None,
    }
}

/// Flat at 100, then a slide to 70 in 1-point bars.
fn slide() -> Vec<super::model::Bar> {
    let mut v = vec![(100.0, 100.0, 100.0, 100.0)];
    let mut px = 100.0_f64;
    while px > 70.0 {
        v.push((px, px, px - 1.0, px - 1.0));
        px -= 1.0;
    }
    minute_bars(&v)
}

#[test]
fn paper_backtest_and_the_live_stop_agree_on_rule_l() {
    let mut bot = sample_bot();
    bot.cfg.leverage = 2;
    if let StrategyParams::Dca(p) = &mut bot.cfg.params {
        p.sl_pct = None;
        p.stop_margin_pct = Some(20.0);
    }
    let bars = slide();

    // Paper: the driver step the engine runs.
    let mut paper = bot.clone();
    let mut cyc: Option<CycleState> = None;
    driver::on_bar(&mut paper, &mut cyc, &bars[0], None);
    let c = cyc.clone().expect("a cycle opened");
    let super::cycle::Engine::Dca(d) = &c.engine else { panic!("dca") };
    // The live mirror's stop is the paper cycle's protective stop.
    let live = c.protective_stop().expect("a stop to rest on the exchange");
    assert!((live - dca::sl_price(d.a, 10.0, 1.0)).abs() < 1e-9, "L 20% at 2x = 10% below the average");
    let StrategyParams::Dca(p) = &bot.cfg.params else { panic!() };
    let (eff, plan) = stop_rule::dca_effective(p, 2.0, &FUTURES_SIM, 1.0).unwrap();
    assert_eq!(d.max_so, eff.max_so);
    assert_eq!(plan.orders_after, u32::from(d.max_so));
    let mut paper_exit = None;
    for b in &bars[1..] {
        if let Some(cc) = driver::on_bar(&mut paper, &mut cyc, b, None).closed {
            paper_exit = Some((cc.core.exit, cc.core.cash));
            break;
        }
    }

    // Backtest: the same bars through run_with.
    let r = backtest::run_with(&bot.cfg, &bars, None).unwrap();
    assert!(r.exits.get("sl").is_some_and(|n| *n >= 1), "{:?}", r.exits);
    assert_eq!(r.cycles[0].exit, "sl");
    let (exit, cash) = paper_exit.expect("paper stopped out");
    assert_eq!(exit.map(|e| e.as_str()), Some("sl"));
    assert!((r.cycles[0].pnl_quote - cash).abs() < 1e-9, "same fills, same result");
}

#[test]
fn a_grid_under_rule_l_rests_its_stop_at_the_inventory_average() {
    let p = GridParams {
        range: GridRange::Relative { lower_pct: 10.0, upper_pct: 10.0 },
        n_grids: 20,
        spacing: Spacing::Geom,
        stop_out_pct: None,
        trailing_up: false,
        trail_up_limit: None,
        take_profit_pct: None,
        max_duration_min: None,
        stop_margin_pct: Some(15.0),
    };
    let bars = slide();
    let mut c = CycleState::open_grid(&start(Side::Long, 3.0), &p, &bars[0]).unwrap();
    let super::cycle::Engine::Grid(g) = &c.engine else { panic!() };
    assert!(g.drop_lo > 0 && g.drop_hi == 0);
    assert!((0..g.drop_lo).all(|i| g.side[i] == 0), "dropped levels hold no order");
    let stop = c.protective_stop().unwrap();
    assert!((stop - g.a * (1.0 - 0.05)).abs() < 1e-9, "15% / 3x = 5% below the average");
    let mut stopped = false;
    for b in &bars[1..] {
        super::cycle::step_bar(&mut c, b, false);
        if !c.core.open {
            stopped = true;
            break;
        }
    }
    assert!(stopped);
    assert_eq!(c.core.exit.map(|e| e.as_str()), Some("stop"));
}

/// The call sites: one `stop_rule` entry per engine, and the live mirror
/// reads the paper cycle's stop.
#[test]
fn the_rule_has_one_entry_per_engine() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bot");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let dca_src = read("strategy/dca.rs");
    assert_eq!(dca_src.matches("stop_rule::dca_effective(").count(), 1);
    let open = dca_src.find("pub fn open(").unwrap();
    assert!(dca_src[open..].find("stop_rule::dca_effective(").unwrap() < dca_src[open..].find("\n}").unwrap());
    let grid_src = read("strategy/grid.rs");
    assert_eq!(grid_src.matches("stop_rule::grid_stops(").count(), 1);
    let gopen = grid_src.find("pub fn open(").unwrap();
    assert!(grid_src[gopen..].find("stop_rule::grid_stops(").unwrap() < grid_src[gopen..].find("\n}").unwrap());
    // Paper and backtest both step with the driver, which opens cycles here.
    assert!(read("strategy/driver.rs").contains("CycleState::open_dca(") && read("strategy/driver.rs").contains("CycleState::open_grid("));
    assert!(read("strategy/backtest.rs").contains("driver::on_bar("));
    assert!(read("strategy/engine.rs").contains("driver::on_bar("));
    // Live rests the paper cycle's protective stop.
    assert!(read("strategy/mod.rs").contains("c.protective_stop()"));
    assert!(read("strategy_live.rs").contains("live_target("));
    // Nothing else computes a stop distance from L.
    for f in ["strategy_live.rs", "strategy/driver.rs", "strategy/backtest.rs", "strategy/engine.rs", "strategy/robust.rs"] {
        assert!(!read(f).contains("stop_margin_pct /"), "{f}");
    }
}

#[test]
fn the_preview_reports_the_plan_of_the_saved_settings() {
    let mut cfg = super::presets::dca_long_classic().config;
    cfg.symbol = "SOLUSDT".into();
    cfg.leverage = 2;
    if let StrategyParams::Dca(p) = &mut cfg.params {
        p.stop_margin_pct = Some(20.0);
    }
    let dto = super::validate::preview(&cfg, 57.49, 3);
    let pl = dto.stop_plan.expect("plan");
    assert_eq!((pl.source, pl.orders_before, pl.orders_after), ("leverage", 8, 3));
    assert!((pl.stop.distance_pct - 10.0).abs() < 1e-9);
    assert!(dto.error.is_none());
}

/// Owner's testnet, 14 Dec 2026: DCA Long Quick on SOLUSDT at 20x, two
/// safety orders from 1.5% (step scale 1.2, volume scale 1.5), TP 1%, and
/// his own 1% stop. The form refused it ("beyond the next safety order")
/// while the summary showed the stop. The own stop now drops the safety
/// orders past it, as rule L does, and the plan says 2 -> 0; the cycle the
/// bot opens (paper, backtest and the live mirror share `dca::open`) has no
/// safety order and its stop 1% below the average entry.
#[test]
fn the_owner_s_own_stop_inside_the_ladder_drops_the_safety_orders_like_rule_l() {
    let mut cfg = super::presets::dca_long_quick().config;
    cfg.symbol = "SOLUSDT".into();
    cfg.leverage = 20;
    let StrategyParams::Dca(p) = &mut cfg.params else { panic!() };
    p.max_so = 2;
    p.sl_pct = Some(1.0);
    assert_eq!(super::validate::validate(&cfg, 20), Ok(()));
    let plan = stop_rule::plan(&cfg).expect("a stop");
    assert_eq!(plan.source, "manual");
    assert!((plan.stop.distance_pct - 1.0).abs() < 1e-12);
    assert!((plan.stop.margin_loss_pct - 20.0).abs() < 1e-9);
    assert_eq!((plan.orders_before, plan.orders_after), (2, 0));

    let StrategyParams::Dca(p) = &cfg.params else { panic!() };
    let bars = slide();
    let c = CycleState::open_dca(&start(Side::Long, 20.0), p, &bars[0]).unwrap();
    let super::cycle::Engine::Dca(d) = &c.engine else { panic!("dca") };
    assert_eq!(d.max_so, 0);
    let stop = c.protective_stop().expect("the own stop rests on the exchange");
    assert!((stop - dca::sl_price(d.a, 1.0, 1.0)).abs() < 1e-9);

    // A stop between the first and the second safety order keeps one.
    let mut one = cfg.clone();
    let StrategyParams::Dca(q) = &mut one.params else { panic!() };
    q.sl_pct = Some(2.5);
    assert_eq!(super::validate::validate(&one, 20), Ok(()));
    let plan = stop_rule::plan(&one).unwrap();
    assert_eq!((plan.source, plan.orders_before, plan.orders_after), ("manual", 2, 1));

    // The leverage stop at 20x is the same 1%: the two rules agree.
    let mut lev = cfg.clone();
    let StrategyParams::Dca(q) = &mut lev.params else { panic!() };
    q.sl_pct = None;
    let plan = stop_rule::plan(&lev).unwrap();
    assert_eq!((plan.source, plan.orders_after), ("leverage", 0));
}

// Thin coins have a higher maintenance margin than the simulation assumes:
// Live is refused when Binance would liquidate before the stop, and the
// answer names a leverage that works.
#[test]
fn live_is_refused_when_the_coin_liquidates_before_the_stop() {
    let mut cfg = sample_bot().cfg;
    cfg.side = Side::Long;
    cfg.leverage = 10;
    let StrategyParams::Dca(p) = &mut cfg.params else { panic!() };
    (p.sl_pct, p.stop_margin_pct) = (Some(6.0), None);
    assert_eq!(stop_rule::live_margin_refusal(&cfg, 0.005), None, "9.5% to liquidation");
    // 10% margin, 5% maintenance: gone after 5.3%
    let code = stop_rule::live_margin_refusal(&cfg, 0.05).unwrap();
    assert_eq!(code, "liveStopPastLiquidation|10x|8x");
    cfg.leverage = 8;
    assert_eq!(stop_rule::live_margin_refusal(&cfg, 0.05), None);
    // rule L keeps its stop well inside even then
    cfg.leverage = 10;
    let StrategyParams::Dca(p) = &mut cfg.params else { panic!() };
    (p.sl_pct, p.stop_margin_pct) = (None, Some(20.0));
    assert_eq!(stop_rule::live_margin_refusal(&cfg, 0.05), None);
}
