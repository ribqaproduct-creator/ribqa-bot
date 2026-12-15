//! Tauri surface of the strategy backtest (DCA / Grid, paper only).
//!
//! Candles come from DataHub through the Sentinel API with the signed-in
//! session (`market::history`). Funding (futures) comes from the same public,
//! keyless funding source paper uses (`engine::funding_window`), and the
//! symbol's order-size rules from the shared exchangeInfo cache: both are
//! backend reads, never a frontend exchange call, never signed. The
//! simulation is `backtest::run`, which drives the paper engine's own
//! `driver::on_bar`. Runs are kept locally (newest 50). Errors are i18n
//! codes, `backtest.errors.*` or `strategy.errors.*`, optionally `code|detail`.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::market::history::{self, HistoryError};
use crate::membership::MembershipManager;
use crate::risk::RiskManager;
use crate::store::backtest::{self as db, BacktestData, BacktestRun, BacktestRunSummary};
use crate::store::StoreManager;

use super::backtest::{self, interval_ms, plan_pages, MAX_WINDOW_MS};
use super::engine::now_ms;
use super::costs::CostModel;
use super::limits::SymbolMinimum;
use super::model::{Bar, MarketKind, Spacing, StrategyConfig, StrategyParams, CONFIG_SCHEMA_VERSION};
use super::robust::{self, CrashReplayRow, Holdout, MultiStartSummary, PeriodResult};
use super::suggest::{self, GridSuggestion};
use super::validate;

pub const PROGRESS_EVENT: &str = "backtest:progress";

/// `run_token`: the caller's token for this run, echoed on every event, so
/// two runs in flight (two windows, a page left and reopened) never mix
/// their progress. Empty when the caller sent none.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress<'a> {
    run_token: &'a str,
    done: u32,
    total: u32,
}

/// At most 64 characters of [A-Za-z0-9_-]; anything else is dropped.
fn clean_token(raw: Option<String>) -> String {
    raw.unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect()
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|_| "app data dir unavailable".to_string())
}

/// "bt_" + 12 lowercase base32 characters.
fn new_run_id() -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    let bytes = uuid::Uuid::new_v4().into_bytes();
    let id: String = bytes
        .iter()
        .take(12)
        .map(|b| ALPHABET[usize::from(*b) % 32] as char)
        .collect();
    format!("bt_{id}")
}

/// Window aligned to the interval grid and clipped to now. Err = i18n code.
pub fn window(start_ms: u64, end_ms: u64, step_ms: u64, now: u64) -> Result<(u64, u64), &'static str> {
    let start = start_ms - start_ms % step_ms;
    let end = end_ms.min(now);
    let end = end - end % step_ms;
    if end <= start {
        return Err("windowInvalid");
    }
    if end - start > MAX_WINDOW_MS {
        return Err("windowTooLong");
    }
    Ok((start, end))
}

/// Fetches every page of the window. One 401 refreshes the session through
/// the membership manager (the app's only credential path) and retries.
#[allow(clippy::too_many_arguments)]
async fn fetch_all(
    app: &AppHandle,
    symbol: &str,
    market: MarketKind,
    interval: &str,
    step_ms: u64,
    start: u64,
    end: u64,
    run_token: &str,
) -> Result<(Vec<backtest::Candle>, BacktestData), String> {
    let membership = app.state::<MembershipManager>();
    let base = membership.base_url();
    let mut token = membership.fresh_access_token().await.ok_or("historySignIn")?;
    let client = history::build_client();
    let pages = plan_pages(start, end, step_ms);
    let total = pages.len() as u32;
    let mut candles = Vec::new();
    let mut sources = BTreeSet::new();
    let (mut server_count, mut server_expected, mut server_complete) = (0u64, 0u64, true);
    let mut single_pct: Option<f64> = None;
    let mut unparsed = 0u32;
    let mut refreshed = false;
    let _ = app.emit(PROGRESS_EVENT, Progress { run_token, done: 0, total });
    for (i, (from, to)) in pages.iter().enumerate() {
        let (from_s, to_s) = (backtest::rfc3339(*from), backtest::rfc3339(*to));
        let page = loop {
            let got = history::fetch_page(&client, &base, &token, symbol, market.as_str(), interval, &from_s, &to_s).await;
            match got {
                Err(HistoryError::Unauthorized) if !refreshed => {
                    refreshed = true;
                    if !membership.refresh_after_unauthorized(&token).await {
                        return Err("historyUnauthorized".into());
                    }
                    token = membership.access_token().ok_or("historySignIn")?;
                }
                other => break other.map_err(|e| e.to_code())?,
            }
        };
        if let Some(s) = page.source {
            sources.insert(s);
        }
        if total == 1 {
            single_pct = page.coverage.and_then(|c| c.coverage_pct).filter(|p| p.is_finite());
        }
        match page.coverage {
            Some(c) if c.candle_count.is_some() && c.expected_candles.is_some() => {
                server_count += c.candle_count.unwrap_or(0);
                server_expected += c.expected_candles.unwrap_or(0);
            }
            _ => server_complete = false,
        }
        unparsed += page.unparsed;
        candles.extend(page.candles);
        let _ = app.emit(PROGRESS_EVENT, Progress { run_token, done: i as u32 + 1, total });
    }
    let data = BacktestData {
        source: sources.into_iter().collect::<Vec<_>>().join(", "),
        candle_count: 0,
        expected_candles: (server_complete && server_expected > 0).then_some(server_expected),
        // One page: the server's own figure; several: their summed counts.
        coverage_pct: single_pct.or_else(|| {
            (server_complete && server_expected > 0)
                .then(|| (server_count as f64 / server_expected as f64 * 100.0).min(100.0))
        }),
        missing_bars: 0,
        dropped_candles: unparsed,
        requests: total,
        funding_included: false,
        funding_missing_bars: 0,
        cost_model: db::COST_MODEL_VERSION,
        min_order_source: String::new(),
        min_order_usdt: None,
    };
    Ok((candles, data))
}

/// Bars of one window, cleaned, priced (funding on futures) and with the
/// symbol's order-size rules, plus the data facts. Every backtest mode
/// starts here, so they all see the same candles and the same costs.
struct Prepared {
    bars: Vec<Bar>,
    data: BacktestData,
    symbol_min: Option<SymbolMinimum>,
}

#[allow(clippy::too_many_arguments)]
async fn prepare(
    app: &AppHandle,
    cfg: &StrategyConfig,
    interval: &str,
    step_ms: u64,
    start: u64,
    end: u64,
    now: u64,
    run_token: &str,
) -> Result<Prepared, String> {
    let market = cfg.market;
    let (candles, mut data) = fetch_all(app, &cfg.symbol, market, interval, step_ms, start, end, run_token).await?;
    let (bars, dropped) = backtest::candles_to_bars(candles, step_ms, now);
    let mut bars: Vec<_> = bars.into_iter().filter(|b| b.open_ms >= start && b.open_ms < end).collect();
    if bars.is_empty() {
        return Err("historyEmpty".into());
    }
    data.candle_count = bars.len() as u64;
    data.dropped_candles += dropped;
    data.missing_bars = backtest::missing_bars(&bars, step_ms);
    if data.coverage_pct.is_none() {
        // The server sent no coverage: the window's own grid is the expectation.
        let expected = (end - start) / step_ms;
        data.expected_candles = Some(expected);
        data.coverage_pct = Some((bars.len() as f64 / expected as f64 * 100.0).min(100.0));
    }
    if market == MarketKind::Futures {
        let (events, failed_from) = super::engine::funding_window(app, &cfg.symbol, start, end).await;
        backtest::attach_funding(&mut bars, &events, failed_from);
        data.funding_included = true;
        data.funding_missing_bars = backtest::funding_missing_bars(&bars);
    }
    // The symbol's own smallest order and lot step (Binance futures, shared
    // rules cache). Not readable (offline, spot): the 5 USDT fallback, and
    // the run says so.
    let symbol_min = if market == MarketKind::Futures && cfg.exchange_id == "binance" {
        super::commands::binance_rules_cached(app, &cfg.symbol).await.map(|r| r.minimum())
    } else {
        None
    };
    data.min_order_source = if symbol_min.is_some() { "symbol" } else { "fallback" }.to_string();
    data.min_order_usdt = Some(super::limits::order_floor(symbol_min.as_ref(), bars[0].o));
    Ok(Prepared { bars, data, symbol_min })
}

/// The config a run uses: trimmed name, upper-case symbol, the market asked
/// for, validated exactly like bot creation (leverage ceiling of the current
/// risk level included).
fn run_config(app: &AppHandle, config: StrategyConfig, symbol: &str, market: MarketKind) -> Result<StrategyConfig, String> {
    let cfg = StrategyConfig {
        schema_version: CONFIG_SCHEMA_VERSION,
        name: config.name.trim().to_string(),
        symbol: symbol.trim().to_uppercase(),
        market,
        ..config
    };
    let max_lev = app.state::<RiskManager>().limits().max_leverage;
    validate::validate(&cfg, max_lev).map_err(|e| e.to_string())?;
    Ok(cfg)
}

/// Records one run in the pair's ledger; returns the distinct settings tried
/// on the pair so far. A ledger write that fails does not fail the run: the
/// count is then None and the page says nothing about it.
#[allow(clippy::too_many_arguments)]
fn record(
    app: &AppHandle,
    cfg: &StrategyConfig,
    hash: &str,
    mode: &str,
    run_id: Option<&str>,
    interval: &str,
    window: (u64, u64),
    holdout_pct: Option<f64>,
    tuning: &PeriodResult,
    held: Option<&PeriodResult>,
    now: u64,
) -> Option<u32> {
    let dir = data_dir(app).ok()?;
    let entry = db::LedgerNew {
        created_at: now,
        symbol: &cfg.symbol,
        market: cfg.market,
        config: cfg,
        settings_hash: hash,
        mode,
        run_id,
        interval,
        start_ms: window.0,
        end_ms: window.1,
        holdout_pct,
        tuning,
        held,
    };
    app.state::<StoreManager>().backtests(&dir, |c| db::ledger_insert(c, &entry)).ok()
}

/// Runs a DCA or Grid config over DataHub candles of `symbol` on `market`,
/// `interval` bars, window `[start_ms, end_ms)`. Validated exactly like bot
/// creation (leverage ceiling of the current risk level included). Paper
/// only: no exchange call, no order. `holdout_pct` (10..=50; None = off)
/// holds the last part of the window aside: the tuning and held-aside parts
/// are also run on their own. Every run is recorded in the pair's ledger.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn backtest_run(
    app: AppHandle,
    config: StrategyConfig,
    symbol: String,
    market: MarketKind,
    interval: String,
    start_ms: u64,
    end_ms: u64,
    run_token: Option<String>,
    holdout_pct: Option<f64>,
) -> Result<BacktestRun, String> {
    let run_token = clean_token(run_token);
    let step_ms = interval_ms(&interval).ok_or("intervalInvalid")?;
    let now = now_ms();
    let (start, end) = window(start_ms, end_ms, step_ms, now).map_err(str::to_string)?;
    let cfg = run_config(&app, config, &symbol, market)?;
    let Prepared { bars, data, symbol_min } = prepare(&app, &cfg, &interval, step_ms, start, end, now, &run_token).await?;
    if let Some(m) = &symbol_min {
        validate::below_symbol_floor(&cfg, m, bars[0].o)?;
    }
    let result = backtest::run_with(&cfg, &bars, symbol_min).map_err(str::to_string)?;
    let id = new_run_id();
    let hash = robust::settings_hash(&cfg, &interval);
    // A window too short to split (each part needs 24 bars) runs whole,
    // without a held-aside part; the form says so before the run.
    let split = holdout_pct.and_then(|pct| robust::run_holdout(&cfg, &bars, symbol_min, pct).map(|s| (pct, s)));
    let holdout_pct = split.as_ref().map(|(pct, _)| *pct);
    let full = PeriodResult::from_result(&result, &bars);
    let (tuning, held) = match &split {
        Some((_, (_, t, h))) => (t, Some(h)),
        None => (&full, None),
    };
    let tried = record(&app, &cfg, &hash, "single", Some(&id), &interval, (start, end), holdout_pct, tuning, held, now);
    let holdout = match (split, tried) {
        (Some((pct, (split_ms, tuning, held))), Some(tried_settings)) => Some(Holdout {
            pct,
            split_ms,
            tuning,
            held,
            settings_hash: hash,
            tried_settings,
        }),
        _ => None,
    };
    let run = BacktestRun {
        id,
        created_at: now,
        symbol: cfg.symbol.clone(),
        market,
        config: cfg,
        interval,
        start_ms: start,
        end_ms: end,
        data,
        result,
        holdout,
    };
    let dir = data_dir(&app)?;
    app.state::<StoreManager>().backtests(&dir, |c| db::insert(c, &run))?;
    Ok(run)
}

/// The multi-start view of one window: the same settings from evenly spaced
/// start bars, each run to the window end. Not stored as a run; recorded in
/// the ledger (the full-window start as its result).
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MultiStartDto {
    pub symbol: String,
    pub market: MarketKind,
    pub interval: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub config: StrategyConfig,
    pub data: BacktestData,
    pub starts: Vec<PeriodResult>,
    pub summary: MultiStartSummary,
    pub settings_hash: String,
    pub tried_settings: Option<u32>,
}

/// Runs `config` from `starts` (2..=16, default 8) evenly spaced start dates
/// over the window, each to its end, on candles fetched once. Same engine,
/// costs, minimums and funding as `backtest_run`. Paper only.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn backtest_multi_start(
    app: AppHandle,
    config: StrategyConfig,
    symbol: String,
    market: MarketKind,
    interval: String,
    start_ms: u64,
    end_ms: u64,
    starts: Option<u32>,
    run_token: Option<String>,
) -> Result<MultiStartDto, String> {
    let run_token = clean_token(run_token);
    let step_ms = interval_ms(&interval).ok_or("intervalInvalid")?;
    let now = now_ms();
    let (start, end) = window(start_ms, end_ms, step_ms, now).map_err(str::to_string)?;
    let cfg = run_config(&app, config, &symbol, market)?;
    let Prepared { bars, data, symbol_min } = prepare(&app, &cfg, &interval, step_ms, start, end, now, &run_token).await?;
    let n = starts.unwrap_or(robust::MULTI_START_DEFAULT).clamp(robust::MULTI_START_MIN, robust::MULTI_START_MAX);
    if robust::start_indices(bars.len(), n).len() < robust::MULTI_START_MIN as usize {
        return Err("multiStartTooShort".into());
    }
    let job_cfg = cfg.clone();
    let rows = tauri::async_runtime::spawn_blocking(move || robust::run_multi_start(&job_cfg, &bars, symbol_min, n))
        .await
        .map_err(|_| "backtestFailed".to_string())?;
    let summary = robust::summarize_starts(rows.len() as u32, &rows);
    let hash = robust::settings_hash(&cfg, &interval);
    let tried = rows
        .first()
        .and_then(|full| record(&app, &cfg, &hash, "multiStart", None, &interval, (start, end), None, full, None, now));
    Ok(MultiStartDto {
        symbol: cfg.symbol.clone(),
        market,
        interval,
        start_ms: start,
        end_ms: end,
        config: cfg,
        data,
        starts: rows,
        summary,
        settings_hash: hash,
        tried_settings: tried,
    })
}

/// The crash replay of one config: the rule's windows and each window's
/// result. Informational only; nothing waits on it.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CrashReplayDto {
    pub symbol: String,
    pub market: MarketKind,
    pub settings_hash: String,
    /// The hourly history the windows were chosen from.
    pub history_from_ms: u64,
    pub history_to_ms: u64,
    pub history_bars: u32,
    pub source: String,
    pub coverage_pct: Option<f64>,
    /// The rule: this many windows asked, falls over 24 h, window bounds.
    pub windows_asked: u32,
    pub before_ms: u64,
    pub after_ms: u64,
    pub loss_line_pct: f64,
    pub rows: Vec<CrashReplayRow>,
    pub lost_more_than_line: u32,
    /// "symbol" or "fallback", as a backtest run labels it.
    pub min_order_source: String,
    /// The budget at which every window's smallest order clears the symbol
    /// minimum at that window's first price (what `run_period` checks), so
    /// the form can name one figure instead of a refusal per window. None
    /// when the symbol rules are not read or the budget cannot fix it.
    pub min_budget_at_crash: Option<f64>,
}

/// Hourly history of the last `CRASH_HISTORY_DAYS`, kept for an hour per
/// pair so a second replay (other settings, or Start then Go live) does not
/// fetch it again. Bars carry no funding; each window gets its own.
type HistoryKey = (String, MarketKind);
static CRASH_HISTORY: Mutex<Option<(HistoryKey, u64, Vec<Bar>, BacktestData)>> = Mutex::new(None);
const CRASH_HISTORY_TTL_MS: u64 = 3_600_000;

/// Replays `config` through the `CRASH_WINDOWS` largest 24 h falls in the
/// hourly DataHub history of its pair (`robust::crash_windows`). Each window
/// runs from a fresh bot with the exact settings, the window's own funding
/// (futures) and the symbol's minimum. Fewer windows come back when the
/// history has fewer; none is invented. Paper only, nothing stored.
#[tauri::command]
pub async fn crash_replay(app: AppHandle, config: StrategyConfig) -> Result<CrashReplayDto, String> {
    let symbol = config.symbol.clone();
    let market = config.market;
    let cfg = run_config(&app, config, &symbol, market)?;
    let step_ms = 3_600_000;
    let now = now_ms();
    let key: HistoryKey = (cfg.symbol.clone(), market);
    let cached = CRASH_HISTORY.lock().ok().and_then(|c| {
        c.as_ref()
            .filter(|(k, at, _, _)| *k == key && now.saturating_sub(*at) < CRASH_HISTORY_TTL_MS)
            .map(|(_, _, b, d)| (b.clone(), d.clone()))
    });
    let (bars, data) = match cached {
        Some(hit) => hit,
        None => {
            let (start, end) = window(now.saturating_sub(robust::CRASH_HISTORY_DAYS * 86_400_000), now, step_ms, now)
                .map_err(str::to_string)?;
            let (candles, data) = fetch_all(&app, &cfg.symbol, market, "1h", step_ms, start, end, "crash-replay").await?;
            let (bars, dropped) = backtest::candles_to_bars(candles, step_ms, now);
            let bars: Vec<Bar> = bars.into_iter().filter(|b| b.open_ms >= start && b.open_ms < end).collect();
            if bars.is_empty() {
                return Err("historyEmpty".into());
            }
            let data = BacktestData {
                candle_count: bars.len() as u64,
                dropped_candles: data.dropped_candles + dropped,
                missing_bars: backtest::missing_bars(&bars, step_ms),
                ..data
            };
            if let Ok(mut c) = CRASH_HISTORY.lock() {
                *c = Some((key, now, bars.clone(), data.clone()));
            }
            (bars, data)
        }
    };
    let symbol_min = if market == MarketKind::Futures && cfg.exchange_id == "binance" {
        super::commands::binance_rules_cached(&app, &cfg.symbol).await.map(|r| r.minimum())
    } else {
        None
    };
    let windows = robust::crash_windows(&bars, step_ms, robust::CRASH_WINDOWS);
    let mut rows = Vec::with_capacity(windows.len());
    let mut crash_floor: Option<f64> = None;
    for w in windows {
        let mut wb = robust::window_bars(&bars, &w).to_vec();
        if let (Some(m), Some(first)) = (&symbol_min, wb.first()) {
            let f = m.floor_at(first.o);
            crash_floor = Some(crash_floor.map_or(f, |c: f64| c.max(f)));
        }
        if market == MarketKind::Futures {
            let (events, failed_from) = super::engine::funding_window(&app, &cfg.symbol, w.start_ms, w.end_ms).await;
            backtest::attach_funding(&mut wb, &events, failed_from);
        }
        let result = robust::run_period(&cfg, &wb, symbol_min);
        rows.push(CrashReplayRow { window: w, result });
    }
    Ok(CrashReplayDto {
        symbol: cfg.symbol.clone(),
        market,
        settings_hash: robust::settings_hash(&cfg, "1h"),
        history_from_ms: bars[0].open_ms,
        history_to_ms: bars[bars.len() - 1].close_ms + 1,
        history_bars: bars.len() as u32,
        source: data.source,
        coverage_pct: data.coverage_pct.or_else(|| {
            let expected = (bars[bars.len() - 1].close_ms + 1 - bars[0].open_ms) / step_ms;
            (expected > 0).then(|| (bars.len() as f64 / expected as f64 * 100.0).min(100.0))
        }),
        windows_asked: robust::CRASH_WINDOWS as u32,
        before_ms: robust::CRASH_BEFORE_MS,
        after_ms: robust::CRASH_AFTER_MS,
        loss_line_pct: robust::CRASH_LOSS_LINE_PCT,
        lost_more_than_line: robust::windows_lost_more_than(&rows, robust::CRASH_LOSS_LINE_PCT),
        rows,
        min_order_source: if symbol_min.is_some() { "symbol" } else { "fallback" }.to_string(),
        min_budget_at_crash: crash_floor.and_then(|f| validate::min_budget_at(&cfg, f)),
    })
}

/// The backtest form's budget floor (8 Dec 2026): the symbol's smallest
/// order at `high`, the highest price of the window, so the minimum the form
/// shows (and its "Use" button sets) clears the run's own check at any
/// point of the window. `minimum` None (rules unreadable): the 5 USDT
/// fallback, as the run itself then applies.
pub(crate) fn window_floor(
    cfg: &StrategyConfig,
    minimum: Option<&SymbolMinimum>,
    high: f64,
) -> super::commands::BudgetFloor {
    let Some(m) = minimum else {
        return super::commands::budget_floor(cfg, Some(None));
    };
    let paper = m.floor_at(high);
    let mut f = super::commands::budget_floor(cfg, Some(Some((paper, high))));
    f.paper_min_order = Some(paper);
    f.paper_min_budget = validate::min_budget_at(cfg, paper);
    // A backtest has no Live path: no separate Live floor.
    f.live_min_budget = f.paper_min_budget;
    f.price_basis = "windowHigh";
    f
}

/// The highest price of `[start_ms, end_ms)` from daily DataHub candles (one
/// small request), and today's price when the window reaches today.
#[tauri::command]
pub async fn backtest_budget_floor(
    app: AppHandle,
    config: StrategyConfig,
    symbol: String,
    market: MarketKind,
    start_ms: u64,
    end_ms: u64,
) -> Result<super::commands::BudgetFloor, String> {
    const DAY: u64 = 86_400_000;
    let cfg = StrategyConfig { symbol: symbol.trim().to_uppercase(), market, ..config };
    if !(market == MarketKind::Futures && cfg.exchange_id == "binance") {
        return Ok(super::commands::budget_floor(&cfg, None));
    }
    let Some(rules) = super::commands::binance_rules_cached(&app, &cfg.symbol).await else {
        return Ok(window_floor(&cfg, None, 0.0));
    };
    let now = now_ms();
    let end = end_ms.min(now);
    if end <= start_ms {
        return Err("windowInvalid".into());
    }
    let start = start_ms - start_ms % DAY;
    let end_up = end - end % DAY + DAY;
    let (candles, _) = fetch_all(&app, &cfg.symbol, market, "1d", DAY, start, end_up, "budget-floor").await?;
    let mut high = candles
        .iter()
        .filter(|c| c.open_ms < end && c.open_ms + DAY > start_ms && c.h.is_finite() && c.h > 0.0)
        .map(|c| c.h)
        .fold(0.0_f64, f64::max);
    if end + DAY >= now {
        if let Some((_, px)) = super::commands::binance_rules_and_price(&app, &cfg.symbol).await {
            high = high.max(px);
        }
    }
    if high <= 0.0 {
        return Err("historyEmpty".into());
    }
    Ok(window_floor(&cfg, Some(&rules.minimum()), high))
}

/// Days of hourly history the grid suggestion reads.
pub const SUGGEST_DAYS: u64 = 30;

/// The figures of a backtest the setup form shows next to a suggestion.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BacktestBrief {
    pub max_drawdown_pct: f64,
    pub total_pnl_pct: f64,
    pub grid_closing_fills: Option<u32>,
    pub liquidations: u32,
    pub end_state: String,
}

impl From<&backtest::BacktestResult> for BacktestBrief {
    fn from(r: &backtest::BacktestResult) -> Self {
        BacktestBrief {
            max_drawdown_pct: r.max_drawdown_pct,
            total_pnl_pct: r.total_pnl_pct,
            grid_closing_fills: r.grid_closing_fills,
            liquidations: r.liquidations,
            end_state: r.end_state.clone(),
        }
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GridSuggestDto {
    pub suggestion: GridSuggestion,
    pub start_ms: u64,
    pub end_ms: u64,
    pub bars: u32,
    pub source: String,
    pub coverage_pct: Option<f64>,
    /// The form's own settings over the same window; None when they do not
    /// validate (the form already shows why).
    pub current: Option<BacktestBrief>,
    /// The form's settings with the suggested range and grid count.
    pub suggested: Option<BacktestBrief>,
    /// Refusal code when the suggested settings do not validate.
    pub suggested_error: Option<String>,
}

/// The suggested settings: the form's grid with the range, grid count and
/// spacing replaced. Everything else (stop-out, trailing, leverage) stays.
pub fn apply_suggestion(cfg: &StrategyConfig, s: &GridSuggestion) -> Option<StrategyConfig> {
    let StrategyParams::Grid(p) = &cfg.params else { return None };
    let mut p = p.clone();
    p.range = super::model::GridRange::Relative { lower_pct: s.lower_pct, upper_pct: s.upper_pct };
    p.n_grids = s.n_grids;
    p.spacing = Spacing::Geom;
    Some(StrategyConfig { params: StrategyParams::Grid(p), ..cfg.clone() })
}

/// A range and grid count from the last 30 days of hourly DataHub candles
/// (ATR and the 14-day low/high), and both the form's settings and the
/// suggested ones replayed over those 30 days. Paper only; nothing stored.
#[tauri::command]
pub async fn grid_suggest(app: AppHandle, config: StrategyConfig) -> Result<GridSuggestDto, String> {
    if !matches!(config.params, StrategyParams::Grid(_)) {
        return Err("suggestGridOnly".into());
    }
    let cfg = StrategyConfig {
        symbol: config.symbol.trim().to_uppercase(),
        ..config
    };
    let step_ms = 3_600_000;
    let now = now_ms();
    let (start, end) = window(now.saturating_sub(SUGGEST_DAYS * 86_400_000), now, step_ms, now).map_err(str::to_string)?;
    let (candles, data) = fetch_all(&app, &cfg.symbol, cfg.market, "1h", step_ms, start, end, "grid-suggest").await?;
    let (bars, _) = backtest::candles_to_bars(candles, step_ms, now);
    let mut bars: Vec<_> = bars.into_iter().filter(|b| b.open_ms >= start && b.open_ms < end).collect();
    // The replays charge funding as the backtest does.
    if cfg.market == MarketKind::Futures && !bars.is_empty() {
        let (events, failed_from) = super::engine::funding_window(&app, &cfg.symbol, start, end).await;
        backtest::attach_funding(&mut bars, &events, failed_from);
    }
    let costs = CostModel::for_market(cfg.market);
    let suggestion = suggest::suggest_grid(&bars, &costs).ok_or("suggestHistoryShort")?;

    let max_lev = app.state::<RiskManager>().limits().max_leverage;
    let replay = |c: &StrategyConfig| -> Result<BacktestBrief, String> {
        validate::validate(c, max_lev).map_err(|e| e.to_string())?;
        backtest::run(c, &bars).map(|r| BacktestBrief::from(&r)).map_err(str::to_string)
    };
    let current = replay(&cfg).ok();
    let (suggested, suggested_error) = match apply_suggestion(&cfg, &suggestion).map(|c| replay(&c)) {
        Some(Ok(b)) => (Some(b), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, Some("suggestGridOnly".to_string())),
    };
    Ok(GridSuggestDto {
        suggestion,
        start_ms: start,
        end_ms: end,
        bars: bars.len() as u32,
        source: data.source,
        coverage_pct: data.coverage_pct,
        current,
        suggested,
        suggested_error,
    })
}

/// Stored runs, newest first (at most 50).
#[tauri::command]
pub fn backtest_list(app: AppHandle) -> Result<Vec<BacktestRunSummary>, String> {
    let dir = data_dir(&app)?;
    app.state::<StoreManager>().backtests(&dir, db::list)
}

#[tauri::command]
pub fn backtest_get(app: AppHandle, id: String) -> Result<BacktestRun, String> {
    let dir = data_dir(&app)?;
    app.state::<StoreManager>()
        .backtests(&dir, |c| db::get(c, &id))?
        .ok_or_else(|| "runNotFound".to_string())
}

#[tauri::command]
pub fn backtest_delete(app: AppHandle, id: String) -> Result<(), String> {
    let dir = data_dir(&app)?;
    if app.state::<StoreManager>().backtests(&dir, |c| db::delete(c, &id))? {
        Ok(())
    } else {
        Err("runNotFound".into())
    }
}

/// Empties the run list. Returns how many runs were removed.
#[tauri::command]
pub fn backtest_delete_all(app: AppHandle) -> Result<usize, String> {
    let dir = data_dir(&app)?;
    app.state::<StoreManager>().backtests(&dir, db::delete_all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: u64 = 3_600_000;

    #[test]
    fn window_is_aligned_clipped_and_bounded() {
        let now = 1_736_121_600_000 + 30 * 60_000; // 00:30
        assert_eq!(window(now - 10 * H + 5, now + H, H, now), Ok((now - 30 * 60_000 - 10 * H, now - 30 * 60_000)));
        assert_eq!(window(now, now, H, now), Err("windowInvalid"));
        assert_eq!(window(0, now, H, now), Err("windowTooLong"));
        assert!(window(now - 2 * 366 * 86_400_000, now, 86_400_000, now).is_ok());
    }

    #[test]
    fn progress_events_carry_the_run_token() {
        let token = clean_token(Some("rt-1a2b_C3".into()));
        let v = serde_json::to_value(Progress { run_token: &token, done: 2, total: 5 }).unwrap();
        assert_eq!(v, serde_json::json!({ "runToken": "rt-1a2b_C3", "done": 2, "total": 5 }));
        assert_eq!(clean_token(None), "");
        assert_eq!(clean_token(Some("a\"b<c>".into())), "abc");
        assert_eq!(clean_token(Some("x".repeat(200))).len(), 64);
    }

    #[test]
    fn run_ids_have_the_documented_shape() {
        let id = new_run_id();
        assert!(id.starts_with("bt_") && id.len() == 15);
        assert!(id[3..].chars().all(|c| c.is_ascii_lowercase() || ('2'..='7').contains(&c)));
    }
}

#[cfg(test)]
mod window_floor_tests {
    use super::*;

    #[test]
    fn the_window_floor_is_read_at_the_highest_price() {
        let cfg = super::super::commands::default_config(super::super::model::StrategyKind::Dca, "binance".into(), "BTCUSDT".into());
        let m = SymbolMinimum { min_qty: 0.001, step: 0.001, min_notional: 5.0 };
        let low = window_floor(&cfg, Some(&m), 46_400.0);
        let high = window_floor(&cfg, Some(&m), 78_569.9);
        assert_eq!(high.price_basis, "windowHigh");
        assert_eq!(high.symbol_min_price, Some(78_569.9));
        assert!(high.paper_min_order.unwrap() > low.paper_min_order.unwrap());
        assert!(high.paper_min_budget.unwrap() > low.paper_min_budget.unwrap());
        // A budget at the window floor clears the run's own check at any price up to the high.
        let at = StrategyConfig { budget: high.paper_min_budget.unwrap(), ..cfg.clone() };
        assert!(validate::below_symbol_floor(&at, &m, 78_569.9).is_ok());
        assert!(validate::below_symbol_floor(&at, &m, 55_000.0).is_ok());
        let unread = window_floor(&cfg, None, 0.0);
        assert_eq!(unread.symbol_rules, "unavailable");
        assert_eq!(unread.price_basis, "now");
    }
}
