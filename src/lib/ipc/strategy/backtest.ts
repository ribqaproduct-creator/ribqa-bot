/**
 * Backtest IPC bridge (mirrors src-tauri/src/bot/strategy/backtest*.rs and
 * src-tauri/src/store/backtest.rs). A run replays a DCA / Grid config over
 * DataHub candles (Sentinel API, signed-in session) through the paper
 * engine's own bar driver. The UI never fetches candles itself.
 *
 * Errors are codes: `backtest.errors.<code>` first, then `strategy.errors.*`
 * (validation), optionally "code|detail".
 */

import { devMock, inTauri, invoke, listenEvent, type Unlisten } from "../bridge";
import type { BudgetFloor, MarketKind, StrategyConfig } from "./strategy";

export type BacktestInterval = "15m" | "1h" | "4h" | "1d";
export const BACKTEST_INTERVALS: BacktestInterval[] = ["15m", "1h", "4h", "1d"];

export interface BacktestCycle {
  seq: number;
  openedAt: number;
  closedAt: number;
  exit: string;
  anchorPrice: number;
  avgEntry: number | null;
  soFilled: number | null;
  gridClosingFills: number | null;
  fills: number;
  feesQuote: number;
  fundingQuote: number;
  pnlQuote: number;
  pnlPctBudget: number;
  maxAdversePct: number;
  /** Still open at the last bar; closed there at market (exit "end"). */
  openAtEnd: boolean;
}

export interface BacktestResult {
  budget: number;
  bars: number;
  firstBarMs: number;
  lastBarMs: number;
  closedCycles: number;
  wins: number;
  losses: number;
  closedPnlQuote: number;
  openAtEnd: BacktestCycle | null;
  openAtEndPnlQuote: number;
  totalPnlQuote: number;
  totalPnlPct: number;
  maxDrawdownQuote: number;
  maxDrawdownPct: number;
  longestUnderwaterMs: number;
  deepestSo: number | null;
  gridClosingFills: number | null;
  totalFills: number;
  liquidations: number;
  feesQuote: number;
  fundingQuote: number;
  /** Worst bar-close MTM of any deal, % of budget (<= 0); 0 on runs stored before 8 Dec 2026. */
  worstAdversePct?: number;
  /** Longest deal, ms; 0 on runs stored before 8 Dec 2026. */
  longestCycleMs?: number;
  exits: Record<string, number>;
  endState: string;
  deadReason: string | null;
  /** Close time (ms) of the stop-loss exit that paused the run; absent before 13 Dec 2026. */
  pausedAfterStopAt?: number | null;
  /** strategy.notes.* keys and how often they fired. */
  notes: Record<string, number>;
  utilisationInPosition: number;
  utilisationCommitted: number;
  equity: { ts: number; equity: number }[];
  cycles: BacktestCycle[];
  cyclesTruncated: boolean;
}

export interface BacktestData {
  source: string;
  candleCount: number;
  expectedCandles: number | null;
  coveragePct: number | null;
  missingBars: number;
  droppedCandles: number;
  requests: number;
  /** True when historical funding was charged (futures runs from 8 Dec 2026). */
  fundingIncluded: boolean;
  /** Bars whose funding could not be read (flagged, charged 0). */
  fundingMissingBars?: number;
  /** 0 = run made before the 8 Dec 2026 cost model; 2 since. */
  costModel?: number;
  /** "symbol": the symbol's own minimum and lot step; "fallback": rules not read, 5 USDT. Empty on old runs. */
  minOrderSource?: string;
  minOrderUsdt?: number | null;
}

/** The cost model of runs made from this date on (symbol minimums, lot rounding, funding). */
export const COST_MODEL_CHANGED = "2026-12-08";
export const COST_MODEL_VERSION = 2;

/** Mirrors `robust::PeriodResult`: one run's figures in the robustness views. */
export interface PeriodResult {
  startMs: number;
  /** Exclusive end (last bar's close + 1). */
  endMs: number;
  bars: number;
  /** Null when the period was refused (`error` says why). */
  totalPnlPct: number | null;
  totalPnlQuote: number | null;
  maxDrawdownPct: number | null;
  liquidations: number;
  closedCycles: number;
  wins: number;
  losses: number;
  openAtEnd: boolean;
  /** A stop exit fired (DCA stop loss, grid stop-out, or the bot's drawdown stop). */
  stopFired: boolean;
  /** A stop-loss exit paused this start at this time (ms): no cycle after it. */
  pausedAfterStopAt?: number | null;
  fundingMissingBars: number;
  /** "code|detail" when the period could not be run. */
  error?: string;
}

/** Mirrors `robust::Holdout`: the tuning and held-aside parts of a run. */
export interface Holdout {
  pct: number;
  /** Open time of the first held-aside bar. */
  splitMs: number;
  tuning: PeriodResult;
  held: PeriodResult;
  settingsHash: string;
  /** Distinct settings run on this pair (symbol + market) up to and including this run. */
  triedSettings: number;
}

/** Held-aside share of the range (robust::HOLDOUT_*). */
export const HOLDOUT_DEFAULT_PCT = 25;
export const HOLDOUT_CHOICES = [10, 25, 50] as const;
/** Each part needs this many bars (robust::HOLDOUT_MIN_BARS). */
export const HOLDOUT_MIN_BARS = 24;

/**
 * Bars held aside for `pct` of a window, or null when either part would be
 * shorter than 24 bars (Rust then runs the window whole). Mirrors
 * `robust::holdout_split` on the window's full bar count.
 */
export function heldAsideBars(windowMs: number, intervalMs: number, pct: number): number | null {
  if (!(intervalMs > 0) || !(windowMs > 0) || pct < 10 || pct > 50) return null;
  const len = Math.floor(windowMs / intervalMs);
  const held = Math.round((len * pct) / 100);
  return len - held >= HOLDOUT_MIN_BARS && held >= HOLDOUT_MIN_BARS ? held : null;
}

export const INTERVAL_MS: Record<BacktestInterval, number> = {
  "15m": 15 * 60_000,
  "1h": 3_600_000,
  "4h": 4 * 3_600_000,
  "1d": 86_400_000,
};

export interface BacktestRun {
  id: string;
  createdAt: number;
  config: StrategyConfig;
  symbol: string;
  market: MarketKind;
  interval: BacktestInterval;
  startMs: number;
  endMs: number;
  data: BacktestData;
  result: BacktestResult;
  /** Present on runs made with the held-aside split on (from 8 Dec 2026). */
  holdout?: Holdout | null;
}

export interface BacktestRunSummary {
  id: string;
  createdAt: number;
  kind: "dca" | "grid";
  name: string;
  symbol: string;
  market: MarketKind;
  interval: BacktestInterval;
  startMs: number;
  endMs: number;
  totalPnlPct: number;
  maxDrawdownPct: number;
  closedCycles: number;
  openAtEnd: boolean;
  coveragePct: number | null;
}

export interface BacktestProgress {
  /** The token the run was started with (echoed by Rust; "" when none). */
  runToken: string;
  done: number;
  total: number;
}

type Mock = typeof import("./backtest.mock");
const mock = <T>(run: (m: Mock) => Promise<T>) => devMock(() => import("./backtest.mock"), run);

function call<T>(cmd: string, args: Record<string, unknown> | undefined, run: (m: Mock) => Promise<T>): Promise<T> {
  return inTauri() ? invoke<T>(cmd, args) : mock(run);
}

export interface BacktestRunArgs {
  config: StrategyConfig;
  symbol: string;
  market: MarketKind;
  interval: BacktestInterval;
  startMs: number;
  endMs: number;
  /** Echoed on this run's progress events (`newBacktestRunToken`). */
  runToken: string;
  /** Last part of the window held aside, % (10..50); null = off. */
  holdoutPct?: number | null;
}

export const backtestRun = (a: BacktestRunArgs) =>
  call<BacktestRun>(
    "backtest_run",
    {
      config: a.config,
      symbol: a.symbol,
      market: a.market,
      interval: a.interval,
      startMs: a.startMs,
      endMs: a.endMs,
      runToken: a.runToken,
      holdoutPct: a.holdoutPct ?? null,
    },
    (m) => m.run(),
  );

/**
 * The backtest form's minimum budget (backtest_budget_floor): the symbol's
 * smallest order at the highest price of the window, so a budget that clears
 * it is not refused by the run (8 Dec 2026). `priceBasis` "windowHigh".
 */
export const backtestBudgetFloor = (config: StrategyConfig, symbol: string, market: MarketKind, startMs: number, endMs: number) =>
  call<BudgetFloor>("backtest_budget_floor", { config, symbol, market, startMs, endMs }, (m) => m.budgetFloor(config));

/** Multi-start: number of start dates (robust::MULTI_START_*). */
export const MULTI_START_DEFAULT = 8;
export const MULTI_START_CHOICES = [4, 8, 12, 16] as const;

/** Mirrors `robust::MultiStartSummary`. */
export interface MultiStartSummary {
  starts: number;
  ran: number;
  medianNetPct: number | null;
  worstNetPct: number | null;
  bestNetPct: number | null;
  worstDrawdownPct: number | null;
  liquidations: number;
  liquidatedStarts: number;
  losingStarts: number;
  /** Starts a stop-loss exit paused before the window ended. */
  pausedStarts?: number;
}

/** Mirrors `backtest_commands::MultiStartDto`. Not stored as a run. */
export interface MultiStartDto {
  symbol: string;
  market: MarketKind;
  interval: BacktestInterval;
  startMs: number;
  endMs: number;
  config: StrategyConfig;
  data: BacktestData;
  /** One per start date, in start order; the first covers the whole window. */
  starts: PeriodResult[];
  summary: MultiStartSummary;
  settingsHash: string;
  /** Null when the local ledger could not be written. */
  triedSettings: number | null;
}

export interface MultiStartArgs extends Omit<BacktestRunArgs, "holdoutPct"> {
  starts: number;
}

/** The same settings from `starts` evenly spaced start dates, each to the window end, on candles fetched once. */
export const backtestMultiStart = (a: MultiStartArgs) =>
  call<MultiStartDto>(
    "backtest_multi_start",
    {
      config: a.config,
      symbol: a.symbol,
      market: a.market,
      interval: a.interval,
      startMs: a.startMs,
      endMs: a.endMs,
      starts: a.starts,
      runToken: a.runToken,
    },
    (m) => m.multiStart(),
  );

/** Mirrors `robust::CrashWindow`. */
export interface CrashWindow {
  /** 1 = the largest fall. */
  rank: number;
  fallFromMs: number;
  fallToMs: number;
  /** Close-to-close change over 24 h, % (< 0). */
  fallPct: number;
  startMs: number;
  endMs: number;
}

export interface CrashReplayRow {
  window: CrashWindow;
  result: PeriodResult;
}

/** Mirrors `backtest_commands::CrashReplayDto`. */
export interface CrashReplayDto {
  symbol: string;
  market: MarketKind;
  settingsHash: string;
  historyFromMs: number;
  historyToMs: number;
  historyBars: number;
  source: string;
  coveragePct: number | null;
  windowsAsked: number;
  beforeMs: number;
  afterMs: number;
  lossLinePct: number;
  rows: CrashReplayRow[];
  lostMoreThanLine: number;
  minOrderSource: string;
  /** Budget at which every window clears the symbol minimum at its first price; null = not known. */
  minBudgetAtCrash?: number | null;
}

/** Replays `config` through the largest 24 h falls in its pair's hourly DataHub history. Informational. */
export const crashReplay = (config: StrategyConfig) => call<CrashReplayDto>("crash_replay", { config }, (m) => m.crashReplay());

/** Mirrors `suggest::GridSuggestion`: percentages are percent, not fractions. */
export interface GridSuggestion {
  price: number;
  lowerPct: number;
  upperPct: number;
  nGrids: number;
  stepPct: number;
  netPerGridPct: number;
  atrHourPct: number;
  atrDayPct: number;
  windowLow: number;
  windowHigh: number;
}

export interface BacktestBrief {
  maxDrawdownPct: number;
  totalPnlPct: number;
  gridClosingFills: number | null;
  liquidations: number;
  endState: string;
}

/** Mirrors `backtest_commands::GridSuggestDto`. */
export interface GridSuggestDto {
  suggestion: GridSuggestion;
  startMs: number;
  endMs: number;
  bars: number;
  source: string;
  coveragePct: number | null;
  /** The form's settings over the same 30 days; null when they do not validate. */
  current: BacktestBrief | null;
  suggested: BacktestBrief | null;
  suggestedError: string | null;
}

/** ATR range / grid count from 30 days of hourly DataHub candles, both configs replayed. */
export const gridSuggest = (config: StrategyConfig) => call<GridSuggestDto>("grid_suggest", { config }, (m) => m.suggest());

/** A fresh run token ([A-Za-z0-9-], what Rust keeps of it). */
export function newBacktestRunToken(): string {
  const c = globalThis.crypto;
  if (c && typeof c.randomUUID === "function") return `rt-${c.randomUUID()}`;
  return `rt-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 12)}`;
}

/** Wraps `handler` so it only sees the progress of the run with `runToken`. */
export function progressOf(runToken: string, handler: (p: BacktestProgress) => void): (p: BacktestProgress) => void {
  return (p) => {
    if (p && p.runToken === runToken) handler(p);
  };
}

export const backtestList = () => call<BacktestRunSummary[]>("backtest_list", undefined, (m) => m.list());

export const backtestGet = (id: string) => call<BacktestRun>("backtest_get", { id }, (m) => m.get(id));

export const backtestDelete = (id: string) => call<void>("backtest_delete", { id }, (m) => m.remove(id));

/** Empties the run list; resolves to the number removed. */
export const backtestDeleteAll = () => call<number>("backtest_delete_all", undefined, (m) => m.removeAll());

/**
 * Page progress (requests done / total) of the ONE run started with
 * `runToken`; events of any other run in flight are ignored.
 */
export const onBacktestProgress = (runToken: string, handler: (p: BacktestProgress) => void): Promise<Unlisten> =>
  listenEvent<BacktestProgress>("backtest:progress", progressOf(runToken, handler));

/** A backtest run id ("bt_" + 12 base32 characters). */
export function isBacktestRunId(id: string): boolean {
  return /^bt_[a-z2-7]{12}$/.test(id);
}
