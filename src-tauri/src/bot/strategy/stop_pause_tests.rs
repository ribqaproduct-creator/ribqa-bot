//! Owner decision 13 Dec 2026: a stop-loss exit pauses the bot until the
//! user resumes it. One decision (`driver::pause_after_stop`) for paper,
//! backtest and Live; the drawdown stop keeps ending the bot as before.

use super::backtest;
use super::cycle::CycleState;
use super::driver::{self, tests::{minute_bars, sample_bot}};
use super::model::{Bar, BotRunState, ExitReason, GridParams, GridRange, Side, Spacing, StrategyBot, StrategyParams};

/// Flat at 100, a 1-point-per-bar move of 30 points (down or up), then 60
/// flat bars where a restarted bot would open again.
fn path(down: bool) -> Vec<Bar> {
    let mut v = vec![(100.0, 100.0, 100.0, 100.0)];
    let mut px = 100.0_f64;
    for _ in 0..30 {
        let next = if down { px - 1.0 } else { px + 1.0 };
        v.push((px, px.max(next), px.min(next), next));
        px = next;
    }
    for _ in 0..60 {
        v.push((px, px, px, px));
    }
    minute_bars(&v)
}

fn dca_bot(side: Side) -> StrategyBot {
    let mut bot = sample_bot();
    bot.cfg.side = side;
    bot.cfg.leverage = 2;
    if let StrategyParams::Dca(p) = &mut bot.cfg.params {
        p.stop_margin_pct = Some(20.0);
    }
    bot
}

fn grid_bot(side: Side) -> StrategyBot {
    let mut bot = sample_bot();
    bot.cfg.side = side;
    bot.cfg.leverage = 3;
    bot.cfg.params = StrategyParams::Grid(GridParams {
        range: GridRange::Relative { lower_pct: 10.0, upper_pct: 10.0 },
        n_grids: 20,
        spacing: Spacing::Geom,
        stop_out_pct: None,
        trailing_up: false,
        trail_up_limit: None,
        take_profit_pct: None,
        max_duration_min: None,
        stop_margin_pct: Some(15.0),
    });
    bot
}

/// Walks `bars` as the paper engine does; returns (cycles opened, exits).
fn walk(bot: &mut StrategyBot, bars: &[Bar]) -> (u32, Vec<ExitReason>) {
    let mut cyc: Option<CycleState> = None;
    let (mut opened, mut exits) = (0, Vec::new());
    for b in bars {
        let out = driver::on_bar(bot, &mut cyc, b, None);
        opened += u32::from(out.opened.is_some());
        if let Some(c) = out.closed {
            exits.push(c.core.exit.unwrap());
        }
    }
    (opened, exits)
}

fn assert_paused(bot: StrategyBot, bars: &[Bar], exit: ExitReason) {
    let mut paper = bot.clone();
    let (opened, exits) = walk(&mut paper, bars);
    assert_eq!(exits, vec![exit], "one stop-loss exit, then nothing");
    assert_eq!(opened, 1, "no cycle after the stop");
    assert_eq!(paper.state, BotRunState::Stopped);
    let pause = paper.stop_pause.expect("paused after the stop");
    assert_eq!((pause.exit, pause.seq), (exit, 1));
    assert!(pause.pnl_quote.is_some_and(|p| p < 0.0) && pause.price.is_some_and(|p| p > 0.0), "{pause:?}");

    // Backtest: the same bars, the same pause.
    let r = backtest::run_with(&bot.cfg, bars, None).unwrap();
    assert_eq!(r.exits.get(exit.as_str()), Some(&1), "{:?}", r.exits);
    assert_eq!(r.closed_cycles, 1);
    assert_eq!(r.paused_after_stop_at, Some(pause.at_ms));
    assert_eq!(r.end_state, "stopped");
    assert!((r.cycles[0].pnl_quote - pause.pnl_quote.unwrap()).abs() < 1e-9);
    let period = super::robust::PeriodResult::from_result(&r, bars);
    assert_eq!(period.paused_after_stop_at, Some(pause.at_ms));
    assert_eq!(super::robust::summarize_starts(1, &[period]).paused_starts, 1);

    // Resume (Start): the pause clears and a new cycle opens on the next bar.
    let resume_at = bars[bars.len() - 2].open_ms;
    driver::arm(&mut paper, resume_at);
    assert!(paper.stop_pause.is_none());
    let (opened, _) = walk(&mut paper, &bars[bars.len() - 2..]);
    assert_eq!(opened, 1, "Resume starts a new cycle");
}

#[test]
fn a_dca_long_stop_pauses_the_bot() {
    assert_paused(dca_bot(Side::Long), &path(true), ExitReason::Sl);
}

#[test]
fn a_dca_short_stop_pauses_the_bot() {
    assert_paused(dca_bot(Side::Short), &path(false), ExitReason::Sl);
}

#[test]
fn a_manual_stop_loss_pauses_the_bot() {
    let mut bot = dca_bot(Side::Long);
    if let StrategyParams::Dca(p) = &mut bot.cfg.params {
        p.sl_pct = Some(8.0);
    }
    assert_paused(bot, &path(true), ExitReason::Sl);
}

#[test]
fn a_grid_long_stop_pauses_the_bot() {
    assert_paused(grid_bot(Side::Long), &path(true), ExitReason::Stop);
}

#[test]
fn a_grid_short_stop_pauses_the_bot() {
    assert_paused(grid_bot(Side::Short), &path(false), ExitReason::Stop);
}

#[test]
fn a_grid_band_stop_pauses_the_bot() {
    let mut bot = grid_bot(Side::Neutral);
    if let StrategyParams::Grid(p) = &mut bot.cfg.params {
        p.stop_margin_pct = None;
        p.stop_out_pct = Some(3.0);
    }
    assert_paused(bot, &path(true), ExitReason::Stop);
}

#[test]
fn the_drawdown_stop_still_ends_the_bot_without_a_stop_loss_pause() {
    let mut bot = sample_bot();
    bot.cfg.max_drawdown_pct = Some(5.0);
    let (_, exits) = walk(&mut bot, &path(true));
    assert_eq!(exits, vec![ExitReason::Ddstop]);
    assert_eq!(bot.state, BotRunState::Stopped);
    assert!(bot.stop_pause.is_none(), "the drawdown stop is not a stop-loss pause");
}

#[test]
fn a_take_profit_still_restarts() {
    let mut bot = sample_bot();
    let (opened, exits) = walk(&mut bot, &driver::tests::wave());
    assert!(exits.iter().filter(|e| **e == ExitReason::Tp).count() >= 2 && opened >= 3, "{exits:?}");
    assert!(bot.stop_pause.is_none());
}

/// Live decides through the same function: when the exchange stop fires
/// first, `strategy_live` pauses the bot with `driver::pause_after_stop`
/// instead of re-arming it, and Start goes through `driver::arm`.
#[test]
fn paper_backtest_and_live_share_the_pause_decision() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bot");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let driver_src = read("strategy/driver.rs");
    let settle = driver_src.find("fn settle(").unwrap();
    assert!(driver_src[settle..].contains("pause_after_stop(bot, exit,"));
    let live = read("strategy_live.rs").replace("\r\n", "\n");
    let live = &live[..live.find("#[cfg(test)]").unwrap()];
    assert_eq!(live.matches("driver::pause_after_stop(").count(), 1);
    assert!(!live.contains("b.state = bot.state;"), "Live no longer re-arms after its stop fills");
    assert!(read("strategy/commands.rs").contains("driver::arm(&mut bot, now_ms())"));
    assert!(read("strategy/backtest.rs").contains("driver::on_bar("));
    assert!(read("strategy/engine.rs").contains("driver::on_bar("));
}

/// The exchange stop stands for one exit: Live books its fill as that exit,
/// so a drawdown stop ends the bot there with no stop-loss pause.
#[test]
fn the_protective_stop_names_its_exit() {
    let bars = path(true);
    for (bot, want) in [(dca_bot(Side::Long), ExitReason::Sl), (grid_bot(Side::Long), ExitReason::Stop)] {
        let mut b = bot;
        let mut cyc: Option<CycleState> = None;
        driver::on_bar(&mut b, &mut cyc, &bars[0], None);
        driver::on_bar(&mut b, &mut cyc, &bars[1], None);
        let c = cyc.expect("open");
        let (px, exit) = c.protective_stop_exit().expect("a stop");
        assert_eq!(Some(px), c.protective_stop());
        assert_eq!(exit, want);
    }
    // a drawdown stop nearer than the stop loss
    let mut b = dca_bot(Side::Long);
    b.cfg.max_drawdown_pct = Some(1.0);
    let mut cyc: Option<CycleState> = None;
    driver::on_bar(&mut b, &mut cyc, &bars[0], None);
    assert_eq!(cyc.unwrap().protective_stop_exit().map(|x| x.1), Some(ExitReason::Ddstop));
    let mut ended = sample_bot();
    assert!(!driver::pause_after_stop(&mut ended, ExitReason::Ddstop, 1, 0, None, None), "no pause for the drawdown stop");
    assert!(ended.stop_pause.is_none());
}

/// A Live stop fill whose close waited for a price: the pause shows no
/// result until the close settles, then the cycle's own result.
#[test]
fn a_pending_live_close_fills_in_the_pause_result() {
    let bars = path(true);
    let mut b = dca_bot(Side::Long);
    let mut cyc: Option<CycleState> = None;
    driver::on_bar(&mut b, &mut cyc, &bars[0], None);
    let seq = cyc.as_ref().unwrap().core.seq;
    assert!(driver::pause_after_stop(&mut b, ExitReason::Sl, seq, 5, Some(95.0), None));
    assert_eq!(b.stop_pause.unwrap().pnl_quote, None);
    let (closed, _) = driver::force_close(&mut b, &mut cyc, 95.0, 6, ExitReason::Sl).unwrap();
    assert_eq!(b.stop_pause.unwrap().pnl_quote, Some(closed.core.cash));
    assert!(closed.core.cash < 0.0);
}
