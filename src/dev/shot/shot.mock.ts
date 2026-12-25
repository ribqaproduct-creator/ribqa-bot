/**
 * Dev-only sample data for the screenshot harness (ShotHarness.tsx), kept OUT
 * of the production bundle: main.tsx reaches it only behind
 * `import.meta.env.DEV`, through a dynamic import.
 *
 * Every number here is invented to make the screens readable. None of it is a
 * record of real trades: every paper position and trade is simulated
 * (`live: false`), and the harness labels each screen "Sample data" so a
 * screenshot cannot be mistaken for a track record.
 *
 * The sample desk is a 0.4.3 one: a TradingView bot, DCA and Grid bots (one of
 * them Live, with its exchange stop read back), no signal bot. The declared
 * balance is large on purpose (1,234,567.89 USDT, and a 10-digit quantity on
 * the exchange tab) so a column too narrow for real figures shows up here.
 */

import type { DeskContextValue } from "@/app/DeskProvider";
import type { MembershipController } from "@/components/Membership/useMembership";
import { ANONYMOUS } from "@/lib/ipc/membership/membership";
import type { BotDeskController } from "@/components/BotDesk/useBotDesk";
import type { VaultController } from "@/components/Vault/useVault";
import type { PnlController } from "@/components/PnlPanel/usePnl";
import type { RiskController } from "@/components/RiskSelector/useRisk";
import type { BotConfig, BotDeskStatus, OpenPosition, PositionAtStop, PositionMark } from "@/lib/ipc/bot/bot";
import type { ExchangeInfo, ExchangeOpenOrder, FuturesAccount } from "@/lib/ipc/exchange/exchange";
import { RISK_LIMITS_TABLE, type RiskState } from "@/lib/ipc/risk/risk";
import type { DailyStopReading } from "@/lib/ipc/risk/useDailyStop";
import type { PnlStats, TradeRecord } from "@/lib/ipc/trades/trades";
import type { StrategyBotView, StrategyConfig, StrategyLiveView } from "@/lib/ipc/strategy/strategy";
import type { CrashReplayDto, MultiStartDto, PeriodResult } from "@/lib/ipc/strategy/backtest";
import type { StrategyDeskController } from "@/lib/ipc/strategy/useStrategyDesk";
import { seed as seedStrategyMock } from "@/lib/ipc/strategy/strategy.mock";
import { seed as seedBacktestMock } from "@/lib/ipc/strategy/backtest.mock";
import { SAMPLE_SNAPSHOT as SAMPLE_RISKVIEW } from "@/lib/ipc/riskview/riskview.mock";

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;
const now = Date.now();
const noop = () => Promise.resolve();

/** The declared balance, the exchange wallet and the strategy risk view share it. */
export const SAMPLE_BALANCE = 1_234_567.89;

/** About screen sample: a typical Windows installation, the user folder anonymised. */
export const SAMPLE_APP_INFO = {
  version: "0.4.3",
  os: "windows",
  arch: "x86_64",
  tauri: "2.12.4",
  webview: "143.0.3650.75",
  liveBuild: true,
  // The real bundle identifier of 0.4.0 (tauri.conf.json), so the data folder is the true one.
  identifier: "com.sentinelaleph.edge",
  dataDir: "C:\\Users\\you\\AppData\\Roaming\\com.sentinelaleph.edge",
};

export const SAMPLE_MEMBERSHIP: MembershipController = {
  view: {
    authenticated: true,
    active: true,
    state: "active",
    email: "sample@example.com",
    displayName: "Sample account",
    tier: "free_beta",
    cancelAtPeriodEnd: false,
    billingStatus: "active",
    checkedAtMs: Date.now() - 4 * 60_000,
  },
  initializing: false,
  busy: false,
  error: null,
  signIn: noop,
  submitCode: () => Promise.resolve(),
  backToPassword: () => undefined,
  cancelSignIn: () => undefined,
  sessionNotice: null,
  dismissNotice: () => undefined,
  signOut: noop,
  refresh: noop,
};

export const SAMPLE_EXCHANGES: ExchangeInfo[] = [
  { id: "binance", name: "Binance", supportsFutures: true, supportsSpot: true },
];

/**
 * Retired signal-bot configs. The sample desk holds no signal bot; these stay
 * only for tests that build a desk with one (allBots1208.test.tsx).
 */
export const SAMPLE_FUTURES_CONFIG: BotConfig = {
  kind: "futures",
  exchangeId: "binance",
  maxPositions: 4,
  capital: 500,
  leverage: 5,
  direction: undefined,
  symbols: [],
  combos: [],
  engines: [],
  maxLossPct: 2,
  sizing: "risk",
  riskPerTradePct: 1,
  takeProfit: { kind: "tp2" },
  takeProfitOverrides: { SOLUSDT: { kind: "custom", pct: 12 }, ETHUSDT: { kind: "tp1" } },
};

export const SAMPLE_SPOT_CONFIG: BotConfig = {
  kind: "spot",
  exchangeId: "binance",
  maxPositions: 2,
  capital: 200,
  leverage: 1,
  symbols: ["BTCUSDT", "ETHUSDT"],
  combos: [],
  engines: [],
  sizing: "fixed",
  takeProfit: { kind: "tp1" },
  takeProfitOverrides: {},
};

/** The TradingView bot: 1,500 USDT budget over 3 positions, 3x, Paper. */
export const SAMPLE_TV_CONFIG: BotConfig = {
  kind: "tradingview",
  exchangeId: "binance",
  maxPositions: 3,
  capital: 500,
  leverage: 3,
  symbols: [],
  sizing: "fixed",
  takeProfit: { kind: "tp1" },
  takeProfitOverrides: {},
  mode: "paper",
  live: false,
  tv: {
    name: "TradingView",
    budgetUsdt: 1500,
    maxSizeUsdt: 1500,
    maxOpensPerDay: 10,
    staleS: 30,
    priceGuardPct: 0.5,
    requirePrice: true,
    passphraseHash: "set",
    passphraseLenOk: true,
  },
};

function position(p: Partial<OpenPosition> & Pick<OpenPosition, "signalId" | "symbol" | "direction" | "entry" | "tp" | "sl">): OpenPosition {
  return {
    botKind: "tradingview",
    exchangeId: "binance",
    leverage: 3,
    capital: 500,
    frAtOpen: 0.004,
    ldAtOpen: 2_400_000,
    openedAt: now - 3 * HOUR,
    timeframe: null,
    signalEntry: p.entry,
    riskR: 1,
    plan: null,
    breakevenArmed: false,
    partialFraction: 0,
    partialPrice: null,
    horizonMs: now + 41 * HOUR,
    live: false,
    qty: 0,
    entryOrderId: null,
    stopAlgoId: null,
    tpAlgoId: null,
    stopAtBreakeven: false,
    unprotected: false,
    partialQty: 0,
    sizingMode: "fixed",
    riskPct: null,
    notionalUsdt: 1500,
    effectiveLeverage: 3,
    riskCapped: false,
    tpTarget: "tp1",
    tpFallbackFrom: null,
    ...p,
  };
}

/** The TradingView bot's three paper positions, opened by its alerts. */
export const SAMPLE_POSITIONS: OpenPosition[] = [
  position({ signalId: "tv-3", symbol: "SOLUSDT", direction: "long", entry: 142.35, tp: 159.43, sl: 136.1 }),
  position({
    signalId: "tv-2",
    symbol: "LINKUSDT",
    direction: "short",
    entry: 14.82,
    tp: 13.81,
    sl: 15.37,
    openedAt: now - 70 * MIN,
    horizonMs: now + 63 * HOUR,
  }),
  position({
    signalId: "tv-1",
    symbol: "ETHUSDT",
    direction: "long",
    entry: 2461.5,
    tp: 2555.1,
    sl: 2392.0,
    openedAt: now - 25 * MIN,
    horizonMs: now + 70 * HOUR,
  }),
];

/** Sample prices for the sample positions; P&L as the engine computes it (pnl.rs): blended move × leverage − both fees. */
function sampleMark(p: OpenPosition, price: number): PositionMark {
  const move = (x: number) => ((p.direction === "short" ? p.entry - x : x - p.entry) / p.entry) * 100;
  const f = p.partialFraction ?? 0;
  const blended = f * (p.partialPrice ? move(p.partialPrice) : 0) + (1 - f) * move(price);
  const lev = p.effectiveLeverage || p.leverage;
  const pnlPct = blended * lev - 2 * 0.05 * lev;
  return { signalId: p.signalId, botKind: p.botKind, price, atMs: now - 3_000, pnlPct, pnlUsdt: (p.capital * pnlPct) / 100 };
}

/** Each sample position at its current stop (the entry once breakeven armed), same formula. */
export const SAMPLE_AT_STOP: PositionAtStop[] = SAMPLE_POSITIONS.map((p) => {
  const stop = p.breakevenArmed ? p.entry : p.sl;
  const m = sampleMark(p, stop);
  return { signalId: p.signalId, botKind: p.botKind, stop, pnlUsdt: m.pnlUsdt };
});

export const SAMPLE_MARKS: PositionMark[] = [
  sampleMark(SAMPLE_POSITIONS[0], 148.9),
  sampleMark(SAMPLE_POSITIONS[1], 15.02),
  sampleMark(SAMPLE_POSITIONS[2], 2478.2),
];

export const SAMPLE_DESK_STATUS: BotDeskStatus = {
  liveTradingEnabled: true,
  binanceIsProduction: true,
  futures: null,
  spot: null,
  pump: null,
  tradingview: SAMPLE_TV_CONFIG,
  pine: null,
  futuresRunning: false,
  spotRunning: false,
  pumpRunning: false,
  tradingviewRunning: true,
  pineRunning: false,
  liveVenues: ["binance"],
  openPositions: SAMPLE_POSITIONS,
  marks: SAMPLE_MARKS,
  atStop: SAMPLE_AT_STOP,
  recentSkips: [
    { atMs: now - 4 * MIN, symbol: "DOGEUSDT", reason: "frAgainst", detail: "+0.061%" },
    { atMs: now - 11 * MIN, symbol: "AVAXUSDT", reason: "fillCrossedLevel", detail: "0.74%" },
    { atMs: now - 19 * MIN, symbol: "ARBUSDT", reason: "botMaxPositions", detail: "3" },
    { atMs: now - 52 * MIN, symbol: "SUIUSDT", reason: "ldTooThin", detail: "7.4% of depth" },
  ],
  killSwitchTripped: false,
  btcRegime: "normal",
};

export const SAMPLE_DESK: BotDeskController = {
  status: SAMPLE_DESK_STATUS,
  loaded: true,
  busy: false,
  configure: () => Promise.resolve(null),
  start: () => Promise.resolve(null),
  stop: () => Promise.resolve(null),
  remove: () => Promise.resolve([]),
  refresh: noop,
  setLive: () => Promise.resolve(null),
  endPilot: () => Promise.resolve(null),
  closePosition: () => Promise.resolve(null),
  closeLiveAndPaper: () => Promise.resolve(null),
};

/** Balanced level on the large declared balance: 6% per position, a 3% daily stop. */
export const SAMPLE_RISK_STATE: RiskState = {
  limits: {
    level: "balanced",
    maxLeverage: 5,
    maxConcurrentPositions: 8,
    maxCapitalPct: 6,
    dailyLossLimitPct: 6,
    frThresholdPct: 0.1,
    maxDepthSharePct: 10,
  },
  balance: SAMPLE_BALANCE,
  closeOnStop: true,
  maxCapitalQuote: 74_074.07,
  dailyLossOverridePct: 3,
  effectiveDailyLossPct: 3,
  dailyLossOverrideCapped: false,
  viewThresholds: { sameDirectionPct: 80, singleCoinPct: 40, stress20Pct: 25 },
};

export const SAMPLE_RISK: RiskController = {
  state: SAMPLE_RISK_STATE,
  busy: false,
  error: null,
  retry: () => undefined,
  selectLevel: noop,
  setBalance: noop,
  setCloseOnStop: noop,
  setDailyLoss: noop,
  setViewThresholds: noop,
};

function trade(t: Partial<TradeRecord> & Pick<TradeRecord, "id" | "symbol" | "direction" | "entry" | "exit" | "pnlPct" | "exitReason">): TradeRecord {
  const pnlUsdt = +(500 * (t.pnlPct / 100)).toFixed(2);
  return {
    signalId: `tv-t${t.id}`,
    botKind: "tradingview",
    exchangeId: "binance",
    leverage: 3,
    capital: 500,
    pnlQuote: pnlUsdt,
    unleveredNetPct: null,
    frAtOpen: 0.006,
    ldAtOpen: 3_100_000,
    openedAt: now - t.id * 5 * HOUR - 3 * HOUR,
    closedAt: now - t.id * 5 * HOUR,
    live: false,
    fillEntry: null,
    fillExit: null,
    commissionUsdt: null,
    sizingMode: "fixed",
    riskPct: null,
    notionalUsdt: 1500,
    effectiveLeverage: 3,
    riskCapped: false,
    pnlUsdt,
    pnlPctOfCapital: t.pnlPct,
    vetoReasonCode: null,
    vetoReasonText: null,
    tpTarget: "tp1",
    tpFallbackFrom: null,
    ...t,
  };
}

/** The TradingView bot's recent closed trades (TP, stop, its alert's close, one closed by hand). */
export const SAMPLE_TRADES: TradeRecord[] = [
  trade({ id: 1, symbol: "BNBUSDT", direction: "long", entry: 584.2, exit: 612.9, pnlPct: 14.44, unleveredNetPct: 4.81, exitReason: "tp" }),
  trade({ id: 2, symbol: "ADAUSDT", direction: "short", entry: 0.4012, exit: 0.4159, pnlPct: -11.29, unleveredNetPct: -3.76, exitReason: "sl" }),
  trade({ id: 3, symbol: "SOLUSDT", direction: "long", entry: 138.4, exit: 140.1, pnlPct: 3.38, unleveredNetPct: 1.13, exitReason: "trigger" }),
  trade({ id: 4, symbol: "DOTUSDT", direction: "short", entry: 4.21, exit: 4.02, pnlPct: 13.24, unleveredNetPct: 4.41, exitReason: "tp" }),
  trade({ id: 5, symbol: "NEARUSDT", direction: "long", entry: 2.94, exit: 2.91, pnlPct: -3.36, unleveredNetPct: -1.12, exitReason: "manual" }),
  trade({ id: 6, symbol: "ETHUSDT", direction: "long", entry: 2398.0, exit: 2330.1, pnlPct: -8.79, unleveredNetPct: -2.93, exitReason: "sl" }),
  trade({ id: 7, symbol: "LTCUSDT", direction: "short", entry: 71.8, exit: 70.9, pnlPct: 3.46, unleveredNetPct: 1.15, exitReason: "trigger" }),
];

/** Two weeks of older sample trades for the History screen (Dashboard keeps SAMPLE_TRADES). */
const OLDER: [string, "long" | "short", number, TradeRecord["exitReason"]][] = [
  ["XRPUSDT", "long", 4.48, "tp"],
  ["AVAXUSDT", "long", -9.0, "sl"],
  ["LINKUSDT", "short", 2.92, "trigger"],
  ["DOGEUSDT", "long", -1.42, "trigger"],
  ["SUIUSDT", "long", 5.71, "tp"],
  ["ARBUSDT", "short", -9.0, "sl"],
  ["OPUSDT", "long", 1.64, "trigger"],
  ["INJUSDT", "long", -0.38, "manual"],
  ["APTUSDT", "long", 4.2, "tp"],
  ["TIAUSDT", "short", -9.0, "sl"],
  ["SEIUSDT", "long", 2.85, "trigger"],
  ["ATOMUSDT", "long", -2.55, "trigger"],
  ["FILUSDT", "short", 4.33, "tp"],
  ["NEARUSDT", "long", -9.0, "sl"],
  ["SOLUSDT", "long", 6.05, "tp"],
  ["ETCUSDT", "short", 1.4, "trigger"],
  ["BNBUSDT", "long", -9.0, "sl"],
  ["XRPUSDT", "long", 3.1, "tp"],
];

export const SAMPLE_HISTORY: TradeRecord[] = [
  ...SAMPLE_TRADES,
  ...OLDER.map(([symbol, direction, pnlPct, exitReason], i) => {
    const closedAt = now - (2 + i * 0.7) * DAY;
    const move = pnlPct / 3 / 100;
    return trade({
      id: 100 + i,
      symbol,
      direction,
      entry: 1,
      exit: direction === "long" ? 1 + move : 1 - move,
      pnlPct,
      exitReason,
      openedAt: closedAt - 6 * HOUR,
      closedAt,
    });
  }),
];

function stats(trades: TradeRecord[]): PnlStats {
  const wins = trades.filter((t) => t.exitReason === "tp").length;
  const losses = trades.filter((t) => t.exitReason === "sl").length;
  const gains = trades.filter((t) => t.pnlUsdt > 0).reduce((s, t) => s + t.pnlUsdt, 0);
  const pains = trades.filter((t) => t.pnlUsdt < 0).reduce((s, t) => s - t.pnlUsdt, 0);
  // Running drawdown over the chronological (oldest-first) sequence.
  let equity = 0;
  let peak = 0;
  let dd = 0;
  for (const t of [...trades].reverse()) {
    equity += t.pnlUsdt;
    peak = Math.max(peak, equity);
    dd = Math.max(dd, peak - equity);
  }
  return {
    totalTrades: trades.length,
    wins,
    losses,
    winRate: wins + losses > 0 ? wins / (wins + losses) : null,
    netPnlQuote: +(gains - pains).toFixed(2),
    avgPnlPct: trades.reduce((s, t) => s + t.pnlPct, 0) / trades.length,
    profitFactor: pains > 0 ? gains / pains : null,
    maxDrawdownQuote: +dd.toFixed(2),
    todayPnlQuote: trades.filter((t) => now - t.closedAt < 24 * HOUR).reduce((s, t) => s + t.pnlUsdt, 0),
  };
}

export const SAMPLE_PNL: PnlController = {
  stats: stats(SAMPLE_TRADES),
  byBot: [...new Set(SAMPLE_TRADES.map((t) => t.botKind))].sort().map((botKind) => ({
    botKind,
    stats: stats(SAMPLE_TRADES.filter((t) => t.botKind === botKind)),
  })),
  split: false,
  scope: "simulated",
  setScope: () => undefined,
  trades: SAMPLE_TRADES,
  exportedTo: null,
  exportError: null,
  exportCsv: noop,
};

/** An unlocked vault holding one trade-only Binance key. */
export const SAMPLE_VAULT: VaultController = {
  status: { state: "unlocked", credentialCount: 1, idleTimeoutMinutes: 30 },
  credentials: [
    { exchangeId: "binance", label: "Binance", permission: "tradeOnly", hasPassphrase: false, addedAt: now - 60 * DAY },
  ],
  keysLoaded: 1,
  initializing: false,
  busy: false,
  error: null,
  create: noop,
  unlock: noop,
  lock: noop,
  addKey: noop,
  removeKey: noop,
  renewKey: noop,
  renameKey: noop,
  recheckKey: noop,
  changePassword: noop,
  setIdleMinutes: noop,
  reset: noop,
};

const RESTART = { cooldownMin: 0, maxCycles: null, afterStop: true, afterLiquidation: false, priceBand: null, endAtMs: null };

/** presets.rs dca_long_classic on SOLUSDT, 900 USDT, Paper. */
const SAMPLE_DCA_CONFIG: StrategyConfig = {
  schemaVersion: 1,
  name: "DCA Long Classic SOLUSDT",
  exchangeId: "binance",
  market: "futures",
  symbol: "SOLUSDT",
  side: "long",
  budget: 900,
  leverage: 1,
  start: { type: "immediately" },
  restart: RESTART,
  maxDrawdownPct: null,
  pauseOnBtcBreak: false,
  pauseInBtcDowntrend: false,
  portfolioBreaker: false,
  params: {
    kind: "dca",
    baseOrder: null,
    safetyOrder: null,
    baseWeight: 1,
    safetyWeight: 1,
    maxSo: 8,
    soStepPct: 2.5,
    stepScale: 1.3,
    volumeScale: 1.4,
    tpPct: 2,
    trailingPct: null,
    slPct: null,
    maxDurationMin: null,
  },
  presetId: "dca_long_classic",
};

/** presets.rs dca_long_safe on ETHUSDT with a large budget (the overflow case), Paper. */
const SAMPLE_BIG_DCA_CONFIG: StrategyConfig = {
  ...SAMPLE_DCA_CONFIG,
  name: "DCA Long Wide ETHUSDT",
  symbol: "ETHUSDT",
  budget: 250_000,
  params: { ...SAMPLE_DCA_CONFIG.params, kind: "dca", maxSo: 10, soStepPct: 2.5, stepScale: 1.2, volumeScale: 1.3, tpPct: 1.5 } as StrategyConfig["params"],
  presetId: "dca_long_safe",
};

/** A custom DCA bot on real money: 8% stop loss, so the exchange holds a stop. */
const SAMPLE_LIVE_DCA_CONFIG: StrategyConfig = {
  ...SAMPLE_DCA_CONFIG,
  name: "DCA BTCUSDT #1",
  symbol: "BTCUSDT",
  budget: 1000,
  maxDrawdownPct: 25,
  portfolioBreaker: true,
  params: { ...SAMPLE_DCA_CONFIG.params, kind: "dca", maxSo: 6, soStepPct: 2, stepScale: 1.3, volumeScale: 1.4, tpPct: 1.5, slPct: 8 } as StrategyConfig["params"],
  presetId: null,
};

const SAMPLE_GRID_CONFIG: StrategyConfig = {
  ...SAMPLE_DCA_CONFIG,
  name: "Grid BTCUSDT #1",
  symbol: "BTCUSDT",
  side: "neutral",
  budget: 600,
  maxDrawdownPct: 25,
  portfolioBreaker: true,
  params: {
    kind: "grid",
    range: { type: "relative", lowerPct: 5, upperPct: 5 },
    nGrids: 16,
    spacing: "geom",
    stopOutPct: 1,
    trailingUp: false,
    trailUpLimit: null,
    takeProfitPct: null,
    maxDurationMin: null,
  },
  presetId: null,
};

type Cycle = NonNullable<StrategyBotView["openCycle"]>;
const cycle = (c: Partial<Cycle> & Pick<Cycle, "seq" | "anchorPrice" | "avgEntry" | "signedQty" | "notional" | "reserved" | "unrealizedQuote">): Cycle => ({
  openedAt: now - 9 * HOUR,
  margin: c.notional,
  cashQuote: 0,
  feesQuote: +(c.notional * 0.0002).toFixed(2),
  fundingQuote: 0.02,
  soFilled: null,
  gridClosingFills: null,
  liqPrice: null,
  maxAdversePct: -0.82,
  outOfRange: false,
  fundingUnknown: false,
  ...c,
});

function view(cfg: StrategyConfig, v: Partial<StrategyBotView> & Pick<StrategyBotView, "id">): StrategyBotView {
  return {
    kind: cfg.params.kind,
    name: cfg.name,
    exchangeId: cfg.exchangeId,
    symbol: cfg.symbol,
    side: cfg.side,
    market: cfg.market,
    leverage: cfg.leverage,
    paper: true,
    runState: "inCycle",
    acceptingNewCycles: true,
    pauseReason: null,
    budget: cfg.budget,
    realizedQuote: 0,
    realizedPct: 0,
    mtmPct: 0,
    equity: cfg.budget,
    drawdownPct: 0,
    maxDrawdownPct: 0,
    cyclesDone: 0,
    deadReason: null,
    createdAt: now - 6 * DAY,
    presetId: cfg.presetId,
    presetUnchanged: cfg.presetId !== null,
    markPrice: null,
    markTs: null,
    openCycle: null,
    lastNote: null,
    utilisationInPosition: 0,
    utilisationCommitted: 0,
    ...v,
  };
}

export const SAMPLE_STRATEGY_BOTS: StrategyBotView[] = [
  view(SAMPLE_BIG_DCA_CONFIG, {
    id: "sb_samplebigeth",
    realizedQuote: 4812.36,
    realizedPct: 1.925,
    mtmPct: 0.145,
    equity: 255_174.89,
    drawdownPct: -0.4,
    maxDrawdownPct: -6.8,
    cyclesDone: 9,
    createdAt: now - 21 * DAY,
    markPrice: 2478.2,
    markTs: now - MIN,
    openCycle: cycle({ seq: 10, anchorPrice: 2540.6, avgEntry: 2447.18, signedQty: 11.6869, notional: 28_599.27, reserved: 250_000, unrealizedQuote: 362.53, soFilled: 3, maxAdversePct: -4.1 }),
    utilisationInPosition: 0.114,
    utilisationCommitted: 1,
  }),
  view(SAMPLE_DCA_CONFIG, {
    id: "sb_sampledcabot",
    realizedQuote: 18.42,
    realizedPct: 2.047,
    mtmPct: -0.09,
    equity: 917.6,
    drawdownPct: -0.9,
    maxDrawdownPct: -3.4,
    cyclesDone: 7,
    markPrice: 148.9,
    markTs: now - MIN,
    openCycle: cycle({ seq: 8, anchorPrice: 153.4, avgEntry: 150.32, signedQty: 0.5752, notional: 86.46, reserved: 900, unrealizedQuote: -0.82, soFilled: 2 }),
    utilisationInPosition: 0.096,
    utilisationCommitted: 1,
  }),
  view(SAMPLE_LIVE_DCA_CONFIG, {
    id: "sb_samplelivebt",
    paper: false,
    realizedQuote: 6.23,
    realizedPct: 0.623,
    mtmPct: -0.13,
    equity: 1004.91,
    drawdownPct: -0.2,
    maxDrawdownPct: -1.9,
    cyclesDone: 4,
    createdAt: now - 4 * DAY,
    markPrice: 61_250,
    markTs: now - MIN,
    openCycle: cycle({ seq: 5, openedAt: now - 5 * HOUR, anchorPrice: 62_540, avgEntry: 61_912.4, signedQty: 0.002, notional: 123.82, reserved: 1000, unrealizedQuote: -1.32, soFilled: 1, maxAdversePct: -2.3 }),
    utilisationInPosition: 0.124,
    utilisationCommitted: 1,
  }),
  view(SAMPLE_GRID_CONFIG, {
    id: "sb_samplegridbt",
    realizedQuote: 9.84,
    realizedPct: 1.64,
    mtmPct: -0.15,
    equity: 608.97,
    drawdownPct: -0.3,
    maxDrawdownPct: -1.2,
    cyclesDone: 0,
    createdAt: now - 3 * DAY,
    markPrice: 61_250,
    markTs: now - MIN,
    openCycle: cycle({ seq: 1, openedAt: now - 3 * DAY, anchorPrice: 61_800, avgEntry: 61_520, signedQty: 0.00325, notional: 199.94, reserved: 600, unrealizedQuote: -0.87, gridClosingFills: 6, maxAdversePct: -1.1 }),
    utilisationInPosition: 0.333,
    utilisationCommitted: 1,
  }),
];

seedStrategyMock([
  { cfg: SAMPLE_BIG_DCA_CONFIG, view: SAMPLE_STRATEGY_BOTS[0] },
  { cfg: SAMPLE_DCA_CONFIG, view: SAMPLE_STRATEGY_BOTS[1] },
  { cfg: SAMPLE_LIVE_DCA_CONFIG, view: SAMPLE_STRATEGY_BOTS[2] },
  { cfg: SAMPLE_GRID_CONFIG, view: SAMPLE_STRATEGY_BOTS[3] },
]);

/** The Live DCA bot's real position as its mirror read it, the stop price read back from Binance. */
export const SAMPLE_LIVE_STATUS: StrategyLiveView[] = [
  {
    botId: "sb_samplelivebt",
    enabled: true,
    halted: null,
    realQty: 0.002,
    entryPrice: 61_912.4,
    unrealizedUsdt: -1.32,
    stopPrice: 56_959.4,
    stopConfirmed: true,
    stopAlgoId: 4_000_001_284_631,
    staleStops: [],
    symbol: "BTCUSDT",
    lastSyncMs: now - 40_000,
    realizedGrossUsdt: 6.85,
    feesEstUsdt: 0.62,
    feesReal: true,
    fundingUsdt: -0.14,
    cycles: [
      { seq: 4, closed: true, lastFillMs: now - 2 * HOUR, grossUsdt: 3.1, feesEstUsdt: 0.21, feesReal: true, fundingUsdt: -0.05, netUsdt: 2.84, maxNotionalUsdt: 248, fills: 4, sim: { closedAt: now - 2 * HOUR, exitReason: "tp", netUsdt: 14.6, pctBudget: 1.46 } },
      { seq: 3, closed: true, lastFillMs: now - 30 * HOUR, grossUsdt: 3.75, feesEstUsdt: 0.41, feesReal: true, fundingUsdt: -0.09, netUsdt: 3.25, maxNotionalUsdt: 247, fills: 5, sim: { closedAt: now - 30 * HOUR, exitReason: "tp", netUsdt: 16.2, pctBudget: 1.62 } },
    ],
    fills: 9,
    pilotCyclesLeft: 0,
    cycleFactor: 1,
    venue: "binance",
    armed: true,
  },
];

/**
 * The Binance account behind the Exchange tab: the Live DCA bot's BTC
 * position and one large position the user holds outside the app (a
 * 10-digit 1000SATS quantity).
 */
export const SAMPLE_EXCHANGE_ACCOUNT: FuturesAccount = {
  totalWalletBalance: SAMPLE_BALANCE,
  availableBalance: 1_010_369.77,
  totalUnrealizedPnl: 4_443.12,
  positions: [
    { symbol: "BTCUSDT", positionAmt: 0.002, entryPrice: 61_912.4, unrealizedPnl: -1.32 },
    { symbol: "1000SATSUSDT", positionAmt: 1_234_567_890, entryPrice: 0.0001779, unrealizedPnl: 4_444.44 },
  ],
};

/** Open orders on that account: the bot's stop, and two orders not placed by this app. */
export const SAMPLE_OPEN_ORDERS: ExchangeOpenOrder[] = [
  {
    id: 4_000_001_284_631,
    algo: true,
    symbol: "BTCUSDT",
    side: "SELL",
    orderType: "STOP_MARKET",
    trigger: 56_959.4,
    price: null,
    qty: null,
    closePosition: true,
    reduceOnly: true,
    clientId: "rb-sb_samplelivebt-sl-5",
    owner: { botId: "sb_samplelivebt", botName: SAMPLE_LIVE_DCA_CONFIG.name, signal: false, role: "stop" },
  },
  {
    id: 81_234_567_890,
    algo: false,
    symbol: "1000SATSUSDT",
    side: "SELL",
    orderType: "LIMIT",
    trigger: null,
    price: 0.000215,
    qty: 1_234_567_890,
    closePosition: false,
    reduceOnly: true,
    clientId: "web_8f3k2a",
    owner: null,
  },
  {
    id: 8_389_765_412,
    algo: false,
    symbol: "ETHUSDT",
    side: "BUY",
    orderType: "LIMIT",
    trigger: null,
    price: 2300,
    qty: 1.5,
    closePosition: false,
    reduceOnly: false,
    clientId: "web_2k9d1x",
    owner: null,
  },
];

/** One sample backtest run for the report shot (labelled "Sample data" by the harness). */
const SAMPLE_BT_T0 = Date.UTC(2026, 6, 1);
const SAMPLE_BT_H = 3_600_000;
const SAMPLE_BT_CONFIG: StrategyConfig = { ...SAMPLE_DCA_CONFIG, name: "DCA BTCUSDT sample", symbol: "BTCUSDT", budget: 5000 };
seedBacktestMock([
  {
    id: "sample",
    createdAt: SAMPLE_BT_T0 + 92 * 24 * SAMPLE_BT_H,
    config: SAMPLE_BT_CONFIG,
    symbol: "BTCUSDT",
    market: "futures",
    interval: "1h",
    startMs: SAMPLE_BT_T0,
    endMs: SAMPLE_BT_T0 + 90 * 24 * SAMPLE_BT_H,
    data: {
      source: "ribqa.com",
      candleCount: 2158,
      expectedCandles: 2160,
      coveragePct: 99.9,
      missingBars: 2,
      droppedCandles: 0,
      requests: 1,
      fundingIncluded: true,
      fundingMissingBars: 0,
      costModel: 2,
      minOrderSource: "symbol",
      minOrderUsdt: 100,
    },
    result: {
      budget: 5000,
      bars: 2158,
      firstBarMs: SAMPLE_BT_T0,
      lastBarMs: SAMPLE_BT_T0 + 90 * 24 * SAMPLE_BT_H - 1,
      closedCycles: 2,
      wins: 2,
      losses: 0,
      closedPnlQuote: 192.0,
      openAtEnd: { seq: 3, openedAt: SAMPLE_BT_T0 + 80 * 24 * SAMPLE_BT_H, closedAt: SAMPLE_BT_T0 + 90 * 24 * SAMPLE_BT_H - 1, exit: "end", anchorPrice: 64000, avgEntry: 62100, soFilled: 3, gridClosingFills: null, fills: 5, feesQuote: 4.5, fundingQuote: 1.8, pnlQuote: -106.5, pnlPctBudget: -2.13, maxAdversePct: -4.2, openAtEnd: true },
      openAtEndPnlQuote: -106.5,
      totalPnlQuote: 85.5,
      totalPnlPct: 1.71,
      maxDrawdownQuote: -210,
      maxDrawdownPct: -4.2,
      longestUnderwaterMs: 9 * 24 * SAMPLE_BT_H,
      deepestSo: 5,
      gridClosingFills: null,
      totalFills: 14,
      liquidations: 0,
      feesQuote: 13,
      fundingQuote: 5.4,
      exits: { tp: 2 },
      endState: "inCycle",
      deadReason: null,
      notes: {},
      utilisationInPosition: 0.41,
      utilisationCommitted: 0.97,
      equity: [0, 10, 20, 30, 40, 50, 60, 70, 80, 90].map((d, i) => ({ ts: SAMPLE_BT_T0 + d * 24 * SAMPLE_BT_H, equity: [5000, 4980, 5060, 4950, 5105, 5150, 5120, 5190, 5155, 5085.5][i] })),
      cycles: [
        { seq: 1, openedAt: SAMPLE_BT_T0, closedAt: SAMPLE_BT_T0 + 30 * 24 * SAMPLE_BT_H, exit: "tp", anchorPrice: 60000, avgEntry: 58800, soFilled: 5, gridClosingFills: null, fills: 7, feesQuote: 4.5, fundingQuote: 1.9, pnlQuote: 98.0, pnlPctBudget: 1.96, maxAdversePct: -4.2, openAtEnd: false },
        { seq: 2, openedAt: SAMPLE_BT_T0 + 30 * 24 * SAMPLE_BT_H, closedAt: SAMPLE_BT_T0 + 80 * 24 * SAMPLE_BT_H, exit: "tp", anchorPrice: 61500, avgEntry: 61000, soFilled: 2, gridClosingFills: null, fills: 4, feesQuote: 4.0, fundingQuote: 1.7, pnlQuote: 94.0, pnlPctBudget: 1.88, maxAdversePct: -2.6, openAtEnd: false },
        { seq: 3, openedAt: SAMPLE_BT_T0 + 80 * 24 * SAMPLE_BT_H, closedAt: SAMPLE_BT_T0 + 90 * 24 * SAMPLE_BT_H - 1, exit: "end", anchorPrice: 64000, avgEntry: 62100, soFilled: 3, gridClosingFills: null, fills: 5, feesQuote: 4.5, fundingQuote: 1.8, pnlQuote: -106.5, pnlPctBudget: -2.13, maxAdversePct: -4.2, openAtEnd: true },
      ],
      cyclesTruncated: false,
    },
    holdout: {
      pct: 25,
      splitMs: SAMPLE_BT_T0 + 67.5 * 24 * SAMPLE_BT_H,
      settingsHash: "sample",
      triedSettings: 6,
      tuning: { startMs: SAMPLE_BT_T0, endMs: SAMPLE_BT_T0 + 67.5 * 24 * SAMPLE_BT_H, bars: 1619, totalPnlPct: 3.12, totalPnlQuote: 156, maxDrawdownPct: -4.2, liquidations: 0, closedCycles: 2, wins: 2, losses: 0, openAtEnd: true, stopFired: false, fundingMissingBars: 0 },
      held: { startMs: SAMPLE_BT_T0 + 67.5 * 24 * SAMPLE_BT_H, endMs: SAMPLE_BT_T0 + 90 * 24 * SAMPLE_BT_H, bars: 539, totalPnlPct: -1.4, totalPnlQuote: -70, maxDrawdownPct: -3.1, liquidations: 0, closedCycles: 0, wins: 0, losses: 0, openAtEnd: true, stopFired: false, fundingMissingBars: 0 },
    },
  },
]);

/** Multi-start sample: the same settings from 8 start dates in a 180-day window, each to the window end. */
const MS_T0 = Date.UTC(2026, 5, 13);
const MS_END = MS_T0 + 180 * DAY;
const MS_NET = [4.12, 2.88, -1.95, 3.41, 1.06, -0.74, 2.2, 0.31];
const MS_DD = [-9.8, -9.8, -12.6, -7.1, -6.4, -8.9, -4.2, -2.7];
const msStart = (i: number): PeriodResult => {
  const startMs = MS_T0 + i * 22.5 * DAY;
  const bars = Math.round((MS_END - startMs) / HOUR);
  const cycles = Math.max(1, 7 - i);
  return {
    startMs,
    endMs: MS_END,
    bars,
    totalPnlPct: MS_NET[i],
    totalPnlQuote: +(MS_NET[i] * 50).toFixed(2),
    maxDrawdownPct: MS_DD[i],
    liquidations: 0,
    closedCycles: cycles,
    wins: cycles,
    losses: 0,
    openAtEnd: true,
    stopFired: false,
    fundingMissingBars: 0,
  };
};
export const SAMPLE_MULTI_START: MultiStartDto = {
  symbol: "BTCUSDT",
  market: "futures",
  interval: "1h",
  startMs: MS_T0,
  endMs: MS_END,
  config: SAMPLE_BT_CONFIG,
  data: { source: "ribqa.com", candleCount: 4318, expectedCandles: 4320, coveragePct: 99.9, missingBars: 2, droppedCandles: 0, requests: 3, fundingIncluded: true, fundingMissingBars: 0, costModel: 2, minOrderSource: "symbol", minOrderUsdt: 100 },
  starts: MS_NET.map((_, i) => msStart(i)),
  summary: {
    starts: 8,
    ran: 8,
    medianNetPct: 1.63,
    worstNetPct: -1.95,
    bestNetPct: 4.12,
    worstDrawdownPct: -12.6,
    liquidations: 0,
    liquidatedStarts: 0,
    losingStarts: 2,
  },
  settingsHash: "sample",
  triedSettings: 7,
};

/** Crash replay sample: the five largest 24 h BTC falls in the hourly history, with this bot's settings. */
const crashRow = (rank: number, fallFromMs: number, fallPct: number, net: number, dd: number, stop = false) => ({
  window: { rank, fallFromMs, fallToMs: fallFromMs + DAY, fallPct, startMs: fallFromMs - 3 * DAY, endMs: fallFromMs + 7 * DAY },
  result: {
    startMs: fallFromMs - 3 * DAY,
    endMs: fallFromMs + 7 * DAY,
    bars: 240,
    totalPnlPct: net,
    totalPnlQuote: +(net * 50).toFixed(2),
    maxDrawdownPct: dd,
    liquidations: 0,
    closedCycles: net > 0 ? 1 : 0,
    wins: net > 0 ? 1 : 0,
    losses: 0,
    openAtEnd: net <= 0,
    stopFired: stop,
    fundingMissingBars: 0,
  } satisfies PeriodResult,
});
export const SAMPLE_CRASH_REPLAY: CrashReplayDto = {
  symbol: "BTCUSDT",
  market: "futures",
  settingsHash: "sample",
  historyFromMs: Date.UTC(2019, 8, 8),
  historyToMs: now - HOUR,
  historyBars: 63_120,
  source: "ribqa.com",
  coveragePct: 99.8,
  windowsAsked: 5,
  beforeMs: 3 * DAY,
  afterMs: 7 * DAY,
  lossLinePct: 10,
  rows: [
    crashRow(1, Date.UTC(2020, 2, 12), -39.3, -14.8, -21.4, true),
    crashRow(2, Date.UTC(2021, 4, 19), -26.1, -9.6, -16.2),
    crashRow(3, Date.UTC(2022, 10, 8), -18.4, -6.1, -11.9),
    crashRow(4, Date.UTC(2025, 9, 10), -14.6, -3.2, -8.7),
    crashRow(5, Date.UTC(2022, 5, 13), -15.9, 0.8, -7.3),
  ],
  lostMoreThanLine: 1,
  minOrderSource: "symbol",
  minBudgetAtCrash: null,
};

/** The four bots inside the portfolio breaker; budgets 252,500 of a 493,827.16 cap (40%). */
const RESERVED = SAMPLE_STRATEGY_BOTS.reduce((n, b) => n + b.budget, 0);

export const SAMPLE_STRATEGY: StrategyDeskController = {
  bots: SAMPLE_STRATEGY_BOTS,
  risk: {
    portfolioDdPct: 15,
    portfolioDdDefaultPct: 15,
    budgetCapPct: 40,
    levelBudgetCapPct: 40,
    maxLeverage: 5,
    balance: SAMPLE_BALANCE,
    reservedBudget: RESERVED,
    pnlQuote: 5_207.17,
    peakPnlQuote: 5_391.1,
    tripped: false,
    dayPnlQuote: 214.06,
    breakerBots: 2,
    breakerBudget: 1600,
    botCount: 4,
  },
  notes: [],
  // Closed cycles of the sample DCA and Grid bots (realized 4,846.85 USDT), the newest today.
  pnl: {
    totals: { cycles: 20, netQuote: 4_846.85, todayCycles: 2, todayQuote: 214.06 },
    recent: [
      {
        botId: "sb_samplebigeth",
        botName: SAMPLE_BIG_DCA_CONFIG.name,
        kind: "dca",
        market: "futures",
        symbol: "ETHUSDT",
        side: "long",
        seq: 9,
        openedAt: now - 30 * HOUR,
        closedAt: now - 6 * HOUR,
        exitReason: "tp",
        pnlQuote: 211.75,
        pnlPctBudget: 0.08,
        archived: false,
      },
      {
        botId: "sb_sampledcabot",
        botName: SAMPLE_DCA_CONFIG.name,
        kind: "dca",
        market: "futures",
        symbol: "SOLUSDT",
        side: "long",
        seq: 7,
        openedAt: now - 9 * HOUR,
        closedAt: now - 2 * HOUR,
        exitReason: "tp",
        pnlQuote: 2.31,
        pnlPctBudget: 0.26,
        archived: false,
      },
    ],
  },
  loadError: null,
  busyId: null,
  refresh: noop,
  act: () => Promise.resolve(null),
  rearmBreaker: () => Promise.resolve(null),
};

/** The whole desk context the shell pages read, built from the samples above. */
/** The daily stop as the engine would judge the sample desk: simulated trades, the declared balance. */
export const SAMPLE_DAILY_STOP: DailyStopReading = (() => {
  const todayPnl = SAMPLE_PNL.stats!.todayPnlQuote;
  const limitPct = SAMPLE_RISK_STATE.effectiveDailyLossPct;
  const limit = (SAMPLE_BALANCE * limitPct) / 100;
  return { view: { scope: "simulated", todayPnl, limitPct, balance: SAMPLE_BALANCE, limit, room: Math.max(0, limit + todayPnl) }, failed: false };
})();

export const SAMPLE_DESK_CONTEXT: DeskContextValue = {
  membership: SAMPLE_MEMBERSHIP,
  vault: SAMPLE_VAULT,
  risk: SAMPLE_RISK,
  desk: SAMPLE_DESK,
  pnl: SAMPLE_PNL,
  strategy: SAMPLE_STRATEGY,
  dailyStop: SAMPLE_DAILY_STOP,
  // Sample snapshot: `sample: true`, labelled on the Risk page.
  riskView: { snapshot: SAMPLE_RISKVIEW, loading: false, error: null, refresh: noop },
  catalog: { exchanges: SAMPLE_EXCHANGES, error: null, retry: () => undefined },
  health: {
    exchanges: [{ id: "binance", name: "Binance", level: "ok", latencyMs: 41 }],
    server: { level: "ok", latencyMs: 130 },
    // BTC as numbers only (0.4.0 shows no direction words).
    btc: { trend: "neutral", strength: 0, phase: "", price: 61_250, changePct: -1.2, sparkline: [] },
    vault: "unlocked",
    membership: "active",
    generatedAt: now,
  },
  endpoints: {
    apiBase: "https://ribqa.com",
    relayUrl: "wss://ribqa.com",
    deskId: "desk-sample",
    binanceFuturesBase: "https://fapi.binance.com",
    binanceIsProduction: true,
  },
  version: "0.4.3",
  keyedExchanges: SAMPLE_EXCHANGES,
  accountExchanges: ["binance"],
  accountExchange: "binance",
};

/** ?shot=*-signed-out: the same desk with no ribqa.com account. */
export const SAMPLE_SIGNED_OUT: MembershipController = { ...SAMPLE_MEMBERSHIP, view: ANONYMOUS };
export const SAMPLE_SIGNED_OUT_CONTEXT: DeskContextValue = { ...SAMPLE_DESK_CONTEXT, membership: SAMPLE_SIGNED_OUT };

/** The level a new install starts on (risk.ts, Rust `RiskLevel::Cautious`). */
const FIRST_RISK: RiskController = {
  ...SAMPLE_RISK,
  state: { ...SAMPLE_RISK_STATE, limits: { level: "cautious", ...RISK_LIMITS_TABLE.cautious }, balance: 1000, maxCapitalQuote: 20, dailyLossOverridePct: null, effectiveDailyLossPct: 2 },
};

/** ?shot=first-launch: a new install. A vault, no key, no account, no bot, no trade. */
export const SAMPLE_FIRST_LAUNCH_CONTEXT: DeskContextValue = {
  ...SAMPLE_SIGNED_OUT_CONTEXT,
  vault: { ...SAMPLE_VAULT, status: { ...SAMPLE_VAULT.status, credentialCount: 0 }, credentials: [] },
  risk: FIRST_RISK,
  dailyStop: { view: { scope: "simulated", todayPnl: 0, limitPct: 2, balance: 1000, limit: 20, room: 20 }, failed: false },
  strategy: {
    ...SAMPLE_STRATEGY,
    risk: null,
    bots: [],
    pnl: { totals: { cycles: 0, netQuote: 0, todayCycles: 0, todayQuote: 0 }, recent: [] },
  },
  pnl: { ...SAMPLE_PNL, stats: stats([]), byBot: [], trades: [] },
  riskView: { snapshot: null, loading: false, error: null, refresh: noop },
  desk: {
    ...SAMPLE_DESK,
    status: {
      ...SAMPLE_DESK_STATUS,
      openPositions: [],
      tradingview: undefined,
      tradingviewRunning: false,
      recentSkips: [],
    },
  },
  keyedExchanges: [],
  accountExchanges: [],
  accountExchange: null,
};

/**
 * ?shot=dca-budgetcap: declared balance 5,000, cap 40% (2,000), two running
 * bots of 1,000 each, so nothing is free (the owner's TESTNET case, 8 Dec 2026).
 */
export const SAMPLE_BUDGETCAP_CONTEXT: DeskContextValue = {
  ...SAMPLE_DESK_CONTEXT,
  strategy: {
    ...SAMPLE_STRATEGY,
    risk: { ...SAMPLE_STRATEGY.risk!, balance: 5000, budgetCapPct: 40, levelBudgetCapPct: 40, reservedBudget: 2000 },
    bots: [
      { ...SAMPLE_STRATEGY_BOTS[1], id: "sb_capdcashort", name: "DCA Short Wide", side: "short", budget: 1000, acceptingNewCycles: true },
      { ...SAMPLE_STRATEGY_BOTS[3], id: "sb_capgridlong", name: "Grid Long Trailing", budget: 1000, acceptingNewCycles: true },
    ],
  },
};
