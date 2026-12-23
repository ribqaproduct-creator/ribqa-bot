//! Templates with their historical-simulation verdict embedded as data.
//! Nothing here is a track record: every figure is a botsim replay on 1h bars
//! with the cost model and fill rule stated alongside it.
//!
//! `dca_long_classic` is the original research preset. The next eleven are
//! beginner templates, fixed before any run and judged once by the same four
//! checks (`Preset::fail_reasons` lists them). Every template
//! ships with its verdict: "presetReady", or "failed" plus the checks it
//! failed; the app asks before a failed one is used.
//!
//! `dca_long_steady` (13th, 27 Nov 2026) was not part of that first test: it
//! is candidate AL1 of a later pre-registered run over 23 months with open
//! deals valued at each month's end (docs/AGGRESSIVE_PRESETS.md). It ships as
//! "underReview" with those figures in `HistoricalSimulation::month_end` and
//! no first-test splits.

use serde::Serialize;

use super::model::{
    DcaParams, GridParams, GridRange, MarketKind, RestartPolicy, Side, Spacing, StartCondition,
    StrategyConfig, StrategyParams, CONFIG_SCHEMA_VERSION,
};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SplitResult {
    /// "train" | "valid" | "test".
    pub split: &'static str,
    /// Mean return per bot-month, % of budget.
    pub mean_per_bot_month_pct: f64,
    pub ci95_low_pct: f64,
    pub ci95_high_pct: f64,
    pub months_positive: u32,
    pub months: u32,
    /// One persistent bot per symbol with a fixed budget: return per day of
    /// committed capital, %. Measured for dca_long_classic only.
    pub one_bot_return_per_day_pct: Option<f64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HistoricalSimulation {
    /// Always "historicalSimulation": never shown as a track record.
    pub label: &'static str,
    pub simulator: &'static str,
    pub bar_interval: &'static str,
    pub maker_fee_pct: f64,
    pub taker_fee_pct: f64,
    pub slippage_pct: f64,
    pub fill_rule: &'static str,
    /// First-test splits; empty for a template that was not in that test.
    pub splits: Vec<SplitResult>,
    /// The `test_*`, `bonferroni_bar`, `max_deal_days` and
    /// `open_deals_at_data_end` figures belong to the first test: None for a
    /// template that was not in it.
    pub test_bots: Option<u32>,
    pub test_share_bots_positive: Option<f64>,
    pub test_worst_bot_drawdown_pct: Option<f64>,
    /// TEST mean at a 0.10% taker fee (dca_long_classic only).
    pub test_mean_at_taker_010_pct: Option<f64>,
    pub test_sign_test_p: Option<f64>,
    pub bonferroni_bar: Option<f64>,
    /// One-bot-per-symbol worst and median bot drawdown (VALID), %.
    pub one_bot_worst_drawdown_pct: Option<f64>,
    pub one_bot_median_drawdown_pct: Option<f64>,
    /// Longest deal held, days.
    pub max_deal_days: Option<u32>,
    /// Deals still open at data end (marked at the last close).
    pub open_deals_at_data_end: Option<u32>,
    pub liquidations: u32,
    pub stopped_deals: u32,
    /// A later re-run that did not confirm every check: the template stays,
    /// without the "fully proven" claim, and shows when the checks are read
    /// again (`Recheck::next_read`).
    pub recheck: Option<Recheck>,
    /// A run over whole months with open deals sold at each month's last
    /// close (`MonthEndStudy`); only for a template outside the first test.
    pub month_end: Option<MonthEndStudy>,
}

/// One run over whole calendar months, every deal still open at a month's
/// end valued at that month's last hourly close as a market sale (fee and
/// slippage). Same simulator, costs, universe and 1000 USDT bot per (pair,
/// month) as the monthly template job; funding charged.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MonthEndStudy {
    /// Date the run was made.
    pub run_on: &'static str,
    /// "YYYY-MM" of the first and last month.
    pub first_month: &'static str,
    pub last_month: &'static str,
    pub months: u32,
    pub months_positive: u32,
    pub bot_months: u32,
    pub mean_per_bot_month_pct: f64,
    /// "YYYY-MM" of the worst month and its mean per bot-month, %.
    pub worst_month: &'static str,
    pub worst_month_pct: f64,
    pub worst_bot_drawdown_pct: f64,
    /// Bots liquidated with deals valued at month end, and with the same
    /// deals left open to the newest data.
    pub liquidated_bots: u32,
    pub liquidated_bots_if_left_open: u32,
    /// The template it was measured against in the same run, its mean per
    /// bot-month, and in how many months this one was ahead.
    pub reference_id: &'static str,
    pub reference_mean_pct: f64,
    pub months_ahead_of_reference: u32,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Recheck {
    /// Date of the re-run.
    pub run_on: &'static str,
    /// Last day of the test window the split figures come from.
    pub test_window_end: &'static str,
    /// The partial month that broke "every test month positive".
    pub partial_month: &'static str,
    pub partial_month_days: f64,
    /// Mean per bot-month of that month so far, %, deals still open at the
    /// last close.
    pub partial_month_mean_pct: f64,
    /// When the four checks are read again on a full month.
    pub next_read: &'static str,
}

/// The October re-run: the partial month (8.5 days, majors down 1-15%) was
/// negative with every deal still open, so "every test month positive" failed;
/// the original window still passes. One record per affected template.
fn october_recheck(partial_month_mean_pct: f64) -> Option<Recheck> {
    Some(Recheck {
        run_on: "2026-10-09",
        test_window_end: "2026-09-27",
        partial_month: "2026-10",
        partial_month_days: 8.5,
        partial_month_mean_pct,
        next_read: "2026-11-01",
    })
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Universe {
    /// i18n key of the selection rule.
    pub rule: &'static str,
    /// First rank taken (1 = the most traded pair).
    pub rank_from: u32,
    pub top_n: u32,
    pub volume_window_days: u32,
    pub reselect: &'static str,
    pub exclude: Vec<&'static str>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: &'static str,
    /// "presetReady", "failed", or "underReview" (not in the first test;
    /// its evidence is `history.month_end`).
    pub verdict: &'static str,
    /// Checks a failed template did not pass, in this fixed order:
    /// negativeSplit, ciIncludesZero, monthsNotAllPositive, liquidations.
    pub fail_reasons: Vec<&'static str>,
    /// i18n key under strategy.preset.situation: the market it is meant for.
    pub situation: &'static str,
    /// i18n key under strategy.preset.note: one line shown wherever the
    /// template is described, or None.
    pub note: Option<&'static str>,
    /// Config template; `symbol` is empty: the user picks one from the
    /// universe rule.
    pub config: StrategyConfig,
    /// How the headline numbers were produced (`CAPITAL_MODEL`).
    pub capital_model: &'static str,
    pub universe: Universe,
    pub history: HistoricalSimulation,
}

/// The lab ran every template as a NEW 1000 USDT bot per (pair, month);
/// a cycle still open at month end ran on until it closed ("one bot per
/// (symbol, month), budget 1000"). The per-bot-month means are
/// that, not one bot kept running: its figures are the `one_bot_*` fields
/// (dca_long_classic only).
pub const CAPITAL_MODEL: &str = "botPerSymbolMonth";

/// The month-end run (`MonthEndStudy`): the same new 1000 USDT bot per
/// (pair, month), but a deal still open at month end is sold at that month's
/// last close instead of running on.
pub const CAPITAL_MODEL_MONTH_END: &str = "botPerSymbolMonthEnd";

/// Templates no longer offered for new bots. DCA Long Stop ends up as DCA
/// Long Classic under rule L: the 20% stop keeps 5 safety orders of either
/// ladder (`dca_long_stop_runs_as_dca_long_classic`). It stays in `all()`
/// for bots made from it, the published statuses and the lab.
const REPLACED: &[(&str, &str)] = &[("dca_long_stop", "dca_long_classic")];

/// The template to use instead of `id` for a new bot; None when `id` is
/// offered itself.
pub fn replaced_by(id: &str) -> Option<&'static str> {
    REPLACED.iter().find(|(old, _)| *old == id).map(|(_, new)| *new)
}

/// Whether `cfg` still describes the historical simulation of the preset it
/// names: the settings the simulation fixed (orders, exits, market, side,
/// leverage, protections, start and restart) and, for a single-pair
/// universe, the pair. Name and budget are free (results are % of budget).
/// The form's `matchesPreset` is the same rule.
pub fn keeps_provenance(cfg: &StrategyConfig) -> bool {
    // The results were simulated with the stops before rule L (12 Dec 2026),
    // so a bot made from the template before then still matches it.
    same_setup(cfg, |p| p.config.params == cfg.params || legacy_params(p.id, &p.config.params) == cfg.params)
}

/// Whether `cfg` is the template it names in today's form (rule L). The
/// rising and falling month averages were measured on that form, so a bot
/// from before rule L keeps its provenance but gets no such figures.
pub fn is_current_template(cfg: &StrategyConfig) -> bool {
    same_setup(cfg, |p| p.config.params == cfg.params)
}

/// Everything but the params, which `params` decides on.
fn same_setup(cfg: &StrategyConfig, params: impl Fn(&Preset) -> bool) -> bool {
    let Some(p) = cfg.preset_id.as_deref().and_then(|id| all().into_iter().find(|p| p.id == id)) else {
        return false;
    };
    let a = &p.config;
    params(&p)
        && a.market == cfg.market
        && a.side == cfg.side
        && a.leverage == cfg.leverage
        && a.max_drawdown_pct == cfg.max_drawdown_pct
        && a.pause_on_btc_break == cfg.pause_on_btc_break
        && a.pause_in_btc_downtrend == cfg.pause_in_btc_downtrend
        && a.portfolio_breaker == cfg.portfolio_breaker
        && a.start == cfg.start
        && a.restart == cfg.restart
        && (p.universe.rule != "btcOnly" || cfg.symbol == "BTCUSDT")
}

/// A template's params as they were before rule L became the default
/// (presets.rs at f18bd5d): no L; DCA Long Stop 25%, grid bands 5% / 3%.
/// The templates' published results were simulated with these.
pub fn legacy_params(id: &str, params: &StrategyParams) -> StrategyParams {
    let mut q = params.clone();
    match &mut q {
        StrategyParams::Dca(p) => {
            p.stop_margin_pct = None;
            if id == "dca_long_stop" {
                p.sl_pct = Some(25.0);
            }
        }
        StrategyParams::Grid(p) => {
            p.stop_margin_pct = None;
            p.stop_out_pct = match id {
                "grid_neutral" | "grid_long_trail" | "grid_short" => Some(5.0),
                "grid_neutral_tight" => Some(3.0),
                _ => p.stop_out_pct,
            };
        }
    }
    q
}

/// dca_long_classic (= v08): long 1x DCA, 8 safety orders, TP 2%, no stop.
pub fn dca_long_classic() -> Preset {
    Preset {
        id: "dca_long_classic",
        verdict: "presetReady",
        fail_reasons: vec![],
        situation: "bullMajors",
        note: None,
        config: StrategyConfig {
            schema_version: CONFIG_SCHEMA_VERSION,
            name: "DCA Long Classic".into(),
            exchange_id: "binance".into(),
            market: MarketKind::Futures,
            symbol: String::new(),
            side: Side::Long,
            budget: 1000.0,
            leverage: 1,
            start: StartCondition::Immediately,
            restart: RestartPolicy {
                cooldown_min: 0,
                max_cycles: None,
                after_stop: true,
                after_liquidation: false,
                price_band: None,
                end_at_ms: None,
            },
            max_drawdown_pct: None,
            // The simulation had no BTC gate; parity keeps it off.
            pause_on_btc_break: false,
            pause_in_btc_downtrend: false,
            // Off by default: on this preset a breaker trip closes no-stop
            // DCA cycles at the bottom, and the simulation ran without one.
            // The user can switch it on.
            portfolio_breaker: false,
            params: StrategyParams::Dca(DcaParams {
                base_order: None,
                safety_order: None,
                base_weight: Some(1.0),
                safety_weight: Some(1.0),
                max_so: 8,
                so_step_pct: 2.5,
                step_scale: 1.3,
                volume_scale: 1.4,
                tp_pct: 2.0,
                trailing_pct: None,
                sl_pct: None,
                max_duration_min: None,
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
            preset_id: Some("dca_long_classic".into()),
        },
        capital_model: CAPITAL_MODEL,
        universe: Universe {
            rule: "topUsdtPerpsByQuoteVolume",
            rank_from: 1,
            top_n: 5,
            volume_window_days: 90,
            reselect: "monthly",
            exclude: vec![
                "USDCUSDT", "BTCDOMUSDT", "FDUSDUSDT", "TUSDUSDT", "BUSDUSDT", "USDPUSDT", "DEFIUSDT",
            ],
        },
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: 2.93,
                    ci95_low_pct: 2.34,
                    ci95_high_pct: 3.44,
                    months_positive: 7,
                    months: 7,
                    one_bot_return_per_day_pct: Some(0.054),
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: 1.86,
                    ci95_low_pct: 0.82,
                    ci95_high_pct: 2.96,
                    months_positive: 7,
                    months: 7,
                    one_bot_return_per_day_pct: Some(0.022),
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: 1.90,
                    ci95_low_pct: 1.38,
                    ci95_high_pct: 2.44,
                    months_positive: 8,
                    months: 8,
                    one_bot_return_per_day_pct: Some(0.038),
                },
            ],
            test_bots: Some(40),
            test_share_bots_positive: Some(1.0),
            test_worst_bot_drawdown_pct: Some(-20.7),
            test_mean_at_taker_010_pct: Some(1.95),
            test_sign_test_p: Some(0.0039),
            bonferroni_bar: Some(0.00625),
            one_bot_worst_drawdown_pct: Some(-46.8),
            one_bot_median_drawdown_pct: Some(-16.6),
            max_deal_days: Some(329),
            open_deals_at_data_end: Some(5),
            liquidations: 0,
            stopped_deals: 0,
            recheck: october_recheck(-0.44),
            month_end: None,
        },
    }
}


// ---- beginner templates (generated from the lab verdicts) ----

fn template_config(name: &str, id: &str, side: Side, params: StrategyParams) -> StrategyConfig {
    StrategyConfig {
        schema_version: CONFIG_SCHEMA_VERSION,
        name: name.into(),
        exchange_id: "binance".into(),
        market: MarketKind::Futures,
        symbol: String::new(),
        side,
        budget: 1000.0,
        leverage: 1,
        start: StartCondition::Immediately,
        restart: RestartPolicy {
            cooldown_min: 0,
            max_cycles: None,
            after_stop: true,
            after_liquidation: false,
            price_band: None,
            end_at_ms: None,
        },
        // The simulation had no drawdown stop, BTC gate or breaker.
        max_drawdown_pct: None,
        pause_on_btc_break: false,
        pause_in_btc_downtrend: false,
        portfolio_breaker: false,
        params,
        preset_id: Some(id.into()),
    }
}

fn template_universe(rule: &'static str, rank_from: u32, top_n: u32) -> Universe {
    Universe {
        rule,
        rank_from,
        top_n,
        volume_window_days: 90,
        reselect: "monthly",
        exclude: vec![
            "USDCUSDT", "BTCDOMUSDT", "FDUSDUSDT", "TUSDUSDT", "BUSDUSDT", "USDPUSDT", "DEFIUSDT",
        ],
    }
}

/// Template T02 (uncertainMajors).
pub fn dca_long_safe() -> Preset {
    Preset {
        id: "dca_long_safe",
        verdict: "presetReady",
        fail_reasons: vec![],
        situation: "uncertainMajors",
        note: None,
        config: template_config(
            "DCA Long Wide",
            "dca_long_safe",
            Side::Long,
            StrategyParams::Dca(DcaParams {
                base_order: None,
                safety_order: None,
                base_weight: Some(1.0),
                safety_weight: Some(1.0),
                max_so: 10,
                so_step_pct: 2.5,
                step_scale: 1.2,
                volume_scale: 1.3,
                tp_pct: 1.5,
                trailing_pct: None,
                sl_pct: None,
                max_duration_min: None,
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 1, 5),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: 2.19,
                    ci95_low_pct: 1.74,
                    ci95_high_pct: 2.57,
                    months_positive: 7,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: 1.69,
                    ci95_low_pct: 1.24,
                    ci95_high_pct: 2.17,
                    months_positive: 7,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: 1.45,
                    ci95_low_pct: 1.08,
                    ci95_high_pct: 1.84,
                    months_positive: 8,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(40),
            test_share_bots_positive: Some(1.0),
            test_worst_bot_drawdown_pct: Some(-15.8),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(0.0039),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(330),
            open_deals_at_data_end: Some(3),
            liquidations: 0,
            stopped_deals: 0,
            recheck: october_recheck(-0.14),
            month_end: None,
        },
    }
}

/// Template T03 (quickMajors).
pub fn dca_long_quick() -> Preset {
    Preset {
        id: "dca_long_quick",
        verdict: "failed",
        fail_reasons: vec!["negativeSplit"],
        situation: "quickMajors",
        note: None,
        config: template_config(
            "DCA Long Quick",
            "dca_long_quick",
            Side::Long,
            StrategyParams::Dca(DcaParams {
                base_order: None,
                safety_order: None,
                base_weight: Some(1.0),
                safety_weight: Some(1.0),
                max_so: 5,
                so_step_pct: 1.5,
                step_scale: 1.2,
                volume_scale: 1.5,
                tp_pct: 1.0,
                trailing_pct: None,
                sl_pct: None,
                max_duration_min: None,
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 1, 5),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: -0.24,
                    ci95_low_pct: -5.93,
                    ci95_high_pct: 5.32,
                    months_positive: 4,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: -6.84,
                    ci95_low_pct: -21.01,
                    ci95_high_pct: 3.16,
                    months_positive: 3,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: 5.63,
                    ci95_low_pct: 4.28,
                    ci95_high_pct: 7.01,
                    months_positive: 8,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(40),
            test_share_bots_positive: Some(0.975),
            test_worst_bot_drawdown_pct: Some(-38.2),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(0.0039),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(654),
            open_deals_at_data_end: Some(17),
            liquidations: 0,
            stopped_deals: 0,
            recheck: None,
            month_end: None,
        },
    }
}

/// Template T04 (btcOnly).
pub fn dca_long_btc() -> Preset {
    Preset {
        id: "dca_long_btc",
        verdict: "failed",
        fail_reasons: vec!["negativeSplit"],
        situation: "btcOnly",
        note: None,
        config: template_config(
            "DCA Long BTC",
            "dca_long_btc",
            Side::Long,
            StrategyParams::Dca(DcaParams {
                base_order: None,
                safety_order: None,
                base_weight: Some(1.0),
                safety_weight: Some(1.0),
                max_so: 6,
                so_step_pct: 2.0,
                step_scale: 1.3,
                volume_scale: 1.4,
                tp_pct: 1.5,
                trailing_pct: None,
                sl_pct: None,
                max_duration_min: None,
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("btcOnly", 1, 1),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: 3.04,
                    ci95_low_pct: 2.26,
                    ci95_high_pct: 3.86,
                    months_positive: 7,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: -0.58,
                    ci95_low_pct: -4.99,
                    ci95_high_pct: 1.89,
                    months_positive: 6,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: 1.94,
                    ci95_low_pct: 1.33,
                    ci95_high_pct: 2.55,
                    months_positive: 8,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(8),
            test_share_bots_positive: Some(1.0),
            test_worst_bot_drawdown_pct: Some(-16.0),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(0.0039),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(339),
            open_deals_at_data_end: Some(2),
            liquidations: 0,
            stopped_deals: 0,
            recheck: None,
            month_end: None,
        },
    }
}

/// Template T05 (volatileAlts).
pub fn dca_long_alts() -> Preset {
    Preset {
        id: "dca_long_alts",
        verdict: "failed",
        fail_reasons: vec!["negativeSplit", "ciIncludesZero", "monthsNotAllPositive"],
        situation: "volatileAlts",
        note: None,
        config: template_config(
            "DCA Long Alts",
            "dca_long_alts",
            Side::Long,
            StrategyParams::Dca(DcaParams {
                base_order: None,
                safety_order: None,
                base_weight: Some(1.0),
                safety_weight: Some(1.0),
                max_so: 8,
                so_step_pct: 3.0,
                step_scale: 1.3,
                volume_scale: 1.4,
                tp_pct: 3.0,
                trailing_pct: None,
                sl_pct: None,
                max_duration_min: None,
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 6, 15),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: 1.28,
                    ci95_low_pct: -5.61,
                    ci95_high_pct: 5.18,
                    months_positive: 6,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: 0.16,
                    ci95_low_pct: -3.87,
                    ci95_high_pct: 3.4,
                    months_positive: 5,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: -2.89,
                    ci95_low_pct: -6.38,
                    ci95_high_pct: 0.47,
                    months_positive: 2,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(80),
            test_share_bots_positive: Some(0.887),
            test_worst_bot_drawdown_pct: Some(-97.2),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(0.9648),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(663),
            open_deals_at_data_end: Some(26),
            liquidations: 0,
            stopped_deals: 0,
            recheck: None,
            month_end: None,
        },
    }
}

/// Template T06 (limitedLoss).
pub fn dca_long_stop() -> Preset {
    Preset {
        id: "dca_long_stop",
        verdict: "failed",
        fail_reasons: vec!["negativeSplit", "monthsNotAllPositive"],
        situation: "limitedLoss",
        note: None,
        config: template_config(
            "DCA Long Stop",
            "dca_long_stop",
            Side::Long,
            StrategyParams::Dca(DcaParams {
                base_order: None,
                safety_order: None,
                base_weight: Some(1.0),
                safety_weight: Some(1.0),
                max_so: 6,
                so_step_pct: 2.5,
                step_scale: 1.3,
                volume_scale: 1.4,
                tp_pct: 2.0,
                trailing_pct: None,
                sl_pct: None,
                max_duration_min: None,
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 1, 5),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: 2.82,
                    ci95_low_pct: 0.27,
                    ci95_high_pct: 5.27,
                    months_positive: 6,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: -2.87,
                    ci95_low_pct: -10.18,
                    ci95_high_pct: 3.31,
                    months_positive: 4,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: 2.06,
                    ci95_low_pct: 0.12,
                    ci95_high_pct: 3.7,
                    months_positive: 6,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(40),
            test_share_bots_positive: Some(0.925),
            test_worst_bot_drawdown_pct: Some(-26.9),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(0.1445),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(106),
            open_deals_at_data_end: Some(4),
            liquidations: 0,
            stopped_deals: 16,
            recheck: None,
            month_end: None,
        },
    }
}

/// Template T07 (bearMajors).
pub fn dca_short_classic() -> Preset {
    Preset {
        id: "dca_short_classic",
        verdict: "failed",
        fail_reasons: vec!["negativeSplit", "ciIncludesZero", "monthsNotAllPositive", "liquidations"],
        situation: "bearMajors",
        note: None,
        config: template_config(
            "DCA Short Classic",
            "dca_short_classic",
            Side::Short,
            StrategyParams::Dca(DcaParams {
                base_order: None,
                safety_order: None,
                base_weight: Some(1.0),
                safety_weight: Some(1.0),
                max_so: 6,
                so_step_pct: 2.5,
                step_scale: 1.3,
                volume_scale: 1.4,
                tp_pct: 2.0,
                trailing_pct: None,
                sl_pct: None,
                max_duration_min: None,
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 1, 5),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: 1.7,
                    ci95_low_pct: -6.58,
                    ci95_high_pct: 8.8,
                    months_positive: 5,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: 4.75,
                    ci95_low_pct: 4.07,
                    ci95_high_pct: 5.48,
                    months_positive: 7,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: -8.61,
                    ci95_low_pct: -20.47,
                    ci95_high_pct: 0.87,
                    months_positive: 3,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(40),
            test_share_bots_positive: Some(0.675),
            test_worst_bot_drawdown_pct: Some(-100.4),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(0.8555),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(226),
            open_deals_at_data_end: Some(11),
            liquidations: 4,
            stopped_deals: 0,
            recheck: None,
            month_end: None,
        },
    }
}

/// Template T08 (bearMajorsSafe).
pub fn dca_short_safe() -> Preset {
    Preset {
        id: "dca_short_safe",
        verdict: "failed",
        fail_reasons: vec!["negativeSplit", "ciIncludesZero", "monthsNotAllPositive", "liquidations"],
        situation: "bearMajorsSafe",
        note: None,
        config: template_config(
            "DCA Short Wide",
            "dca_short_safe",
            Side::Short,
            StrategyParams::Dca(DcaParams {
                base_order: None,
                safety_order: None,
                base_weight: Some(1.0),
                safety_weight: Some(1.0),
                max_so: 8,
                so_step_pct: 3.5,
                step_scale: 1.4,
                volume_scale: 1.3,
                tp_pct: 1.5,
                trailing_pct: None,
                sl_pct: None,
                max_duration_min: None,
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 1, 5),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: 3.07,
                    ci95_low_pct: 2.33,
                    ci95_high_pct: 3.69,
                    months_positive: 7,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: 2.06,
                    ci95_low_pct: 1.73,
                    ci95_high_pct: 2.46,
                    months_positive: 7,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: -6.72,
                    ci95_low_pct: -15.03,
                    ci95_high_pct: -0.14,
                    months_positive: 3,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(40),
            test_share_bots_positive: Some(0.625),
            test_worst_bot_drawdown_pct: Some(-100.0),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(0.8555),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(220),
            open_deals_at_data_end: Some(13),
            liquidations: 2,
            stopped_deals: 0,
            recheck: None,
            month_end: None,
        },
    }
}

/// Template T09 (rangeWide).
pub fn grid_neutral() -> Preset {
    Preset {
        id: "grid_neutral",
        verdict: "failed",
        fail_reasons: vec!["negativeSplit", "ciIncludesZero", "monthsNotAllPositive"],
        situation: "rangeWide",
        note: None,
        config: template_config(
            "Grid Neutral",
            "grid_neutral",
            Side::Neutral,
            StrategyParams::Grid(GridParams {
                range: GridRange::Relative { lower_pct: 10.0, upper_pct: 10.0 },
                n_grids: 20,
                spacing: Spacing::Geom,
                stop_out_pct: None,
                trailing_up: false,
                trail_up_limit: None,
                take_profit_pct: None,
                max_duration_min: Some(20160),
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 1, 5),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: -3.0,
                    ci95_low_pct: -5.7,
                    ci95_high_pct: -0.48,
                    months_positive: 2,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: -2.62,
                    ci95_low_pct: -5.56,
                    ci95_high_pct: 0.21,
                    months_positive: 2,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: -2.43,
                    ci95_low_pct: -5.92,
                    ci95_high_pct: 0.85,
                    months_positive: 4,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(40),
            test_share_bots_positive: Some(0.475),
            test_worst_bot_drawdown_pct: Some(-34.1),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(0.6367),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(14),
            open_deals_at_data_end: Some(3),
            liquidations: 0,
            stopped_deals: 264,
            recheck: None,
            month_end: None,
        },
    }
}

/// Template T10 (rangeTight).
pub fn grid_neutral_tight() -> Preset {
    Preset {
        id: "grid_neutral_tight",
        verdict: "failed",
        fail_reasons: vec!["negativeSplit", "ciIncludesZero", "monthsNotAllPositive"],
        situation: "rangeTight",
        note: None,
        config: template_config(
            "Grid Neutral Tight",
            "grid_neutral_tight",
            Side::Neutral,
            StrategyParams::Grid(GridParams {
                range: GridRange::Relative { lower_pct: 5.0, upper_pct: 5.0 },
                n_grids: 20,
                spacing: Spacing::Geom,
                stop_out_pct: None,
                trailing_up: false,
                trail_up_limit: None,
                take_profit_pct: None,
                max_duration_min: Some(10080),
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 1, 5),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: -12.13,
                    ci95_low_pct: -16.41,
                    ci95_high_pct: -7.99,
                    months_positive: 0,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: -8.68,
                    ci95_low_pct: -10.65,
                    ci95_high_pct: -6.83,
                    months_positive: 0,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: -6.26,
                    ci95_low_pct: -10.32,
                    ci95_high_pct: -2.72,
                    months_positive: 0,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(40),
            test_share_bots_positive: Some(0.325),
            test_worst_bot_drawdown_pct: Some(-50.2),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(1.0),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(7),
            open_deals_at_data_end: Some(0),
            liquidations: 0,
            stopped_deals: 891,
            recheck: None,
            month_end: None,
        },
    }
}

/// Template T11 (slowUptrend).
pub fn grid_long_trail() -> Preset {
    Preset {
        id: "grid_long_trail",
        verdict: "failed",
        fail_reasons: vec!["negativeSplit", "ciIncludesZero", "monthsNotAllPositive"],
        situation: "slowUptrend",
        note: None,
        config: template_config(
            "Grid Long Trailing",
            "grid_long_trail",
            Side::Long,
            StrategyParams::Grid(GridParams {
                range: GridRange::Relative { lower_pct: 15.0, upper_pct: 10.0 },
                n_grids: 15,
                spacing: Spacing::Geom,
                stop_out_pct: None,
                trailing_up: true,
                trail_up_limit: None,
                take_profit_pct: None,
                max_duration_min: Some(43200),
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 1, 5),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: -5.38,
                    ci95_low_pct: -13.09,
                    ci95_high_pct: 0.11,
                    months_positive: 3,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: -5.01,
                    ci95_low_pct: -12.32,
                    ci95_high_pct: 2.09,
                    months_positive: 2,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: 1.22,
                    ci95_low_pct: -6.64,
                    ci95_high_pct: 8.17,
                    months_positive: 5,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(40),
            test_share_bots_positive: Some(0.6),
            test_worst_bot_drawdown_pct: Some(-40.1),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(0.3633),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(30),
            open_deals_at_data_end: Some(4),
            liquidations: 0,
            stopped_deals: 98,
            recheck: None,
            month_end: None,
        },
    }
}

/// Template T12 (slowDowntrend).
pub fn grid_short() -> Preset {
    Preset {
        id: "grid_short",
        verdict: "failed",
        fail_reasons: vec!["negativeSplit", "ciIncludesZero", "monthsNotAllPositive"],
        situation: "slowDowntrend",
        note: None,
        config: template_config(
            "Grid Short",
            "grid_short",
            Side::Short,
            StrategyParams::Grid(GridParams {
                range: GridRange::Relative { lower_pct: 10.0, upper_pct: 10.0 },
                n_grids: 20,
                spacing: Spacing::Geom,
                stop_out_pct: None,
                trailing_up: false,
                trail_up_limit: None,
                take_profit_pct: None,
                max_duration_min: Some(20160),
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 1, 5),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![
                SplitResult {
                    split: "train",
                    mean_per_bot_month_pct: -1.26,
                    ci95_low_pct: -5.04,
                    ci95_high_pct: 3.3,
                    months_positive: 2,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "valid",
                    mean_per_bot_month_pct: -0.33,
                    ci95_low_pct: -7.25,
                    ci95_high_pct: 6.06,
                    months_positive: 4,
                    months: 7,
                    one_bot_return_per_day_pct: None,
                },
                SplitResult {
                    split: "test",
                    mean_per_bot_month_pct: -5.05,
                    ci95_low_pct: -11.38,
                    ci95_high_pct: 0.09,
                    months_positive: 2,
                    months: 8,
                    one_bot_return_per_day_pct: None,
                },
            ],
            test_bots: Some(40),
            test_share_bots_positive: Some(0.375),
            test_worst_bot_drawdown_pct: Some(-48.4),
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: Some(0.9648),
            bonferroni_bar: Some(0.00417),
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: Some(14),
            open_deals_at_data_end: Some(3),
            liquidations: 0,
            stopped_deals: 264,
            recheck: None,
            month_end: None,
        },
    }
}

/// DCA Long Steady = candidate AL1 (docs/AGGRESSIVE_PRESETS.md, owner
/// approved 27 Nov 2026): Classic with volume scale 1.6, first step 2.0%
/// and take profit 1.5%; 1x, 8 safety orders, step scale 1.3, no stop. Not
/// in the first test, so no splits: its figures are the 23-month run's.
pub fn dca_long_steady() -> Preset {
    Preset {
        id: "dca_long_steady",
        verdict: "underReview",
        fail_reasons: vec![],
        situation: "risingMajors",
        note: Some("dca_long_steady"),
        config: template_config(
            "DCA Long Steady",
            "dca_long_steady",
            Side::Long,
            StrategyParams::Dca(DcaParams {
                base_order: None,
                safety_order: None,
                base_weight: Some(1.0),
                safety_weight: Some(1.0),
                max_so: 8,
                so_step_pct: 2.0,
                step_scale: 1.3,
                volume_scale: 1.6,
                tp_pct: 1.5,
                trailing_pct: None,
                sl_pct: None,
                max_duration_min: None,
                stop_margin_pct: Some(super::stop_rule::DEFAULT_STOP_MARGIN_PCT),
            }),
        ),
        capital_model: CAPITAL_MODEL_MONTH_END,
        universe: template_universe("topUsdtPerpsByQuoteVolume", 1, 5),
        history: HistoricalSimulation {
            label: "historicalSimulation",
            simulator: "botsim",
            bar_interval: "1h",
            maker_fee_pct: 0.02,
            taker_fee_pct: 0.05,
            slippage_pct: 0.02,
            fill_rule: "conservativeIntrabar",
            splits: vec![],
            test_bots: None,
            test_share_bots_positive: None,
            test_worst_bot_drawdown_pct: None,
            test_mean_at_taker_010_pct: None,
            test_sign_test_p: None,
            bonferroni_bar: None,
            one_bot_worst_drawdown_pct: None,
            one_bot_median_drawdown_pct: None,
            max_deal_days: None,
            open_deals_at_data_end: None,
            liquidations: 0,
            stopped_deals: 0,
            recheck: None,
            month_end: Some(MonthEndStudy {
                run_on: "2026-11-26",
                first_month: "2024-12",
                last_month: "2026-10",
                months: 23,
                months_positive: 20,
                bot_months: 115,
                mean_per_bot_month_pct: 0.64,
                worst_month: "2026-01",
                worst_month_pct: -2.88,
                worst_bot_drawdown_pct: -14.9,
                liquidated_bots: 0,
                liquidated_bots_if_left_open: 0,
                reference_id: "dca_long_classic",
                reference_mean_pct: 0.53,
                months_ahead_of_reference: 11,
            }),
        },
    }
}

/// The same settings run on a wider pair list than the template's own (lab
/// pre-reg `prereg_cluster_veto`, 15 Oct 2026, base arm): one 1000 USDT bot per
/// (pair, month) on the top 30 USDT perps by 90-day quote volume. Mean return
/// per bot-month, %, and the worst bot's max drawdown over all splits, %.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WideUniverse {
    pub top_n: u32,
    pub train_mean_pct: f64,
    pub valid_mean_pct: f64,
    pub test_mean_pct: f64,
    pub worst_bot_drawdown_pct: f64,
}

/// Only templates that were actually run on the wider list have a value.
pub fn wide_universe(id: &str) -> Option<WideUniverse> {
    match id {
        "dca_long_classic" => Some(WideUniverse {
            top_n: 30,
            train_mean_pct: -0.44,
            valid_mean_pct: -0.79,
            test_mean_pct: 0.62,
            worst_bot_drawdown_pct: -97.7,
        }),
        _ => None,
    }
}

/// Every shipped template in the website's order (T01 to T12, then Steady),
/// the ones that passed first.
pub fn all() -> Vec<Preset> {
    let mut v = vec![
        dca_long_classic(),
        dca_long_safe(),
        dca_long_quick(),
        dca_long_btc(),
        dca_long_alts(),
        dca_long_stop(),
        dca_short_classic(),
        dca_short_safe(),
        grid_neutral(),
        grid_neutral_tight(),
        grid_long_trail(),
        grid_short(),
        dca_long_steady(),
    ];
    v.sort_by_key(|p| p.verdict != "presetReady");
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::strategy::validate::validate;

    #[test]
    fn preset_is_valid_once_a_symbol_is_picked() {
        for p in all() {
            let mut cfg = p.config.clone();
            assert_eq!(validate(&cfg, 2).err().map(|e| e.code), Some("symbolInvalid"));
            cfg.symbol = "BTCUSDT".into();
            assert_eq!(validate(&cfg, 2), Ok(()));
            assert_eq!(p.history.label, "historicalSimulation");
        }
    }

    /// A template ships with its verdict, a failed one with at least one
    /// reason, and the passed ones come first.
    #[test]
    fn every_template_carries_an_honest_verdict() {
        let all = all();
        assert_eq!(all.len(), 13);
        let mut ids: Vec<_> = all.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 13, "ids are unique");
        let first_other = all.iter().position(|p| p.verdict != "presetReady").unwrap_or(all.len());
        assert!(all[first_other..].iter().all(|p| p.verdict != "presetReady"), "passed ones first");
        for p in &all {
            let first_test = p.history.splits.len() == 3 && p.history.test_worst_bot_drawdown_pct.is_some();
            match p.verdict {
                "presetReady" => {
                    assert!(first_test, "{}", p.id);
                    assert!(p.fail_reasons.is_empty(), "{}", p.id);
                    assert!(p.history.splits.iter().all(|s| s.mean_per_bot_month_pct > 0.0), "{}", p.id);
                    assert_eq!(p.history.liquidations, 0, "{}", p.id);
                }
                "failed" => {
                    assert!(first_test, "{}", p.id);
                    assert!(!p.fail_reasons.is_empty(), "{}", p.id);
                }
                // Outside the first test: no splits, no first-test figures,
                // its own month-end run instead, and never "proven".
                "underReview" => {
                    assert!(p.fail_reasons.is_empty(), "{}", p.id);
                    assert!(p.history.splits.is_empty(), "{}", p.id);
                    let h = &p.history;
                    assert!(h.test_bots.is_none() && h.test_worst_bot_drawdown_pct.is_none() && h.test_sign_test_p.is_none(), "{}", p.id);
                    assert!(h.max_deal_days.is_none() && h.open_deals_at_data_end.is_none(), "{}", p.id);
                    let m = h.month_end.as_ref().expect("month-end run");
                    assert!(m.mean_per_bot_month_pct > 0.0 && m.liquidated_bots == 0 && m.liquidated_bots_if_left_open == 0, "{}", p.id);
                    assert!(m.months_positive <= m.months, "{}", p.id);
                }
                v => panic!("unknown verdict {v}"),
            }
            if first_test {
                assert!(p.history.month_end.is_none(), "{}", p.id);
            }
            assert_eq!(p.config.preset_id.as_deref(), Some(p.id));
            assert_eq!(p.config.leverage, 1, "templates are 1x");
        }
        let ready: Vec<_> = all.iter().filter(|p| p.verdict == "presetReady").map(|p| p.id).collect();
        assert_eq!(ready, vec!["dca_long_classic", "dca_long_safe"]);
    }

    #[test]
    fn the_october_recheck_is_carried_by_classic_and_safe_only() {
        // The two templates that passed stay, marked under review with the
        // partial month's result; no other template carries a recheck.
        for p in all() {
            match p.id {
                "dca_long_classic" | "dca_long_safe" => {
                    let r = p.history.recheck.as_ref().expect("recheck");
                    assert_eq!((r.test_window_end, r.next_read), ("2026-09-27", "2026-11-01"));
                    assert!(r.partial_month_mean_pct < 0.0);
                    assert_eq!(p.verdict, "presetReady");
                }
                _ => assert!(p.history.recheck.is_none(), "{}", p.id),
            }
        }
        let test = |id: &str| all().into_iter().find(|p| p.id == id).unwrap().history.splits[2].mean_per_bot_month_pct;
        assert_eq!((test("dca_long_classic"), test("dca_long_safe")), (1.90, 1.45));
    }

    /// The website lists T01 to T12 in this order; Steady is the 13th.
    #[test]
    fn templates_follow_the_website_order_and_names() {
        let got: Vec<_> = all().into_iter().map(|p| (p.id, p.config.name)).collect();
        let want = [
            ("dca_long_classic", "DCA Long Classic"),
            ("dca_long_safe", "DCA Long Wide"),
            ("dca_long_quick", "DCA Long Quick"),
            ("dca_long_btc", "DCA Long BTC"),
            ("dca_long_alts", "DCA Long Alts"),
            ("dca_long_stop", "DCA Long Stop"),
            ("dca_short_classic", "DCA Short Classic"),
            ("dca_short_safe", "DCA Short Wide"),
            ("grid_neutral", "Grid Neutral"),
            ("grid_neutral_tight", "Grid Neutral Tight"),
            ("grid_long_trail", "Grid Long Trailing"),
            ("grid_short", "Grid Short"),
            ("dca_long_steady", "DCA Long Steady"),
        ];
        assert_eq!(got.len(), want.len());
        for ((id, name), (wid, wname)) in got.iter().zip(want) {
            assert_eq!((*id, name.as_str()), (wid, wname));
        }
    }

    /// Steady = candidate AL1: Classic with only the approved changes, and
    /// a smallest order of 14.10 USDT at a 1000 USDT budget.
    #[test]
    fn dca_long_steady_is_classic_with_the_al1_changes() {
        let steady = dca_long_steady();
        let classic = dca_long_classic();
        let (StrategyParams::Dca(s), StrategyParams::Dca(c)) = (&steady.config.params, &classic.config.params) else {
            panic!("both DCA");
        };
        assert_eq!((s.max_so, s.so_step_pct, s.step_scale, s.volume_scale, s.tp_pct, s.sl_pct), (8, 2.0, 1.3, 1.6, 1.5, None));
        let mut as_classic = s.clone();
        as_classic.so_step_pct = c.so_step_pct;
        as_classic.volume_scale = c.volume_scale;
        as_classic.tp_pct = c.tp_pct;
        assert_eq!(&as_classic, c, "nothing else differs from Classic");
        let (a, b) = (&steady.config, &classic.config);
        assert_eq!((a.leverage, a.side, a.market, a.budget), (1, Side::Long, MarketKind::Futures, 1000.0));
        assert_eq!((a.leverage, a.side, a.market, a.budget), (b.leverage, b.side, b.market, b.budget));
        assert_eq!((a.max_drawdown_pct, a.pause_on_btc_break, a.portfolio_breaker), (None, false, false));
        assert_eq!(a.restart, b.restart);
        assert_eq!(a.start, b.start);
        assert_eq!((steady.universe.rule, steady.universe.rank_from, steady.universe.top_n), ("topUsdtPerpsByQuoteVolume", 1, 5));
        assert_eq!((steady.situation, steady.note), ("risingMajors", Some("dca_long_steady")));
        let mut cfg = steady.config.clone();
        cfg.symbol = "BTCUSDT".into();
        assert!(keeps_provenance(&cfg));
        // 14.10 USDT is the full ladder's smallest order; rule L trims it at 1x
        let cfg = crate::bot::strategy::stop_rule::without_rule_l(cfg);
        let smallest = crate::bot::strategy::validate::smallest_order_notional(&cfg);
        assert!((smallest - 14.10).abs() < 0.005, "{smallest}");
    }

    #[test]
    fn dca_long_classic_is_outside_the_portfolio_breaker() {
        let p = dca_long_classic();
        assert!(!p.config.portfolio_breaker, "simulated without a breaker");
        let mut cfg = p.config.clone();
        cfg.symbol = "ETHUSDT".into();
        assert_eq!(validate(&cfg, 1), Ok(()));
        // The wire carries it, so the form can prefill it off.
        let v = serde_json::to_value(&p.config).unwrap();
        assert_eq!(v["portfolioBreaker"], serde_json::json!(false));
    }

    #[test]
    fn manual_defaults_are_inside_the_portfolio_breaker() {
        use crate::bot::strategy::commands::default_config;
        use crate::bot::strategy::model::StrategyKind;
        for kind in [StrategyKind::Dca, StrategyKind::Grid] {
            assert!(default_config(kind, "binance".into(), "BTCUSDT".into()).portfolio_breaker, "{kind:?}");
        }
    }

    #[test]
    fn a_config_saved_before_the_flag_loads_inside_the_breaker() {
        let mut v = serde_json::to_value(dca_long_classic().config).unwrap();
        v.as_object_mut().unwrap().remove("portfolioBreaker");
        let cfg: StrategyConfig = serde_json::from_value(v).unwrap();
        assert!(cfg.portfolio_breaker, "old rows keep today's behaviour");
    }

    /// The headline numbers are per bot-month (a new bot each month), never
    /// one persistent bot.
    #[test]
    fn every_template_states_the_bot_month_capital_model() {
        for p in all() {
            let want = if p.history.month_end.is_some() { "botPerSymbolMonthEnd" } else { "botPerSymbolMonth" };
            assert_eq!(p.capital_model, want, "{}", p.id);
        }
    }

    /// A bot made from a template before rule L carries the template's old
    /// stops: it keeps its preset id (the results were simulated with
    /// those), so loading or saving it in 0.4.0 does not drop the link.
    #[test]
    fn a_template_bot_from_before_rule_l_keeps_its_preset() {
        for p in all() {
            let mut old = p.config.clone();
            old.params = legacy_params(p.id, &p.config.params);
            if p.universe.rule == "btcOnly" {
                old.symbol = "BTCUSDT".into();
            }
            assert!(keeps_provenance(&old), "{}", p.id);
            assert!(keeps_provenance(&StrategyConfig { params: p.config.params.clone(), ..old.clone() }), "{} today", p.id);
            // another stop is still a different bot
            let mut other = old.clone();
            match &mut other.params {
                StrategyParams::Dca(q) => q.sl_pct = Some(11.0),
                StrategyParams::Grid(q) => q.stop_out_pct = Some(11.0),
            }
            assert!(!keeps_provenance(&other), "{}", p.id);
        }
    }

    /// Provenance follows the settings: an edit or a clone that leaves the
    /// simulated settings drops the preset id, a rename or budget does not.
    #[test]
    fn provenance_holds_only_while_the_simulated_settings_hold() {
        let mut cfg = dca_long_classic().config;
        cfg.symbol = "ETHUSDT".into();
        assert!(keeps_provenance(&cfg));
        let mut renamed = cfg.clone();
        renamed.name = "Mine".into();
        renamed.budget = 200.0;
        assert!(keeps_provenance(&renamed));
        let mut lev = cfg.clone();
        lev.leverage = 2;
        assert!(!keeps_provenance(&lev));
        let mut breaker = cfg.clone();
        breaker.portfolio_breaker = true;
        assert!(!keeps_provenance(&breaker));
        let mut tp = cfg.clone();
        if let StrategyParams::Dca(p) = &mut tp.params {
            p.tp_pct = 1.0;
        }
        assert!(!keeps_provenance(&tp));
        let mut unknown = cfg.clone();
        unknown.preset_id = Some("nope".into());
        assert!(!keeps_provenance(&unknown));
        unknown.preset_id = None;
        assert!(!keeps_provenance(&unknown));
        // a BTC-only template holds on BTCUSDT only
        let mut btc = dca_long_btc().config;
        btc.symbol = "ETHUSDT".into();
        assert!(!keeps_provenance(&btc));
        btc.symbol = "BTCUSDT".into();
        assert!(keeps_provenance(&btc));
    }

    /// Preset parity lives in the form (`matchesPreset`): the flag is part of
    /// it, so switching the breaker on makes the preset's numbers no longer
    /// describe the bot, and leaving it at the preset's value keeps parity.
    #[test]
    fn preset_parity_includes_the_portfolio_breaker() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/pages/Bots/strategy/StrategyForm.tsx");
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let start = text.find("export function matchesPreset").expect("matchesPreset");
        let end = start + text[start..].find("\n}\n").expect("fn end");
        assert!(text[start..end].contains("a.portfolioBreaker === cfg.portfolioBreaker"));
    }

    /// Why DCA Long Stop is no longer offered: with the template's own stop
    /// rule the two resolve to the same bot at every leverage, on the same
    /// pairs. They differ only in the safety orders the stop drops anyway.
    #[test]
    fn dca_long_stop_runs_as_dca_long_classic() {
        use crate::bot::strategy::stop_rule::effective;
        let (a, b) = (dca_long_classic(), dca_long_stop());
        assert_ne!(a.config.params, b.config.params, "8 and 6 safety orders before the stop");
        assert_eq!(
            serde_json::to_value(&a.universe).unwrap(),
            serde_json::to_value(&b.universe).unwrap(),
            "same pair list"
        );
        for leverage in 1..=20 {
            let run = |p: &Preset| {
                let cfg = StrategyConfig {
                    leverage,
                    symbol: "BTCUSDT".into(),
                    name: "x".into(),
                    preset_id: None,
                    ..p.config.clone()
                };
                effective(&cfg).into_owned()
            };
            assert_eq!(run(&a), run(&b), "{leverage}x");
        }
        let StrategyParams::Dca(p) = effective(&a.config).params.clone() else { panic!() };
        assert_eq!((p.max_so, p.sl_pct.map(f64::round)), (5, Some(20.0)));
    }

    #[test]
    fn only_dca_long_stop_is_replaced() {
        let gone: Vec<_> = all().iter().filter_map(|p| Some((p.id, replaced_by(p.id)?))).collect();
        assert_eq!(gone, [("dca_long_stop", "dca_long_classic")]);
    }

    #[test]
    fn only_todays_unchanged_form_counts_as_the_current_template() {
        for p in all() {
            let mut cfg = StrategyConfig { symbol: "BTCUSDT".into(), budget: 321.0, name: "Mine".into(), ..p.config.clone() };
            assert!(is_current_template(&cfg), "{}", p.id);
            cfg.params = legacy_params(p.id, &p.config.params);
            assert!(keeps_provenance(&cfg) && !is_current_template(&cfg), "{} before rule L", p.id);
        }
        let mut edited = dca_long_classic().config;
        edited.leverage = 2;
        assert!(!is_current_template(&edited));
        edited.leverage = 1;
        edited.preset_id = None;
        assert!(!is_current_template(&edited), "a custom bot is no template");
    }
}
