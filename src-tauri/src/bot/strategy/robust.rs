//! Robustness views over the one backtest engine (`backtest::run_with`):
//! multi-start, the held-aside split, and the crash windows.
//!
//! Nothing here simulates: every figure comes from `backtest::run_with` over
//! a slice of the bars the caller already fetched (DataHub) and priced
//! (funding, symbol minimum). No I/O, no Tauri, no exchange code.
//!
//! - Multi-start: the same settings from N evenly spaced start bars, each run
//!   to the range end, on the same bars. The engine is pure (no globals, no
//!   clock, no I/O), so the starts run on scoped threads.
//! - Held-aside: the last part of the range is run on its own, from a fresh
//!   bot, next to the tuning part. `settings_hash` keys the local ledger.
//! - Crash windows: the largest close-to-close 24 h falls in the bars,
//!   chosen by a fixed rule (`crash_windows`), never by hand.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::backtest::{self, BacktestResult};
use super::limits::SymbolMinimum;
use super::model::{Bar, StrategyConfig};

const DAY_MS: u64 = 86_400_000;

// ---------------------------------------------------------------- shared

/// The figures of one run that the robustness views show.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PeriodResult {
    /// First bar's open and last bar's close + 1 (exclusive end).
    pub start_ms: u64,
    pub end_ms: u64,
    pub bars: u32,
    /// None when the run was refused (`error` says why).
    pub total_pnl_pct: Option<f64>,
    pub total_pnl_quote: Option<f64>,
    pub max_drawdown_pct: Option<f64>,
    pub liquidations: u32,
    pub closed_cycles: u32,
    pub wins: u32,
    pub losses: u32,
    pub open_at_end: bool,
    /// A stop exit fired (DCA stop loss, grid stop-out or the bot's own
    /// drawdown stop).
    pub stop_fired: bool,
    /// A stop-loss exit paused the bot at this time (ms): the start trades
    /// no further cycle and its result counts the idle rest of the window.
    #[serde(default)]
    pub paused_after_stop_at: Option<u64>,
    pub funding_missing_bars: u64,
    /// i18n code ("code|detail") when this period could not be run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Exits that mean "the stop fired".
pub const STOP_EXITS: [&str; 3] = ["sl", "stop", "ddstop"];

impl PeriodResult {
    pub fn from_result(r: &BacktestResult, bars: &[Bar]) -> Self {
        PeriodResult {
            start_ms: bars.first().map_or(0, |b| b.open_ms),
            end_ms: bars.last().map_or(0, |b| b.close_ms + 1),
            bars: bars.len() as u32,
            total_pnl_pct: Some(r.total_pnl_pct),
            total_pnl_quote: Some(r.total_pnl_quote),
            max_drawdown_pct: Some(r.max_drawdown_pct),
            liquidations: r.liquidations,
            closed_cycles: r.closed_cycles,
            wins: r.wins,
            losses: r.losses,
            open_at_end: r.open_at_end.is_some(),
            stop_fired: STOP_EXITS.iter().any(|k| r.exits.get(*k).is_some_and(|n| *n > 0)),
            paused_after_stop_at: r.paused_after_stop_at,
            funding_missing_bars: backtest::funding_missing_bars(bars),
            error: None,
        }
    }

    pub fn refused(bars: &[Bar], code: String) -> Self {
        PeriodResult {
            start_ms: bars.first().map_or(0, |b| b.open_ms),
            end_ms: bars.last().map_or(0, |b| b.close_ms + 1),
            bars: bars.len() as u32,
            total_pnl_pct: None,
            total_pnl_quote: None,
            max_drawdown_pct: None,
            liquidations: 0,
            closed_cycles: 0,
            wins: 0,
            losses: 0,
            open_at_end: false,
            stop_fired: false,
            paused_after_stop_at: None,
            funding_missing_bars: backtest::funding_missing_bars(bars),
            error: Some(code),
        }
    }
}

/// `cfg` over `bars` through the backtest engine, with the symbol floor
/// checked at the slice's first open exactly as a full run checks it.
pub fn run_period(cfg: &StrategyConfig, bars: &[Bar], symbol_min: Option<SymbolMinimum>) -> PeriodResult {
    let Some(first) = bars.first() else {
        return PeriodResult::refused(bars, "historyEmpty".into());
    };
    if let Some(m) = &symbol_min {
        if let Err(code) = super::validate::below_symbol_floor(cfg, m, first.o) {
            return PeriodResult::refused(bars, code);
        }
    }
    match backtest::run_with(cfg, bars, symbol_min) {
        Ok(r) => PeriodResult::from_result(&r, bars),
        Err(code) => PeriodResult::refused(bars, code.to_string()),
    }
}

/// Median of finite values (mean of the two middle ones when even).
pub fn median(values: &[f64]) -> Option<f64> {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let m = v.len() / 2;
    Some(if v.len() % 2 == 0 { (v[m - 1] + v[m]) / 2.0 } else { v[m] })
}

// ----------------------------------------------------------- multi-start

pub const MULTI_START_DEFAULT: u32 = 8;
pub const MULTI_START_MIN: u32 = 2;
pub const MULTI_START_MAX: u32 = 16;
/// The shortest start (bars from its start to the range end).
pub const MULTI_START_MIN_BARS: usize = 24;

/// Start bars of a multi-start run: `i * len / n` for i in 0..n, so the
/// first start is the full range and the starts are evenly spaced over it.
/// Each start runs to the range end, so the last covers about `len / n`
/// bars. Starts that would leave fewer than `MULTI_START_MIN_BARS` bars are
/// dropped, and so are duplicates (a short range with many starts).
pub fn start_indices(len: usize, n: u32) -> Vec<usize> {
    let n = n.clamp(MULTI_START_MIN, MULTI_START_MAX) as usize;
    let mut out: Vec<usize> = Vec::with_capacity(n);
    for i in 0..n {
        let k = i * len / n;
        if len - k < MULTI_START_MIN_BARS.min(len) || len == 0 {
            continue;
        }
        if out.last() != Some(&k) {
            out.push(k);
        }
    }
    out
}

/// The distribution over the starts that ran.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MultiStartSummary {
    /// Starts asked for, and starts with a result.
    pub starts: u32,
    pub ran: u32,
    pub median_net_pct: Option<f64>,
    pub worst_net_pct: Option<f64>,
    pub best_net_pct: Option<f64>,
    /// Deepest drawdown of any start (<= 0).
    pub worst_drawdown_pct: Option<f64>,
    /// Liquidations over all starts, and starts with at least one.
    pub liquidations: u32,
    pub liquidated_starts: u32,
    /// Starts whose net result was below 0.
    pub losing_starts: u32,
    /// Starts that a stop-loss exit paused before the window ended.
    #[serde(default)]
    pub paused_starts: u32,
}

pub fn summarize_starts(asked: u32, results: &[PeriodResult]) -> MultiStartSummary {
    let nets: Vec<f64> = results.iter().filter_map(|r| r.total_pnl_pct).collect();
    let dds: Vec<f64> = results.iter().filter_map(|r| r.max_drawdown_pct).collect();
    MultiStartSummary {
        starts: asked,
        ran: nets.len() as u32,
        median_net_pct: median(&nets),
        worst_net_pct: nets.iter().copied().reduce(f64::min),
        best_net_pct: nets.iter().copied().reduce(f64::max),
        worst_drawdown_pct: dds.iter().copied().reduce(f64::min),
        liquidations: results.iter().map(|r| r.liquidations).sum(),
        liquidated_starts: results.iter().filter(|r| r.liquidations > 0).count() as u32,
        losing_starts: nets.iter().filter(|v| **v < 0.0).count() as u32,
        paused_starts: results.iter().filter(|r| r.paused_after_stop_at.is_some()).count() as u32,
    }
}

/// Runs `cfg` from every start in `start_indices(bars.len(), n)` to the end,
/// on scoped threads (at most the machine's parallelism at once). Results
/// come back in start order.
pub fn run_multi_start(cfg: &StrategyConfig, bars: &[Bar], symbol_min: Option<SymbolMinimum>, n: u32) -> Vec<PeriodResult> {
    let starts = start_indices(bars.len(), n);
    let workers = std::thread::available_parallelism().map_or(4, |p| p.get()).clamp(1, MULTI_START_MAX as usize);
    let mut out: Vec<Option<PeriodResult>> = vec![None; starts.len()];
    for (chunk_starts, chunk_out) in starts.chunks(workers).zip(out.chunks_mut(workers)) {
        std::thread::scope(|s| {
            let handles: Vec<_> = chunk_starts
                .iter()
                .map(|&k| s.spawn(move || run_period(cfg, &bars[k..], symbol_min)))
                .collect();
            for (slot, h) in chunk_out.iter_mut().zip(handles) {
                *slot = Some(h.join().unwrap_or_else(|_| PeriodResult::refused(&[], "backtestFailed".into())));
            }
        });
    }
    out.into_iter().flatten().collect()
}

// ------------------------------------------------------------ held-aside

pub const HOLDOUT_MIN_PCT: f64 = 10.0;
pub const HOLDOUT_MAX_PCT: f64 = 50.0;
/// Each part needs at least this many bars.
pub const HOLDOUT_MIN_BARS: usize = 24;

/// The page offers 10, 25 (its default) and 50.
/// Index of the first held-aside bar: the last `pct` % of `len` bars
/// (rounded to the nearest bar) are held aside. None when `pct` is outside
/// 10..=50 or either part would have fewer than `HOLDOUT_MIN_BARS` bars.
pub fn holdout_split(len: usize, pct: f64) -> Option<usize> {
    if !(pct.is_finite() && (HOLDOUT_MIN_PCT..=HOLDOUT_MAX_PCT).contains(&pct)) {
        return None;
    }
    let held = (len as f64 * pct / 100.0).round() as usize;
    let k = len.checked_sub(held)?;
    (k >= HOLDOUT_MIN_BARS && held >= HOLDOUT_MIN_BARS).then_some(k)
}

/// The tuning part and the held-aside part of a run, side by side, and how
/// many settings had been tried on the pair when it was made.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Holdout {
    pub pct: f64,
    /// Open time of the first held-aside bar.
    pub split_ms: u64,
    pub tuning: PeriodResult,
    pub held: PeriodResult,
    pub settings_hash: String,
    /// Distinct settings run on this pair (symbol + market) up to and
    /// including this run, from the local ledger.
    pub tried_settings: u32,
}

/// Tuning and held-aside results of `cfg`. The held-aside part runs from a
/// fresh bot at its own first bar; nothing carries over from the tuning part.
pub fn run_holdout(
    cfg: &StrategyConfig,
    bars: &[Bar],
    symbol_min: Option<SymbolMinimum>,
    pct: f64,
) -> Option<(u64, PeriodResult, PeriodResult)> {
    let k = holdout_split(bars.len(), pct)?;
    let (tune, held) = bars.split_at(k);
    Some((held[0].open_ms, run_period(cfg, tune, symbol_min), run_period(cfg, held, symbol_min)))
}

/// What one ledger key covers: every setting of `cfg` except its name and
/// template id, plus the bar interval. 16 hex characters of SHA-256 over the
/// serialised settings (struct fields serialise in a fixed order).
pub fn settings_hash(cfg: &StrategyConfig, interval: &str) -> String {
    let keyed = StrategyConfig {
        name: String::new(),
        preset_id: None,
        ..cfg.clone()
    };
    let json = serde_json::to_string(&keyed).unwrap_or_default();
    let mut h = Sha256::new();
    h.update(json.as_bytes());
    h.update(b"|");
    h.update(interval.as_bytes());
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Distinct settings hashes, in the order given (the ledger counts them).
pub fn distinct_settings<'a>(hashes: impl IntoIterator<Item = &'a str>) -> u32 {
    let mut seen = std::collections::BTreeSet::new();
    for h in hashes {
        seen.insert(h);
    }
    seen.len() as u32
}

// --------------------------------------------------------- crash windows

/// How many windows the crash replay uses.
pub const CRASH_WINDOWS: usize = 5;
/// The fall is measured close to close over this span.
pub const CRASH_SPAN_MS: u64 = DAY_MS;
/// Each window starts this long before the fall and ends this long after it.
pub const CRASH_BEFORE_MS: u64 = 3 * DAY_MS;
pub const CRASH_AFTER_MS: u64 = 4 * DAY_MS;
/// A window needs this share of its bars present in the data.
pub const CRASH_MIN_COVERAGE_PCT: f64 = 95.0;
/// Days of hourly history the replay reads (the backtest's longest preset).
pub const CRASH_HISTORY_DAYS: u64 = 730;
/// "lost more than" line of the summary, % of the budget.
pub const CRASH_LOSS_LINE_PCT: f64 = 10.0;

/// One crash window: the fall that chose it and the bars replayed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrashWindow {
    /// Rank by the size of the fall (1 = largest).
    pub rank: u32,
    /// Open of the bar 24 h before the fall's end bar, and the end bar's close.
    pub fall_from_ms: u64,
    pub fall_to_ms: u64,
    /// Close-to-close change over the 24 h, % (< 0).
    pub fall_pct: f64,
    /// The replay: [start_ms, end_ms).
    pub start_ms: u64,
    pub end_ms: u64,
}

/// The `k` largest close-to-close 24 h falls in `bars` (ascending, closed,
/// one interval apart where present), chosen by this rule and nothing else:
///
/// 1. For every bar j with a bar i exactly 24 h earlier in the data, the
///    fall is close[j] / close[i] - 1. Pairs with a missing end bar are
///    skipped, never filled in.
/// 2. Falls are taken from the largest down. A fall is used when its window
///    (3 days before bar i's open to 4 days after bar j's close) lies fully
///    inside the data, has at least 95% of its bars, and does not overlap a
///    window already taken.
/// 3. Only falls (below 0) count. Fewer than `k` windows come back when the
///    data has fewer.
pub fn crash_windows(bars: &[Bar], interval_ms: u64, k: usize) -> Vec<CrashWindow> {
    let (Some(first), Some(last)) = (bars.first(), bars.last()) else {
        return Vec::new();
    };
    if interval_ms == 0 {
        return Vec::new();
    }
    let data_from = first.open_ms;
    let data_to = last.close_ms + 1;
    let index_of = |ms: u64| bars.binary_search_by_key(&ms, |b| b.open_ms).ok();

    let mut falls: Vec<(f64, usize, usize)> = Vec::new();
    for (j, b) in bars.iter().enumerate() {
        let Some(from) = b.open_ms.checked_sub(CRASH_SPAN_MS) else { continue };
        let Some(i) = index_of(from) else { continue };
        let pct = (b.c / bars[i].c - 1.0) * 100.0;
        if pct.is_finite() && pct < 0.0 {
            falls.push((pct, i, j));
        }
    }
    falls.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));

    let mut out: Vec<CrashWindow> = Vec::new();
    for (pct, i, j) in falls {
        if out.len() >= k {
            break;
        }
        let Some(start) = bars[i].open_ms.checked_sub(CRASH_BEFORE_MS) else { continue };
        let end = bars[j].close_ms + 1 + CRASH_AFTER_MS;
        if start < data_from || end > data_to {
            continue;
        }
        if out.iter().any(|w| start < w.end_ms && w.start_ms < end) {
            continue;
        }
        let have = bars.partition_point(|b| b.open_ms < end) - bars.partition_point(|b| b.open_ms < start);
        let expected = (end - start) / interval_ms;
        if expected == 0 || (have as f64) < expected as f64 * CRASH_MIN_COVERAGE_PCT / 100.0 {
            continue;
        }
        out.push(CrashWindow {
            rank: out.len() as u32 + 1,
            fall_from_ms: bars[i].open_ms,
            fall_to_ms: bars[j].close_ms + 1,
            fall_pct: pct,
            start_ms: start,
            end_ms: end,
        });
    }
    out
}

/// The bars of one window.
pub fn window_bars<'a>(bars: &'a [Bar], w: &CrashWindow) -> &'a [Bar] {
    let a = bars.partition_point(|b| b.open_ms < w.start_ms);
    let z = bars.partition_point(|b| b.open_ms < w.end_ms);
    &bars[a..z]
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrashReplayRow {
    pub window: CrashWindow,
    pub result: PeriodResult,
}

/// Windows whose net result was below `-line_pct`.
pub fn windows_lost_more_than(rows: &[CrashReplayRow], line_pct: f64) -> u32 {
    rows.iter()
        .filter(|r| r.result.total_pnl_pct.is_some_and(|v| v < -line_pct))
        .count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::strategy::backtest::{candles_to_bars, Candle};
    use crate::bot::strategy::driver::tests::{sample_bot, wave};

    const H: u64 = 3_600_000;
    const T0: u64 = 1_736_121_600_000; // 2025-01-06 00:00 UTC

    fn bars_from_closes(closes: &[f64]) -> Vec<Bar> {
        let cs = closes
            .iter()
            .enumerate()
            .map(|(i, c)| Candle { open_ms: T0 + i as u64 * H, o: *c, h: *c, l: *c, c: *c })
            .collect();
        candles_to_bars(cs, H, u64::MAX).0
    }

    #[test]
    fn starts_are_evenly_spaced_and_each_runs_to_the_end() {
        assert_eq!(start_indices(800, 8), vec![0, 100, 200, 300, 400, 500, 600, 700]);
        assert_eq!(start_indices(10, 4), vec![0], "starts with under 24 bars left are dropped");
        assert_eq!(start_indices(0, 8), Vec::<usize>::new());
        // n is clamped to 2..=16
        assert_eq!(start_indices(1000, 1).len(), 2);
        assert_eq!(start_indices(10_000, 50).len(), 16);
        // uneven lengths floor, never past the end
        let s = start_indices(1001, 8);
        assert_eq!(s.len(), 8);
        assert!(s.windows(2).all(|w| w[1] > w[0]));
        assert_eq!(s[1], 125);
    }

    #[test]
    fn multi_start_uses_the_one_engine_and_summarizes_its_spread() {
        let bars = wave();
        let cfg = sample_bot().cfg;
        let starts = start_indices(bars.len(), 4);
        let got = run_multi_start(&cfg, &bars, None, 4);
        assert_eq!(got.len(), starts.len());
        for (k, r) in starts.iter().zip(&got) {
            let direct = backtest::run(&cfg, &bars[*k..]).unwrap();
            assert_eq!(r.total_pnl_pct, Some(direct.total_pnl_pct), "bit-identical to a plain run");
            assert_eq!(r.start_ms, bars[*k].open_ms);
            assert_eq!(r.end_ms, bars.last().unwrap().close_ms + 1);
        }
        let s = summarize_starts(4, &got);
        assert_eq!(s.ran as usize, got.len());
        let nets: Vec<f64> = got.iter().filter_map(|r| r.total_pnl_pct).collect();
        assert_eq!(s.worst_net_pct, nets.iter().copied().reduce(f64::min));
        assert_eq!(s.best_net_pct, nets.iter().copied().reduce(f64::max));
        assert_eq!(s.losing_starts as usize, nets.iter().filter(|v| **v < 0.0).count());
    }

    #[test]
    fn the_summary_counts_losers_liquidations_and_the_median() {
        let row = |net: f64, dd: f64, liq: u32| PeriodResult {
            total_pnl_pct: Some(net),
            max_drawdown_pct: Some(dd),
            liquidations: liq,
            ..PeriodResult::refused(&[], String::new())
        };
        let refused = PeriodResult::refused(&[], "paperOrderBelowSymbolMin|92.66|46000".into());
        let s = summarize_starts(5, &[row(4.0, -2.0, 0), row(-3.0, -9.0, 1), row(1.0, -4.0, 0), row(-0.5, -1.0, 2), refused]);
        assert_eq!(s.starts, 5);
        assert_eq!(s.ran, 4);
        assert_eq!(s.median_net_pct, Some(0.25));
        assert_eq!(s.worst_net_pct, Some(-3.0));
        assert_eq!(s.best_net_pct, Some(4.0));
        assert_eq!(s.worst_drawdown_pct, Some(-9.0));
        assert_eq!((s.liquidations, s.liquidated_starts), (3, 2));
        assert_eq!(s.losing_starts, 2);
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[]), None);
    }

    #[test]
    fn the_last_quarter_is_held_aside() {
        assert_eq!(holdout_split(1000, 25.0), Some(750));
        assert_eq!(holdout_split(1000, 10.0), Some(900));
        assert_eq!(holdout_split(1000, 50.0), Some(500));
        assert_eq!(holdout_split(1001, 25.0), Some(751), "250.25 rounds to 250 held bars");
        assert_eq!(holdout_split(1000, 5.0), None, "below 10%");
        assert_eq!(holdout_split(1000, 60.0), None, "above 50%");
        assert_eq!(holdout_split(1000, f64::NAN), None);
        assert_eq!(holdout_split(60, 25.0), None, "15 held bars is too few");
        assert_eq!(holdout_split(96, 25.0), Some(72));

        let bars = wave();
        let cfg = sample_bot().cfg;
        let (split, tune, held) = run_holdout(&cfg, &bars, None, 25.0).expect("wave is long enough");
        let k = holdout_split(bars.len(), 25.0).unwrap();
        assert_eq!(split, bars[k].open_ms);
        assert_eq!(tune.end_ms, split, "the parts meet without overlap");
        assert_eq!(held.start_ms, split);
        assert_eq!(tune.total_pnl_pct, Some(backtest::run(&cfg, &bars[..k]).unwrap().total_pnl_pct));
        assert_eq!(held.total_pnl_pct, Some(backtest::run(&cfg, &bars[k..]).unwrap().total_pnl_pct), "fresh bot");
    }

    #[test]
    fn the_settings_hash_ignores_the_name_and_counts_distinct_settings() {
        let cfg = sample_bot().cfg;
        let a = settings_hash(&cfg, "1h");
        assert_eq!(a.len(), 16);
        let renamed = StrategyConfig { name: "Other".into(), preset_id: Some("x".into()), ..cfg.clone() };
        assert_eq!(settings_hash(&renamed, "1h"), a, "name and template id are not settings");
        assert_ne!(settings_hash(&cfg, "4h"), a, "the interval is");
        let richer = StrategyConfig { budget: cfg.budget + 1.0, ..cfg.clone() };
        assert_ne!(settings_hash(&richer, "1h"), a);
        let b = settings_hash(&richer, "1h");
        assert_eq!(distinct_settings([a.as_str(), b.as_str(), a.as_str()]), 2);
        assert_eq!(distinct_settings(std::iter::empty()), 0);
    }

    /// Flat at 100 for 20 days, with three falls of different size.
    fn crash_series() -> Vec<f64> {
        let mut c = vec![100.0; 24 * 40];
        // fall A at day 10: 100 -> 70 (-30%), then flat at 70
        for v in c.iter_mut().skip(24 * 10 + 12) {
            *v = 70.0;
        }
        // fall B at day 12, 2 days after A: 70 -> 60. Its window overlaps A's.
        for v in c.iter_mut().skip(24 * 12) {
            *v = 60.0;
        }
        // fall C at day 25: 60 -> 54 (-10%)
        for v in c.iter_mut().skip(24 * 25) {
            *v = 54.0;
        }
        // fall D at day 38: inside the last 4 days, its window leaves the data
        for v in c.iter_mut().skip(24 * 38) {
            *v = 10.0;
        }
        c
    }

    #[test]
    fn crash_windows_follow_the_stated_rule() {
        let bars = bars_from_closes(&crash_series());
        let w = crash_windows(&bars, H, 5);
        // D is the largest fall but its window would run past the data; B
        // overlaps A; only A and C are used, largest first.
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].rank, 1);
        assert!((w[0].fall_pct - (-30.0)).abs() < 1e-9);
        assert!((w[1].fall_pct - (-10.0)).abs() < 1e-9);
        assert_eq!(w[0].end_ms - w[0].start_ms, CRASH_BEFORE_MS + CRASH_SPAN_MS + H + CRASH_AFTER_MS);
        for x in &w {
            assert!(x.start_ms >= bars[0].open_ms && x.end_ms <= bars.last().unwrap().close_ms + 1);
            assert_eq!(x.fall_to_ms - x.fall_from_ms, CRASH_SPAN_MS + H);
        }
        assert!(w[0].end_ms <= w[1].start_ms || w[1].end_ms <= w[0].start_ms, "no overlap");
        assert_eq!(crash_windows(&bars, H, 1).len(), 1);
        assert!(crash_windows(&[], H, 5).is_empty());
        // A flat series has no fall at all: no window is invented.
        assert!(crash_windows(&bars_from_closes(&vec![100.0; 24 * 30]), H, 5).is_empty());
    }

    #[test]
    fn a_window_with_holes_is_skipped_and_a_missing_bar_is_never_filled() {
        let mut bars = bars_from_closes(&crash_series());
        // Remove 10% of fall A's window: it no longer has 95% of its bars.
        let a_mid = 24 * 10 + 12;
        bars.drain(a_mid - 30..a_mid - 6);
        let w = crash_windows(&bars, H, 5);
        assert!(w.iter().all(|x| (x.fall_pct - (-30.0)).abs() > 1e-9), "A is skipped");
        // Remove only the bar 24 h before C's fall end: that pair is skipped.
        let mut bars = bars_from_closes(&crash_series());
        bars.remove(24 * 24);
        let w = crash_windows(&bars, H, 5);
        assert!(w.iter().all(|x| x.fall_from_ms != T0 + 24 * 24 * H));
    }

    #[test]
    fn a_crash_replay_row_reports_the_stop_and_the_loss_line() {
        let bars = bars_from_closes(&crash_series());
        let w = crash_windows(&bars, H, 5);
        let cfg = sample_bot().cfg;
        let rows: Vec<CrashReplayRow> = w
            .iter()
            .map(|x| CrashReplayRow { window: x.clone(), result: run_period(&cfg, window_bars(&bars, x), None) })
            .collect();
        assert_eq!(rows.len(), 2);
        for r in &rows {
            assert_eq!(r.result.start_ms, r.window.start_ms);
            assert_eq!(r.result.end_ms, r.window.end_ms);
            assert!(r.result.total_pnl_pct.is_some());
        }
        let lost = |v: f64| CrashReplayRow {
            window: w[0].clone(),
            result: PeriodResult { total_pnl_pct: Some(v), ..PeriodResult::refused(&[], String::new()) },
        };
        let refused = CrashReplayRow { window: w[0].clone(), result: PeriodResult::refused(&[], "x".into()) };
        assert_eq!(windows_lost_more_than(&[lost(-12.0), lost(-10.0), lost(-30.0), lost(4.0), refused], 10.0), 2);
    }
}
