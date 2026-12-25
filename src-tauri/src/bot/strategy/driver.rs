//! Pure bot driver: one closed bar at a time, decides whether a new cycle
//! starts (start condition, restart policy, gates, size-down), walks the
//! open cycle, applies the per-bot drawdown stop, and keeps the accounting.
//! The engine feeds it bars and persists what it returns; tests feed it
//! bars directly (no network, no Tauri).

use super::accounting;
use super::costs::CostModel;
use super::cycle::{step_bar, CycleStart, CycleState};
use super::model::{
    Bar, BotRunState, CrossDir, ExitReason, Fill, StartCondition, StopPause, StrategyBot, StrategyParams,
};

/// A gap between consecutive bars longer than this writes a note.
pub const DATA_GAP_NOTE_MS: u64 = 5 * 60_000;
/// A grid whose start is outside its stop band retries once an hour.
pub const GRID_RETRY_MS: u64 = 3_600_000;

/// Pure: the open cycle's P&L (USDT) at which the bot's drawdown stop fires;
/// None without that stop. Set before every bar and again on restore: it is
/// not stored with the cycle, and without it the real stop would rest at the
/// farther stop loss until the first bar after a restart.
pub fn dd_floor(bot: &StrategyBot) -> Option<f64> {
    bot.cfg
        .max_drawdown_pct
        .filter(|p| *p > 0.0)
        .map(|pct| bot.peak_equity - pct / 100.0 * bot.cfg.budget - bot.cfg.budget - bot.realized_quote)
}

/// One bar-close equity sample of a bot with an open (or just closed) cycle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EquityPoint {
    pub ts: u64,
    pub equity: f64,
    pub margin: f64,
    pub reserved: f64,
}

#[derive(Debug, Default)]
pub struct BarOutcome {
    /// Fills of this bar, tagged with their cycle seq.
    pub events: Vec<(u32, Fill)>,
    /// Seq of a cycle opened on this bar.
    pub opened: Option<u32>,
    /// A cycle that closed on this bar (final state).
    pub closed: Option<CycleState>,
    /// (note key, detail).
    pub notes: Vec<(&'static str, Option<String>)>,
    pub equity: Option<EquityPoint>,
}

/// The engine walks closed 1-minute bars (`klines`, interval 1m).
pub const BAR_MS: u64 = 60_000;

/// What a running bot without a cycle waits for, from the driver's own
/// conditions: shown as the bot's State and written to its Log at Start.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    /// "nextBar": the first bar that opens after Start (or after a cycle)
    /// has to close; "priceCross": the start price has not been crossed;
    /// "cooldown": the restart pause after the last cycle.
    pub reason: &'static str,
    /// When the driver next decides (ms): the close of that bar.
    pub at_ms: u64,
    /// The start price and direction of a price-cross start.
    pub price: Option<f64>,
    pub direction: Option<CrossDir>,
}

/// Close of the first bar whose open is at or after `next_decision_ms`, and
/// not before the next bar close after `now`.
pub fn next_decision_close_ms(next_decision_ms: u64, now: u64) -> u64 {
    let first = next_decision_ms.div_ceil(BAR_MS) * BAR_MS + BAR_MS;
    first.max(now.div_ceil(BAR_MS) * BAR_MS)
}

/// Pure: what an Armed bot with no cycle waits for at `now`.
pub fn waiting(bot: &StrategyBot, now: u64) -> Waiting {
    let at_ms = next_decision_close_ms(bot.next_decision_ms, now);
    if let StartCondition::PriceCross { price, direction } = bot.cfg.start {
        if !bot.start_triggered {
            return Waiting { reason: "priceCross", at_ms, price: Some(price), direction: Some(direction) };
        }
    }
    let reason = if bot.cycles_done > 0 && bot.next_decision_ms > now { "cooldown" } else { "nextBar" };
    Waiting { reason, at_ms, price: None, direction: None }
}

/// Whether the bot may open new cycles at all (Armed or running a cycle).
pub fn is_running(state: BotRunState) -> bool {
    matches!(state, BotRunState::Armed | BotRunState::InCycle | BotRunState::Paused)
}

fn crossed(start: &StartCondition, bar: &Bar) -> bool {
    match start {
        StartCondition::Immediately => true,
        StartCondition::PriceCross { price, direction } => match direction {
            CrossDir::Up => bar.h >= *price,
            CrossDir::Down => bar.l <= *price,
        },
    }
}

/// Tries to open a cycle on `bar`. `gate` = a reason new cycles are held
/// (kill switch, breaker, membership, BTC break, stale price).
fn try_start(
    bot: &mut StrategyBot,
    bar: &Bar,
    gate: Option<&'static str>,
    out: &mut BarOutcome,
) -> Option<CycleState> {
    let cfg = bot.cfg.clone();
    if !matches!(cfg.start, StartCondition::Immediately) && !bot.start_triggered {
        // The cross is known at this bar's close: the cycle opens next bar.
        if crossed(&cfg.start, bar) {
            bot.start_triggered = true;
            bot.next_decision_ms = bar.end_ms();
        }
        return None;
    }
    if let Some(end) = cfg.restart.end_at_ms {
        if bar.open_ms >= end {
            bot.state = BotRunState::Stopped;
            out.notes.push(("endReached", None));
            return None;
        }
    }
    if let Some(max) = cfg.restart.max_cycles {
        if bot.chain_cycles >= max {
            bot.state = BotRunState::Stopped;
            out.notes.push(("maxCyclesReached", None));
            return None;
        }
    }
    if let Some(reason) = gate {
        out.notes.push((reason, None));
        return None;
    }
    if let Some((lo, hi)) = cfg.restart.price_band {
        if bar.o < lo || bar.o > hi {
            out.notes.push(("priceBandWait", None));
            return None;
        }
    }
    // The per-bot drawdown stop is measured from the lifetime equity peak.
    // A bot already at or beyond it (stopped by it, then started again)
    // would open a cycle only for the bar-close check to close it at once,
    // paying the entry and exit fees every time: hold it instead.
    if let Some(pct) = cfg.max_drawdown_pct.filter(|p| *p > 0.0) {
        let eq = accounting::equity(cfg.budget, bot.realized_quote, 0.0);
        if bot.peak_equity.max(eq) - eq >= pct / 100.0 * cfg.budget {
            bot.state = BotRunState::Stopped;
            out.notes.push(("ddStop", None));
            return None;
        }
    }
    let scale = accounting::size_down(cfg.budget, bot.realized_quote);
    // The symbol's own smallest order at this bar's open (lot step, minQty,
    // MIN_NOTIONAL), or the 5 USDT fallback when its rules are not known.
    let floor = super::limits::order_floor(bot.symbol_min.as_ref(), bar.o);
    let smallest = super::validate::smallest_order_notional(&cfg);
    // A full-size order already under the symbol's minimum: the bot was
    // saved before paper applied it. It stops (not dead); the save or the
    // Start now refuses it with the numbers.
    if smallest < floor - 1e-9 {
        bot.state = BotRunState::Stopped;
        out.notes.push(("symbolMinimumNotMet", Some(format!("{floor:.2}"))));
        return None;
    }
    // Losses shrink every order by `scale`. Below 1% of the budget, or once
    // the smallest order falls under the exchange minimum (a real venue
    // would refuse it; paper must not fill it), the bot is done.
    let below_min = smallest * scale < floor - 1e-9;
    if accounting::is_dead(scale) || below_min {
        bot.state = BotRunState::Dead;
        bot.dead_reason = Some(ExitReason::SizeDown);
        out.notes.push((if accounting::is_dead(scale) { "sizeDownDead" } else { "sizeDownBelowMin" }, None));
        return None;
    }
    let st = CycleStart {
        bot_id: &bot.id,
        seq: bot.cycles_done + 1,
        side: cfg.side,
        budget: cfg.budget,
        leverage: f64::from(cfg.leverage.max(1)),
        size_factor: scale,
        costs: CostModel::for_market(cfg.market),
        max_duration_min: cfg.params.max_duration_min(),
        lot_step: bot.symbol_min.map(|m| m.step),
    };
    let opened = match &cfg.params {
        StrategyParams::Dca(p) => CycleState::open_dca(&st, p, bar),
        StrategyParams::Grid(p) => CycleState::open_grid(&st, p, bar),
    };
    match opened {
        // An absolute-range grid passed its liquidation check at the range's
        // mid; at this start its worst-case inventory would liquidate inside
        // the stop band. Held like an out-of-band start (retried hourly).
        Ok(_) if matches!(&cfg.params, StrategyParams::Grid(p) if !super::validate::grid_liq_clear_at(&cfg, p, bar.o)) => {
            bot.next_decision_ms = bar.open_ms + GRID_RETRY_MS;
            out.notes.push(("gridLiqInsideBand", None));
            None
        }
        Ok(c) => {
            bot.chain_cycles += 1;
            bot.state = BotRunState::InCycle;
            out.opened = Some(c.core.seq);
            Some(c)
        }
        Err("gridStartOutsideBand") => {
            bot.next_decision_ms = bar.open_ms + GRID_RETRY_MS;
            out.notes.push(("gridStartOutsideBand", None));
            None
        }
        Err(code) => {
            bot.state = BotRunState::Stopped;
            out.notes.push((code, None));
            None
        }
    }
}

/// Owner decision 13 Dec 2026 (stop-leverage exploratory run, to be
/// re-checked on live data): a stop-loss exit (rule-L stop, manual stop
/// loss, grid stop) pauses the bot. It opens no new cycle until the user
/// presses Start (Resume), which clears the pause. The one place that
/// decides this for paper, backtest and Live (`strategy_live` calls it when
/// the exchange stop fires before the simulation sees it). A dead bot stays
/// dead. Returns true when the bot was paused.
pub fn pause_after_stop(bot: &mut StrategyBot, exit: ExitReason, seq: u32, at_ms: u64, price: Option<f64>, pnl_quote: Option<f64>) -> bool {
    if !exit.is_stop() || bot.state == BotRunState::Dead {
        return false;
    }
    bot.state = BotRunState::Stopped;
    bot.stop_pause = Some(StopPause { at_ms, exit, seq, price, pnl_quote });
    true
}

/// Start (and Resume after a stop-loss pause): the bot may open a new cycle
/// from `now`; the pause, the cycle chain and the price-cross trigger reset.
pub fn arm(bot: &mut StrategyBot, now: u64) {
    bot.state = BotRunState::Armed;
    bot.next_decision_ms = now;
    bot.chain_cycles = 0;
    bot.start_triggered = false;
    bot.stop_pause = None;
}

/// Settles a closed cycle into the bot and applies the restart policy.
fn settle(bot: &mut StrategyBot, c: &CycleState, bar: &Bar, out: &mut BarOutcome) {
    bot.realized_quote += c.core.cash;
    bot.cycles_done += 1;
    let exit = c.core.exit.unwrap_or(ExitReason::Manual);
    let exit_px = out.events.iter().rev().find(|(s, _)| *s == c.core.seq).map(|(_, f)| f.price);
    if pause_after_stop(bot, exit, c.core.seq, bar.close_ms, exit_px, Some(c.core.cash)) {
        out.notes.push(("pausedAfterStop", None));
        bot.next_decision_ms = bar.end_ms();
        return;
    }
    let policy = &bot.cfg.restart;
    let running = is_running(bot.state);
    bot.state = if bot.state == BotRunState::Dead {
        BotRunState::Dead
    } else if exit == ExitReason::Liq && !policy.after_liquidation {
        bot.dead_reason = Some(ExitReason::Liq);
        BotRunState::Dead
    } else if exit == ExitReason::Ddstop {
        out.notes.push(("ddStop", None));
        BotRunState::Stopped
    } else if !running
        || matches!(
            exit,
            ExitReason::Manual
                | ExitReason::KeyResetBookClose
                | ExitReason::DailyStop
                | ExitReason::PortfolioDd
                | ExitReason::RemoteKill
                | ExitReason::End
        )
    {
        BotRunState::Stopped
    } else if policy.max_cycles.is_some_and(|m| bot.chain_cycles >= m) {
        out.notes.push(("maxCyclesReached", None));
        BotRunState::Stopped
    } else {
        if policy.cooldown_min > 0 {
            out.notes.push(("cooldown", Some(policy.cooldown_min.to_string())));
        }
        BotRunState::Armed
    };
    bot.next_decision_ms = bar.end_ms() + u64::from(policy.cooldown_min) * 60_000;
}

/// One closed bar for one bot.
pub fn on_bar(
    bot: &mut StrategyBot,
    cycle: &mut Option<CycleState>,
    bar: &Bar,
    gate: Option<&'static str>,
) -> BarOutcome {
    let mut out = BarOutcome::default();
    let mut first = false;
    if cycle.is_none() {
        if !is_running(bot.state) {
            return out;
        }
        if bar.open_ms < bot.next_decision_ms {
            // A cooldown (or an hourly grid retry) is idle life of a running
            // bot: it counts towards utilisation like any other idle bar.
            if bot.cycles_done > 0 {
                accounting::add_bar(&mut bot.util, 0.0, 0.0);
            }
            return out;
        }
        match try_start(bot, bar, gate, &mut out) {
            Some(c) => {
                *cycle = Some(c);
                first = true;
            }
            None => {
                // An idle running bot after its first cycle still counts
                // towards utilisation (cooldowns included).
                if bot.cycles_done > 0 && is_running(bot.state) {
                    accounting::add_bar(&mut bot.util, 0.0, 0.0);
                }
                return out;
            }
        }
    }
    let Some(c) = cycle.as_mut() else {
        return out;
    };
    if !first && c.core.last_bar_close_ms > 0 && bar.open_ms > c.core.last_bar_close_ms + 1 + DATA_GAP_NOTE_MS {
        out.notes.push(("strategyDataGap", Some(((bar.open_ms - c.core.last_bar_close_ms - 1) / 60_000).to_string())));
    }
    let fund_unknown_before = c.core.funding_unknown;
    let seq = c.core.seq;
    c.core.dd_floor = dd_floor(bot);
    out.events
        .extend(step_bar(c, bar, first).into_iter().map(|f| (seq, f)));
    if c.core.funding_unknown && !fund_unknown_before {
        out.notes.push(("fundingUnknown", None));
    }
    // Per-bot drawdown stop on bar-close MTM.
    if c.is_open() {
        if let Some(pct) = bot.cfg.max_drawdown_pct.filter(|p| *p > 0.0) {
            let eq = accounting::equity(bot.cfg.budget, bot.realized_quote, c.mtm(bar.c));
            let peak = bot.peak_equity.max(eq);
            if peak - eq >= pct / 100.0 * bot.cfg.budget {
                c.core.now_ms = bar.close_ms;
                c.close_market(bar.c, ExitReason::Ddstop);
                out.events
                    .extend(c.drain_events().into_iter().map(|f| (seq, f)));
            }
        }
    }
    let margin = if c.is_open() { c.margin() } else { 0.0 };
    let reserved = if c.is_open() { c.committed() } else { 0.0 };
    accounting::add_bar(&mut bot.util, margin, reserved);
    if !c.is_open() {
        let closed = cycle.take().expect("cycle present");
        settle(bot, &closed, bar, &mut out);
        out.closed = Some(closed);
    }
    let open_mtm = cycle.as_ref().map(|c| c.mtm(bar.c)).unwrap_or(0.0);
    let eq = accounting::equity(bot.cfg.budget, bot.realized_quote, open_mtm);
    accounting::mark(bot, eq);
    out.equity = Some(EquityPoint {
        ts: bar.close_ms,
        equity: eq,
        margin,
        reserved,
    });
    out
}

/// Closes an open cycle now at `ref_px` (manual, kill switch, breaker,
/// remote kill), settles it and stops the bot. Returns the fills.
pub fn force_close(
    bot: &mut StrategyBot,
    cycle: &mut Option<CycleState>,
    ref_px: f64,
    now_ms: u64,
    reason: ExitReason,
) -> Option<(CycleState, Vec<Fill>)> {
    let c = cycle.as_mut()?;
    c.core.now_ms = now_ms;
    c.close_market(ref_px, reason);
    let fills = c.drain_events();
    let closed = cycle.take()?;
    bot.realized_quote += closed.core.cash;
    bot.cycles_done += 1;
    // A Live stop fill whose close waited for a price: its result is known now.
    if let Some(p) = bot.stop_pause.as_mut().filter(|p| p.seq == closed.core.seq && p.pnl_quote.is_none()) {
        p.pnl_quote = Some(closed.core.cash);
    }
    if bot.state != BotRunState::Dead {
        bot.state = BotRunState::Stopped;
    }
    let eq = accounting::equity(bot.cfg.budget, bot.realized_quote, 0.0);
    accounting::mark(bot, eq);
    Some((closed, fills))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::bot::strategy::model::{
        DcaParams, MarketKind, RestartPolicy, Side, StrategyConfig, Utilisation,
    };

    pub(crate) fn dca_params() -> DcaParams {
        DcaParams {
            base_order: Some(100.0),
            safety_order: Some(100.0),
            base_weight: None,
            safety_weight: None,
            max_so: 2,
            so_step_pct: 2.0,
            step_scale: 1.0,
            volume_scale: 1.0,
            tp_pct: 2.0,
            trailing_pct: None,
            sl_pct: None,
            max_duration_min: None,
            stop_margin_pct: None,
        }
    }

    pub(crate) fn sample_bot() -> StrategyBot {
        let cfg = StrategyConfig {
            schema_version: 1,
            name: "t".into(),
            exchange_id: "binance".into(),
            market: MarketKind::Futures,
            symbol: "SYNUSDT".into(),
            side: Side::Long,
            budget: 1000.0,
            leverage: 1,
            start: StartCondition::Immediately,
            restart: RestartPolicy::default(),
            max_drawdown_pct: None,
            pause_on_btc_break: true,
            pause_in_btc_downtrend: false,
            portfolio_breaker: true,
            params: StrategyParams::Dca(dca_params()),
            preset_id: None,
        };
        StrategyBot {
            id: "sb_abcdefghijkl".into(),
            cfg,
            state: BotRunState::Armed,
            created_at: 0,
            cycles_done: 0,
            realized_quote: 0.0,
            peak_equity: 1000.0,
            max_dd_quote: 0.0,
            dead_reason: None,
            stop_pause: None,
            next_decision_ms: 0,
            chain_cycles: 0,
            start_triggered: false,
            util: Utilisation::default(),
            archived_at: None,
            symbol_min: None,
        }
    }

    pub(crate) fn minute_bars(ohlc: &[(f64, f64, f64, f64)]) -> Vec<Bar> {
        ohlc.iter()
            .enumerate()
            .map(|(i, (o, h, l, c))| Bar {
                open_ms: 1_700_000_000_000 - (1_700_000_000_000 % 60_000) + i as u64 * 60_000,
                close_ms: 1_700_000_000_000 - (1_700_000_000_000 % 60_000) + i as u64 * 60_000 + 59_999,
                o: *o,
                h: *h,
                l: *l,
                c: *c,
                funding_rate: None,
                funding_unknown: false,
            })
            .collect()
    }

    /// A wavy series that drives several DCA cycles (SO fills and TPs).
    pub(crate) fn wave() -> Vec<Bar> {
        let mut v = Vec::new();
        let mut px = 100.0_f64;
        for i in 0..400 {
            let drift = ((i as f64) / 17.0).sin() * 0.9;
            let o = px;
            let c = (px + drift).max(1.0);
            let h = o.max(c) + 0.4;
            let l = o.min(c) - 0.4;
            v.push((o, h, l, c));
            px = c;
        }
        minute_bars(&v)
    }

    /// BTCUSDT futures rules, 7 Dec 2026 (step 0.001, minQty 0.001,
    /// MIN_NOTIONAL 50): 92.66 USDT at 46,327.7.
    fn btc_min() -> crate::bot::strategy::limits::SymbolMinimum {
        crate::bot::strategy::limits::SymbolMinimum { min_qty: 0.001, step: 0.001, min_notional: 50.0 }
    }

    #[test]
    fn paper_applies_the_btc_minimum_not_the_flat_five_usdt() {
        let px = 46_327.7;
        let bar = |o: f64| minute_bars(&[(o, o * 1.001, o * 0.999, o)]);
        // 50 USDT orders: above the old 5 USDT floor, below BTC's 92.66.
        let mut bot = sample_bot();
        bot.cfg.symbol = "BTCUSDT".into();
        if let StrategyParams::Dca(p) = &mut bot.cfg.params {
            (p.base_order, p.safety_order) = (Some(50.0), Some(50.0));
        }
        let mut cycle = None;
        let out = on_bar(&mut bot.clone(), &mut cycle, &bar(px)[0], None);
        assert!(out.opened.is_some(), "without rules the 5 USDT fallback applies");
        let mut cycle = None;
        bot.symbol_min = Some(btc_min());
        let out = on_bar(&mut bot, &mut cycle, &bar(px)[0], None);
        assert!(out.opened.is_none() && cycle.is_none());
        assert_eq!(bot.state, BotRunState::Stopped, "stopped, not dead: the save refuses it now");
        assert_eq!(out.notes, vec![("symbolMinimumNotMet", Some("92.66".to_string()))]);
        assert_eq!(
            super::super::validate::below_symbol_floor(&bot.cfg, &btc_min(), px),
            Err("paperOrderBelowSymbolMin|92.66|46327.7".to_string())
        );
    }

    #[test]
    fn paper_quantities_are_whole_lot_steps() {
        let px = 46_327.7;
        let mut bot = sample_bot();
        bot.cfg.symbol = "BTCUSDT".into();
        if let StrategyParams::Dca(p) = &mut bot.cfg.params {
            (p.base_order, p.safety_order) = (Some(150.0), Some(150.0));
        }
        bot.symbol_min = Some(btc_min());
        let mut cycle = None;
        let bars = minute_bars(&[(px, px * 1.0005, px * 0.9995, px)]);
        on_bar(&mut bot, &mut cycle, &bars[0], None);
        let c = cycle.expect("opened");
        // 150 USDT at ~46,337 (slippage) is 0.003237 BTC: filled as 0.003.
        let q = c.signed_qty();
        assert!((q - 0.003).abs() < 1e-12, "{q}");
        for o in c.open_orders().iter().filter(|o| matches!(o.role, crate::bot::strategy::model::OrderRole::Safety(_))) {
            let steps = o.qty / 0.001;
            assert!((steps - steps.round()).abs() < 1e-6, "{} is not on the step", o.qty);
        }
    }

    fn run(bot: &mut StrategyBot, cycle: &mut Option<CycleState>, bars: &[Bar]) -> Vec<(u32, String, f64)> {
        let mut log = Vec::new();
        for b in bars {
            let out = on_bar(bot, cycle, b, None);
            for (seq, f) in out.events {
                log.push((seq, f.client_id, f.price));
            }
        }
        log
    }

    #[test]
    fn restart_mid_stream_is_identical_to_an_uninterrupted_run() {
        let bars = wave();
        let mut a = sample_bot();
        let mut ca = None;
        let full = run(&mut a, &mut ca, &bars);
        assert!(a.cycles_done >= 2, "wave should complete cycles: {}", a.cycles_done);

        let mut b = sample_bot();
        let mut cb = None;
        let mut part = run(&mut b, &mut cb, &bars[..173]);
        // Simulated app restart: everything goes through its stored form.
        let b_json = serde_json::to_string(&b).unwrap();
        let c_json = serde_json::to_string(&cb).unwrap();
        let mut b2: StrategyBot = serde_json::from_str(&b_json).unwrap();
        let mut cb2: Option<CycleState> = serde_json::from_str(&c_json).unwrap();
        part.extend(run(&mut b2, &mut cb2, &bars[173..]));
        assert_eq!(full, part, "no double or lost fill across a restart");
        assert_eq!(a.realized_quote, b2.realized_quote);
        assert_eq!(a.cycles_done, b2.cycles_done);
    }

    #[test]
    fn a_stopped_bot_opens_nothing_but_manages_its_open_cycle() {
        let bars = wave();
        let mut bot = sample_bot();
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &bars[0], None);
        assert!(cyc.is_some());
        bot.state = BotRunState::Stopped;
        let mut closed = false;
        for b in &bars[1..] {
            let out = on_bar(&mut bot, &mut cyc, b, None);
            closed |= out.closed.is_some();
            if closed {
                assert!(cyc.is_none());
                assert_eq!(bot.state, BotRunState::Stopped);
            }
        }
        assert!(closed);
        assert_eq!(bot.cycles_done, 1, "never re-armed after the stop");
    }

    #[test]
    fn gate_holds_new_cycles_with_a_note() {
        let bars = wave();
        let mut bot = sample_bot();
        let mut cyc = None;
        let out = on_bar(&mut bot, &mut cyc, &bars[0], Some("btcBreak"));
        assert!(cyc.is_none());
        assert_eq!(out.notes[0].0, "btcBreak");
    }

    #[test]
    fn cooldown_and_max_cycles_are_respected() {
        let bars = wave();
        let mut bot = sample_bot();
        bot.cfg.restart.max_cycles = Some(1);
        let mut cyc = None;
        run(&mut bot, &mut cyc, &bars);
        assert_eq!(bot.cycles_done, 1);
        assert_eq!(bot.state, BotRunState::Stopped);

        let mut bot = sample_bot();
        bot.cfg.restart.cooldown_min = 30;
        let mut cyc = None;
        let mut opens = Vec::new();
        let mut last_close = None;
        for b in &bars {
            let out = on_bar(&mut bot, &mut cyc, b, None);
            if out.opened.is_some() {
                if let Some(t) = last_close {
                    assert!(b.open_ms >= t + 30 * 60_000, "cooldown violated");
                }
                opens.push(b.open_ms);
            }
            if out.closed.is_some() {
                last_close = Some(b.end_ms());
            }
        }
        assert!(opens.len() >= 2);
    }

    #[test]
    fn price_cross_opens_on_the_bar_after_the_cross() {
        let bars = wave();
        let mut bot = sample_bot();
        let target = bars[5].l + 0.01;
        bot.cfg.start = StartCondition::PriceCross {
            price: target,
            direction: CrossDir::Down,
        };
        let mut cyc = None;
        let mut opened_at = None;
        for (i, b) in bars.iter().enumerate() {
            if on_bar(&mut bot, &mut cyc, b, None).opened.is_some() {
                opened_at = Some(i);
                break;
            }
        }
        let first_cross = bars.iter().position(|b| b.l <= target).unwrap();
        assert_eq!(opened_at, Some(first_cross + 1));
    }

    #[test]
    fn drawdown_stop_closes_and_stops_the_bot() {
        let mut bot = sample_bot();
        bot.cfg.max_drawdown_pct = Some(1.0);
        bot.cfg.params = StrategyParams::Dca(DcaParams {
            max_so: 0,
            safety_order: None,
            ..dca_params()
        });
        let bars = minute_bars(&[
            (100.0, 100.1, 99.9, 100.0),
            (100.0, 100.0, 80.0, 81.0),
            (81.0, 82.0, 80.0, 81.0),
        ]);
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &bars[0], None);
        let out = on_bar(&mut bot, &mut cyc, &bars[1], None);
        let closed = out.closed.expect("closed by the dd stop");
        assert_eq!(closed.core.exit, Some(ExitReason::Ddstop));
        assert_eq!(bot.state, BotRunState::Stopped);
        assert!(out.notes.iter().any(|n| n.0 == "ddStop"));
    }

    // A drawdown stop checked only at the bar close would overshoot its level.
    #[test]
    fn drawdown_stop_fills_at_its_level_inside_a_long_bar() {
        let mut bot = sample_bot();
        bot.cfg.max_drawdown_pct = Some(10.0);
        bot.cfg.params = StrategyParams::Dca(DcaParams {
            base_order: Some(1000.0),
            max_so: 0,
            safety_order: None,
            ..dca_params()
        });
        let bars = minute_bars(&[(100.0, 100.1, 99.9, 100.0), (100.0, 100.0, 50.0, 55.0)]);
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &bars[0], None);
        let out = on_bar(&mut bot, &mut cyc, &bars[1], None);
        let closed = out.closed.expect("closed by the dd stop");
        assert_eq!(closed.core.exit, Some(ExitReason::Ddstop));
        // 10% of 1000 plus fees and slippage, nowhere near the -450 at the close.
        let loss = -closed.core.cash;
        assert!((100.0..103.0).contains(&loss), "loss {loss}");
        assert_eq!(bot.state, BotRunState::Stopped);
    }

    // A down bar touching both the TP and the drawdown level: adverse first,
    // the stop fills (never the TP and a re-arm).
    #[test]
    fn drawdown_stop_wins_the_intrabar_tie_like_a_stop_loss() {
        let mk = |lev: u8, dd: f64, sl: Option<f64>| {
            let mut bot = sample_bot();
            bot.cfg.leverage = lev;
            bot.cfg.max_drawdown_pct = Some(dd);
            bot.cfg.params = StrategyParams::Dca(DcaParams {
                base_order: Some(1000.0),
                max_so: 0,
                safety_order: None,
                sl_pct: sl,
                ..dca_params()
            });
            bot
        };
        let bars = minute_bars(&[(100.0, 100.1, 99.9, 100.0), (100.0, 103.0, 85.0, 95.0)]);
        for (lev, dd, sl, band) in [(1, 10.0, None, 100.0..103.0), (2, 10.0, None, 100.0..103.0), (1, 5.0, Some(10.0), 50.0..53.0)] {
            let mut bot = mk(lev, dd, sl);
            let mut cyc = None;
            on_bar(&mut bot, &mut cyc, &bars[0], None);
            let out = on_bar(&mut bot, &mut cyc, &bars[1], None);
            let closed = out.closed.expect("closed in the bar");
            assert_eq!(closed.core.exit, Some(ExitReason::Ddstop), "{lev}x dd {dd} sl {sl:?}");
            let loss = -closed.core.cash;
            assert!(band.contains(&loss), "{lev}x: loss {loss}");
            assert_eq!(bot.state, BotRunState::Stopped);
        }
    }

    #[test]
    fn cooldown_bars_count_towards_utilisation() {
        // accounting::Utilisation::bars = "bars of life, cooldowns included".
        let bars = wave();
        let mut bot = sample_bot();
        bot.cfg.restart.cooldown_min = 30;
        let mut cyc = None;
        let mut first_open = None;
        for (i, b) in bars.iter().enumerate() {
            if on_bar(&mut bot, &mut cyc, b, None).opened.is_some() && first_open.is_none() {
                first_open = Some(i);
            }
        }
        assert!(bot.cycles_done >= 2);
        let life = (bars.len() - first_open.unwrap()) as f64;
        assert_eq!(bot.util.bars, life, "every bar from the first start is a bar of life");
    }

    #[test]
    fn a_sized_down_order_below_the_exchange_minimum_ends_the_bot_with_a_reason() {
        let mut bot = sample_bot();
        bot.cfg.params = StrategyParams::Dca(DcaParams {
            max_so: 0,
            safety_order: None,
            ..dca_params()
        });
        let full = crate::bot::strategy::validate::smallest_order_notional(&bot.cfg);
        assert!(full >= crate::bot::strategy::limits::MIN_ORDER_NOTIONAL);
        // losses leave a size factor that puts the smallest order just under 5
        let factor = (crate::bot::strategy::limits::MIN_ORDER_NOTIONAL * 0.99) / full;
        bot.realized_quote = -(1.0 - factor) * bot.cfg.budget;
        bot.next_decision_ms = 0;
        let bars = minute_bars(&[(100.0, 100.1, 99.9, 100.0)]);
        let mut cyc = None;
        let out = on_bar(&mut bot, &mut cyc, &bars[0], None);
        assert!(cyc.is_none() && out.opened.is_none(), "no sub-minimum order is filled");
        assert_eq!(bot.state, BotRunState::Dead);
        assert_eq!(bot.dead_reason, Some(ExitReason::SizeDown));
        assert_eq!(ExitReason::parse("sizeDown"), Some(ExitReason::SizeDown));
    }

    #[test]
    fn a_restart_beyond_the_drawdown_stop_opens_no_fee_burning_cycle() {
        let mut bot = sample_bot();
        bot.cfg.max_drawdown_pct = Some(1.0);
        bot.cfg.params = StrategyParams::Dca(DcaParams {
            max_so: 0,
            safety_order: None,
            ..dca_params()
        });
        let bars = minute_bars(&[
            (100.0, 100.1, 99.9, 100.0),
            (100.0, 100.0, 80.0, 81.0),
            (81.0, 82.0, 80.0, 81.0),
            (81.0, 82.0, 80.0, 81.0),
        ]);
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &bars[0], None);
        on_bar(&mut bot, &mut cyc, &bars[1], None);
        assert_eq!(bot.state, BotRunState::Stopped);
        let realized = bot.realized_quote;
        let done = bot.cycles_done;
        // the user presses Start (strategy_start)
        bot.state = BotRunState::Armed;
        bot.next_decision_ms = 0;
        bot.chain_cycles = 0;
        let out = on_bar(&mut bot, &mut cyc, &bars[2], None);
        assert!(out.opened.is_none() && out.closed.is_none(), "no open-and-close in one bar");
        assert!(cyc.is_none());
        assert_eq!(bot.realized_quote, realized, "no fees paid");
        assert_eq!(bot.cycles_done, done);
        assert_eq!(bot.state, BotRunState::Stopped);
        assert!(out.notes.iter().any(|n| n.0 == "ddStop"));
        // a raised stop lets it run again
        bot.cfg.max_drawdown_pct = Some(50.0);
        bot.state = BotRunState::Armed;
        assert!(on_bar(&mut bot, &mut cyc, &bars[3], None).opened.is_some());
    }

    #[test]
    fn liquidation_kills_the_bot_by_default() {
        let mut bot = sample_bot();
        bot.cfg.side = Side::Short;
        bot.cfg.leverage = 10;
        bot.cfg.params = StrategyParams::Dca(DcaParams {
            base_order: Some(5000.0),
            safety_order: None,
            max_so: 0,
            tp_pct: 5.0,
            ..dca_params()
        });
        let bars = minute_bars(&[
            (100.0, 100.5, 99.6, 100.1),
            (100.1, 112.0, 100.0, 111.0),
            (111.0, 111.0, 111.0, 111.0),
        ]);
        let mut cyc = None;
        for b in &bars {
            on_bar(&mut bot, &mut cyc, b, None);
        }
        assert_eq!(bot.state, BotRunState::Dead);
        assert_eq!(bot.dead_reason, Some(ExitReason::Liq));
        assert!((bot.realized_quote + 502.5).abs() < 1e-9);
        assert_eq!(bot.cycles_done, 1);
    }

    #[test]
    fn an_absolute_grid_is_held_where_its_liquidation_enters_the_band() {
        use crate::bot::strategy::model::{GridParams, GridRange, Spacing};
        let mut bot = sample_bot();
        bot.cfg.leverage = 10;
        bot.cfg.params = StrategyParams::Grid(GridParams {
            range: GridRange::Absolute { lower: 90.0, upper: 110.0 },
            n_grids: 10,
            spacing: Spacing::Arith,
            stop_out_pct: Some(3.0),
            trailing_up: false,
            trail_up_limit: None,
            take_profit_pct: None,
            max_duration_min: None,
            stop_margin_pct: None,
        });
        // passes at the range mid (validation), not at a start near the top
        assert_eq!(crate::bot::strategy::validate::validate(&bot.cfg, 10), Ok(()));
        let mut cyc = None;
        let top = minute_bars(&[(109.0, 109.2, 108.8, 109.0)]);
        let out = on_bar(&mut bot, &mut cyc, &top[0], None);
        assert!(cyc.is_none());
        assert!(out.notes.iter().any(|n| n.0 == "gridLiqInsideBand"));
        assert_eq!(bot.next_decision_ms, top[0].open_ms + GRID_RETRY_MS);
        let mut bot2 = bot.clone();
        bot2.next_decision_ms = 0;
        let mid = minute_bars(&[(99.5, 99.7, 99.3, 99.5)]);
        on_bar(&mut bot2, &mut cyc, &mid[0], None);
        assert!(cyc.is_some(), "the same grid opens near its mid");
    }

    #[test]
    fn a_grid_drawdown_stop_fills_inside_the_bar_too() {
        use crate::bot::strategy::model::{GridParams, GridRange, Spacing};
        let mut bot = sample_bot();
        bot.cfg.max_drawdown_pct = Some(10.0);
        bot.cfg.params = StrategyParams::Grid(GridParams {
            range: GridRange::Absolute { lower: 80.0, upper: 120.0 },
            n_grids: 10,
            spacing: Spacing::Arith,
            stop_out_pct: None,
            trailing_up: false,
            trail_up_limit: None,
            take_profit_pct: None,
            max_duration_min: None,
            stop_margin_pct: None,
        });
        let bars = minute_bars(&[(100.0, 100.1, 99.9, 100.0), (100.0, 100.0, 40.0, 45.0)]);
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &bars[0], None);
        assert!(cyc.is_some());
        let out = on_bar(&mut bot, &mut cyc, &bars[1], None);
        let closed = out.closed.expect("closed by the dd stop");
        assert_eq!(closed.core.exit, Some(ExitReason::Ddstop));
        let loss = -bot.realized_quote;
        assert!((95.0..110.0).contains(&loss), "loss {loss}");
        assert_eq!(bot.state, BotRunState::Stopped);
    }

    #[test]
    fn the_protective_stop_is_the_nearest_adverse_exit() {
        let mut bot = sample_bot();
        bot.cfg.params = StrategyParams::Dca(DcaParams {
            max_so: 0,
            safety_order: None,
            sl_pct: Some(5.0),
            ..dca_params()
        });
        let bars = minute_bars(&[(100.0, 100.1, 99.9, 100.0)]);
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &bars[0], None);
        let c = cyc.as_ref().expect("opened");
        let stop = c.protective_stop().expect("a long with a stop-loss");
        assert!(stop < 100.0 && stop > 90.0, "stop {stop}");
        // a drawdown stop tighter than the stop-loss wins
        bot.cfg.max_drawdown_pct = Some(0.05);
        let more = minute_bars(&[(100.0, 100.1, 99.9, 100.0)]);
        let mut cyc2 = None;
        let mut bot2 = sample_bot();
        bot2.cfg = bot.cfg.clone();
        on_bar(&mut bot2, &mut cyc2, &more[0], None);
        let tighter = cyc2.as_ref().unwrap().protective_stop().unwrap();
        assert!(tighter > stop, "dd stop {tighter} vs sl {stop}");
    }

    #[test]
    fn force_close_settles_at_market_and_stops() {
        let bars = wave();
        let mut bot = sample_bot();
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &bars[0], None);
        let (closed, fills) =
            force_close(&mut bot, &mut cyc, 100.0, bars[0].close_ms, ExitReason::Manual).unwrap();
        assert_eq!(closed.core.exit, Some(ExitReason::Manual));
        assert_eq!(fills.len(), 1);
        assert_eq!(bot.state, BotRunState::Stopped);
        assert!(cyc.is_none());
    }

    // Owner's testnet, 14 Dec 2026: after "Stop and close position" the
    // bot list's summary read "cycles 0" (open cycles) and the bot page
    // "Cycles 1" (closed ones). The manual close is a closed cycle: it
    // counts, and the next cycle (the first Live one) is number 2.
    #[test]
    fn a_manual_close_counts_as_a_closed_cycle_and_the_next_is_numbered_after_it() {
        let bars = wave();
        let mut bot = sample_bot();
        let mut cyc = None;
        on_bar(&mut bot, &mut cyc, &bars[0], None);
        assert_eq!(cyc.as_ref().map(|c| c.core.seq), Some(1));
        force_close(&mut bot, &mut cyc, 100.0, bars[0].close_ms, ExitReason::Manual).unwrap();
        assert_eq!(bot.cycles_done, 1);
        arm(&mut bot, bars[1].open_ms);
        for b in &bars[1..] {
            on_bar(&mut bot, &mut cyc, b, None);
            if cyc.is_some() {
                break;
            }
        }
        assert_eq!(cyc.as_ref().map(|c| c.core.seq), Some(2));
    }
}

#[cfg(test)]
mod waiting_tests {
    use super::*;

    #[test]
    fn a_start_waits_for_the_first_full_bar_to_close() {
        // Start at 12:00:30: the 12:01 bar is the first that opens after it
        // and closes at 12:02:00.
        let t0 = 1_765_000_800_000 - 1_765_000_800_000 % BAR_MS;
        assert_eq!(next_decision_close_ms(t0 + 30_000, t0 + 30_000), t0 + 2 * BAR_MS);
        // Exactly on a minute: that bar, closing a minute later.
        assert_eq!(next_decision_close_ms(t0, t0), t0 + BAR_MS);
        // Long past the decision time: the next bar close from now.
        assert_eq!(next_decision_close_ms(t0, t0 + 5 * BAR_MS + 1), t0 + 6 * BAR_MS);
    }
}
