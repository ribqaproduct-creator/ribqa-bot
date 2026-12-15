//! Backtest runs (DCA / Grid historical simulations). Desktop-only, local:
//! the newest `KEEP_RUNS` are kept, older ones are pruned on insert. A run is
//! a simulation over DataHub candles, never a trade: nothing here touches
//! `trades`, `open_positions` or the strategy-bot tables.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::bot::strategy::backtest::BacktestResult;
use crate::bot::strategy::robust::{self, Holdout, PeriodResult};
use crate::bot::strategy::model::{MarketKind, StrategyConfig};

pub const KEEP_RUNS: u32 = 50;

pub fn migrate(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS backtest_runs (
            id TEXT PRIMARY KEY,
            created_at INTEGER NOT NULL,
            kind TEXT NOT NULL CHECK(kind IN ('dca','grid')),
            name TEXT NOT NULL,
            symbol TEXT NOT NULL,
            market TEXT NOT NULL,
            interval TEXT NOT NULL,
            start_ms INTEGER NOT NULL,
            end_ms INTEGER NOT NULL,
            total_pnl_pct REAL NOT NULL,
            max_drawdown_pct REAL NOT NULL,
            closed_cycles INTEGER NOT NULL,
            open_at_end INTEGER NOT NULL,
            coverage_pct REAL,
            run_json TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS backtest_runs_created ON backtest_runs (created_at DESC);
        CREATE TABLE IF NOT EXISTS backtest_ledger (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_at INTEGER NOT NULL,
            symbol TEXT NOT NULL,
            market TEXT NOT NULL,
            kind TEXT NOT NULL,
            settings_hash TEXT NOT NULL,
            mode TEXT NOT NULL CHECK(mode IN ('single','multiStart')),
            run_id TEXT,
            interval TEXT NOT NULL,
            start_ms INTEGER NOT NULL,
            end_ms INTEGER NOT NULL,
            holdout_pct REAL,
            tuning_json TEXT NOT NULL,
            held_json TEXT
        );
        CREATE INDEX IF NOT EXISTS backtest_ledger_pair ON backtest_ledger (symbol, market, id);",
    )
    .map_err(|_| "backtest table migration failed".to_string())
}

/// What the candles were and where they came from.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BacktestData {
    /// The history route's `source` label(s).
    pub source: String,
    /// Candles used (after dedupe and cleaning).
    pub candle_count: u64,
    /// Candles the server expected for the window, if it said.
    pub expected_candles: Option<u64>,
    /// candle_count / expected, %, from the server's coverage when present.
    pub coverage_pct: Option<f64>,
    /// Holes in the bar grid between the first and last candle.
    pub missing_bars: u64,
    /// Malformed, unparseable or still-forming candles dropped.
    pub dropped_candles: u32,
    pub requests: u32,
    /// True when historical funding was charged (futures runs from 8 Dec
    /// 2026 on). Older runs and spot: false.
    pub funding_included: bool,
    /// Bars whose funding could not be read ("funding missing", charged 0
    /// and flagged, as paper does).
    #[serde(default)]
    pub funding_missing_bars: u64,
    /// Cost model of the run: 0 = before 8 Dec 2026 (flat 5 USDT minimum,
    /// no lot rounding, no funding); `COST_MODEL_VERSION` since.
    #[serde(default)]
    pub cost_model: u32,
    /// "symbol" (the symbol's own minimum and lot step were applied) or
    /// "fallback" (rules not read: the 5 USDT floor). Empty on old runs.
    #[serde(default)]
    pub min_order_source: String,
    /// The smallest order applied at the first bar's open, USDT.
    #[serde(default)]
    pub min_order_usdt: Option<f64>,
}

/// The cost model of runs made from 8 Dec 2026 on: symbol minimums, lot
/// rounding and historical funding. The backtest page names the date
/// (2026-12-08) and marks older runs.
pub const COST_MODEL_VERSION: u32 = 2;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BacktestRun {
    pub id: String,
    pub created_at: u64,
    pub config: StrategyConfig,
    pub symbol: String,
    pub market: MarketKind,
    pub interval: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub data: BacktestData,
    pub result: BacktestResult,
    /// Tuning and held-aside parts (runs from 8 Dec 2026 on with the split
    /// on). Left out of the JSON when absent, so older runs round-trip
    /// unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holdout: Option<Holdout>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BacktestRunSummary {
    pub id: String,
    pub created_at: u64,
    pub kind: String,
    pub name: String,
    pub symbol: String,
    pub market: String,
    pub interval: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub total_pnl_pct: f64,
    pub max_drawdown_pct: f64,
    pub closed_cycles: u32,
    pub open_at_end: bool,
    pub coverage_pct: Option<f64>,
}

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

/// Inserts a run and prunes everything beyond the newest `KEEP_RUNS`.
pub fn insert(conn: &Connection, run: &BacktestRun) -> Result<(), String> {
    let json = serde_json::to_string(run).map_err(|e| e.to_string())?;
    let r = &run.result;
    conn.execute(
        "INSERT INTO backtest_runs (id, created_at, kind, name, symbol, market, interval, start_ms, end_ms,
            total_pnl_pct, max_drawdown_pct, closed_cycles, open_at_end, coverage_pct, run_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            run.id,
            run.created_at as i64,
            run.config.kind().as_str(),
            run.config.name,
            run.symbol,
            run.market.as_str(),
            run.interval,
            run.start_ms as i64,
            run.end_ms as i64,
            r.total_pnl_pct,
            r.max_drawdown_pct,
            i64::from(r.closed_cycles),
            i64::from(r.open_at_end.is_some()),
            run.data.coverage_pct,
            json,
        ],
    )
    .map_err(err)?;
    conn.execute(
        "DELETE FROM backtest_runs WHERE id NOT IN
            (SELECT id FROM backtest_runs ORDER BY created_at DESC, id DESC LIMIT ?1)",
        params![i64::from(KEEP_RUNS)],
    )
    .map_err(err)?;
    Ok(())
}

pub fn list(conn: &Connection) -> Result<Vec<BacktestRunSummary>, String> {
    let mut st = conn
        .prepare(
            "SELECT id, created_at, kind, name, symbol, market, interval, start_ms, end_ms,
                total_pnl_pct, max_drawdown_pct, closed_cycles, open_at_end, coverage_pct
             FROM backtest_runs ORDER BY created_at DESC, id DESC LIMIT ?1",
        )
        .map_err(err)?;
    let rows = st
        .query_map(params![i64::from(KEEP_RUNS)], |r| {
            Ok(BacktestRunSummary {
                id: r.get(0)?,
                created_at: r.get::<_, i64>(1)? as u64,
                kind: r.get(2)?,
                name: r.get(3)?,
                symbol: r.get(4)?,
                market: r.get(5)?,
                interval: r.get(6)?,
                start_ms: r.get::<_, i64>(7)? as u64,
                end_ms: r.get::<_, i64>(8)? as u64,
                total_pnl_pct: r.get(9)?,
                max_drawdown_pct: r.get(10)?,
                closed_cycles: r.get::<_, i64>(11)? as u32,
                open_at_end: r.get::<_, i64>(12)? != 0,
                coverage_pct: r.get(13)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

pub fn get(conn: &Connection, id: &str) -> Result<Option<BacktestRun>, String> {
    let json: Option<String> = conn
        .query_row("SELECT run_json FROM backtest_runs WHERE id = ?1", params![id], |r| r.get(0))
        .optional()
        .map_err(err)?;
    match json {
        Some(j) => serde_json::from_str(&j).map(Some).map_err(|_| "backtestRunUnreadable".to_string()),
        None => Ok(None),
    }
}

/// True when a row was removed.
pub fn delete(conn: &Connection, id: &str) -> Result<bool, String> {
    conn.execute("DELETE FROM backtest_runs WHERE id = ?1", params![id])
        .map(|n| n > 0)
        .map_err(err)
}

/// Removes every stored run; returns how many.
pub fn delete_all(conn: &Connection) -> Result<usize, String> {
    conn.execute("DELETE FROM backtest_runs", []).map_err(err)
}

/// Ledger rows kept (oldest pruned beyond this). The ledger is separate
/// from the run list: deleting runs does not reset the count of settings
/// tried.
pub const LEDGER_KEEP: u32 = 5000;

/// One stored ledger row, read back (tests check what is written; the
/// page shows only the count, so no command serves rows yet).
#[cfg(test)]
/// One backtest made on a pair: its settings hash and both results. The
/// multi-start mode records its full-window start as the tuning result.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub id: i64,
    pub created_at: u64,
    pub symbol: String,
    pub market: String,
    pub kind: String,
    pub settings_hash: String,
    /// "single" or "multiStart".
    pub mode: String,
    pub run_id: Option<String>,
    pub interval: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub holdout_pct: Option<f64>,
    pub tuning: PeriodResult,
    pub held: Option<PeriodResult>,
}

/// What `ledger_insert` writes (the id and time are the store's).
pub struct LedgerNew<'a> {
    pub created_at: u64,
    pub symbol: &'a str,
    pub market: MarketKind,
    pub config: &'a StrategyConfig,
    pub settings_hash: &'a str,
    pub mode: &'a str,
    pub run_id: Option<&'a str>,
    pub interval: &'a str,
    pub start_ms: u64,
    pub end_ms: u64,
    pub holdout_pct: Option<f64>,
    pub tuning: &'a PeriodResult,
    pub held: Option<&'a PeriodResult>,
}

/// Records one backtest and returns the distinct settings tried on its
/// pair so far, this one included.
pub fn ledger_insert(conn: &Connection, e: &LedgerNew) -> Result<u32, String> {
    let tuning = serde_json::to_string(e.tuning).map_err(|x| x.to_string())?;
    let held = e.held.map(serde_json::to_string).transpose().map_err(|x| x.to_string())?;
    conn.execute(
        "INSERT INTO backtest_ledger (created_at, symbol, market, kind, settings_hash, mode, run_id, interval,
            start_ms, end_ms, holdout_pct, tuning_json, held_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            e.created_at as i64,
            e.symbol,
            e.market.as_str(),
            e.config.kind().as_str(),
            e.settings_hash,
            e.mode,
            e.run_id,
            e.interval,
            e.start_ms as i64,
            e.end_ms as i64,
            e.holdout_pct,
            tuning,
            held,
        ],
    )
    .map_err(err)?;
    conn.execute(
        "DELETE FROM backtest_ledger WHERE id NOT IN
            (SELECT id FROM backtest_ledger ORDER BY id DESC LIMIT ?1)",
        params![i64::from(LEDGER_KEEP)],
    )
    .map_err(err)?;
    tried_settings(conn, e.symbol, e.market.as_str())
}

/// Distinct settings run on a pair (symbol + market), every mode counted.
pub fn tried_settings(conn: &Connection, symbol: &str, market: &str) -> Result<u32, String> {
    let mut st = conn
        .prepare("SELECT settings_hash FROM backtest_ledger WHERE symbol = ?1 AND market = ?2")
        .map_err(err)?;
    let hashes: Vec<String> = st
        .query_map(params![symbol, market], |r| r.get(0))
        .map_err(err)?
        .collect::<Result<_, _>>()
        .map_err(err)?;
    Ok(robust::distinct_settings(hashes.iter().map(String::as_str)))
}

/// A pair's ledger, newest first (at most `limit` rows).
#[cfg(test)]
pub fn ledger_for_pair(conn: &Connection, symbol: &str, market: &str, limit: u32) -> Result<Vec<LedgerEntry>, String> {
    let mut st = conn
        .prepare(
            "SELECT id, created_at, symbol, market, kind, settings_hash, mode, run_id, interval, start_ms, end_ms,
                holdout_pct, tuning_json, held_json
             FROM backtest_ledger WHERE symbol = ?1 AND market = ?2 ORDER BY id DESC LIMIT ?3",
        )
        .map_err(err)?;
    let rows = st
        .query_map(params![symbol, market, i64::from(limit)], |r| {
            let tuning: String = r.get(12)?;
            let held: Option<String> = r.get(13)?;
            Ok((
                LedgerEntry {
                    id: r.get(0)?,
                    created_at: r.get::<_, i64>(1)? as u64,
                    symbol: r.get(2)?,
                    market: r.get(3)?,
                    kind: r.get(4)?,
                    settings_hash: r.get(5)?,
                    mode: r.get(6)?,
                    run_id: r.get(7)?,
                    interval: r.get(8)?,
                    start_ms: r.get::<_, i64>(9)? as u64,
                    end_ms: r.get::<_, i64>(10)? as u64,
                    holdout_pct: r.get(11)?,
                    tuning: PeriodResult::refused(&[], String::new()),
                    held: None,
                },
                tuning,
                held,
            ))
        })
        .map_err(err)?;
    let mut out = Vec::new();
    for row in rows {
        let (mut e, tuning, held) = row.map_err(err)?;
        e.tuning = serde_json::from_str(&tuning).map_err(|_| "backtestRunUnreadable".to_string())?;
        e.held = held
            .map(|h| serde_json::from_str(&h))
            .transpose()
            .map_err(|_| "backtestRunUnreadable".to_string())?;
        out.push(e);
    }
    Ok(out)
}

impl super::StoreManager {
    pub fn backtests<T>(&self, dir: &std::path::Path, f: impl FnOnce(&Connection) -> Result<T, String>) -> Result<T, String> {
        self.with_conn(dir, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::strategy::backtest;
    use crate::bot::strategy::driver::tests::{sample_bot, wave};

    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        migrate(&c).unwrap();
        c
    }

    fn run(id: &str, at: u64) -> BacktestRun {
        let cfg = sample_bot().cfg;
        let bars = wave();
        let result = backtest::run(&cfg, &bars).unwrap();
        BacktestRun {
            id: id.into(),
            created_at: at,
            symbol: cfg.symbol.clone(),
            market: cfg.market,
            config: cfg,
            interval: "1h".into(),
            start_ms: bars[0].open_ms,
            end_ms: bars[bars.len() - 1].close_ms + 1,
            data: BacktestData {
                source: "test".into(),
                candle_count: bars.len() as u64,
                expected_candles: Some(bars.len() as u64),
                coverage_pct: Some(100.0),
                missing_bars: 0,
                dropped_candles: 0,
                requests: 1,
                funding_included: false,
                funding_missing_bars: 0,
                cost_model: COST_MODEL_VERSION,
                min_order_source: "fallback".into(),
                min_order_usdt: Some(5.0),
            },
            result,
            holdout: None,
        }
    }

    #[test]
    fn delete_all_empties_the_list() {
        let c = db();
        migrate(&c).unwrap();
        for i in 0..3u64 {
            insert(&c, &run(&format!("bt_{i}"), i)).unwrap();
        }
        assert_eq!(delete_all(&c).unwrap(), 3);
        assert!(list(&c).unwrap().is_empty());
        assert_eq!(delete_all(&c).unwrap(), 0);
    }

    #[test]
    fn round_trip_list_delete_and_keep_newest_50() {
        let c = db();
        migrate(&c).unwrap();
        let first = run("bt_a", 1);
        insert(&c, &first).unwrap();
        assert_eq!(get(&c, "bt_a").unwrap().as_ref(), Some(&first), "bit-identical round trip");
        for i in 0..55u64 {
            insert(&c, &run(&format!("bt_{i:03}"), 100 + i)).unwrap();
        }
        let l = list(&c).unwrap();
        assert_eq!(l.len(), 50);
        assert_eq!(l[0].id, "bt_054", "newest first");
        assert!(get(&c, "bt_a").unwrap().is_none(), "oldest pruned");
        assert_eq!(l[0].kind, "dca");
        assert!(delete(&c, "bt_054").unwrap());
        assert!(!delete(&c, "bt_054").unwrap());
        assert_eq!(list(&c).unwrap().len(), 49);
    }

    fn ledger_row<'a>(cfg: &'a StrategyConfig, hash: &'a str, symbol: &'a str, tuning: &'a PeriodResult, at: u64) -> LedgerNew<'a> {
        LedgerNew {
            created_at: at,
            symbol,
            market: cfg.market,
            config: cfg,
            settings_hash: hash,
            mode: "single",
            run_id: None,
            interval: "1h",
            start_ms: 0,
            end_ms: 1,
            holdout_pct: Some(25.0),
            tuning,
            held: Some(tuning),
        }
    }

    #[test]
    fn the_ledger_counts_distinct_settings_per_pair_and_outlives_the_run_list() {
        let c = db();
        let cfg = sample_bot().cfg;
        let tuning = robust::run_period(&cfg, &wave(), None);
        let a = robust::settings_hash(&cfg, "1h");
        let other = StrategyConfig { budget: cfg.budget * 2.0, ..cfg.clone() };
        let b = robust::settings_hash(&other, "1h");
        assert_eq!(ledger_insert(&c, &ledger_row(&cfg, &a, "BTCUSDT", &tuning, 1)).unwrap(), 1);
        assert_eq!(ledger_insert(&c, &ledger_row(&cfg, &a, "BTCUSDT", &tuning, 2)).unwrap(), 1, "the same settings again");
        assert_eq!(ledger_insert(&c, &ledger_row(&other, &b, "BTCUSDT", &tuning, 3)).unwrap(), 2);
        assert_eq!(ledger_insert(&c, &ledger_row(&cfg, &a, "ETHUSDT", &tuning, 4)).unwrap(), 1, "another pair counts apart");
        // Deleting runs does not reset the ledger.
        insert(&c, &run("bt_x", 5)).unwrap();
        delete_all(&c).unwrap();
        assert_eq!(tried_settings(&c, "BTCUSDT", cfg.market.as_str()).unwrap(), 2);
        let rows = ledger_for_pair(&c, "BTCUSDT", cfg.market.as_str(), 10).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].settings_hash, b, "newest first");
        assert_eq!(rows[0].tuning, tuning, "results round-trip");
        assert_eq!(rows[0].held.as_ref(), Some(&tuning));
        assert_eq!(rows[0].kind, "dca");
        assert_eq!(ledger_for_pair(&c, "BTCUSDT", cfg.market.as_str(), 1).unwrap().len(), 1);
    }

    #[test]
    fn a_run_without_a_holdout_round_trips_unchanged() {
        let r = run("bt_old", 1);
        let v = serde_json::to_value(&r).unwrap();
        assert!(v.get("holdout").is_none(), "left out when absent");
        let back: BacktestRun = serde_json::from_value(v).unwrap();
        assert_eq!(back, r);
    }
}
