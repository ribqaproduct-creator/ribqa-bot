/**
 * Strategy-bot IPC bridge (mirrors src-tauri/src/bot/strategy). The strategy
 * config carries no real-money intent and these commands reach no exchange
 * order endpoint; a bot's Paper / Live mode and its arm live in
 * bot/strategy_live.rs (`strategySetLive`, `strategyCreateLive`,
 * `strategyArmLive` below), each behind the typed LIVE.
 *
 * Rust is the authority for defaults, bounds and validation. The UI renders
 * the codes it returns (`strategy.errors.*`, `strategy.warnings.*`,
 * `strategy.notes.*`) and never re-implements a bound.
 *
 * Outside Tauri, `npm run dev` gets an in-memory preview through `devMock`;
 * the released bundle contains neither the mock nor its sample values.
 */

import { devMock, inTauri, invoke } from "../bridge";
import type { LiveTerms } from "../bot/bot";

export type StrategyKind = "dca" | "grid";
export type StrategySide = "long" | "short" | "neutral";
export type MarketKind = "futures" | "spot";
export type Spacing = "arith" | "geom";
export type CrossDir = "up" | "down";

export interface RestartPolicy {
  cooldownMin: number;
  maxCycles: number | null;
  /** Not read since 13 Dec 2026: every stop-loss exit pauses the bot. */
  afterStop: boolean;
  afterLiquidation: boolean;
  /** [min, max] of the start bar's open; null = no band. */
  priceBand: [number, number] | null;
  endAtMs: number | null;
}

export type StartCondition =
  | { type: "immediately" }
  | { type: "priceCross"; price: number; direction: CrossDir };

export interface DcaParams {
  baseOrder: number | null;
  safetyOrder: number | null;
  baseWeight: number | null;
  safetyWeight: number | null;
  maxSo: number;
  soStepPct: number;
  stepScale: number;
  volumeScale: number;
  tpPct: number;
  trailingPct: number | null;
  slPct: number | null;
  maxDurationMin: number | null;
  /** Rule L: the most the stop may lose, % of margin; the stop sits L / leverage from the average entry. A manual slPct wins. */
  stopMarginPct?: number | null;
}

export type GridRange =
  | { type: "absolute"; lower: number; upper: number }
  | { type: "relative"; lowerPct: number; upperPct: number };

export interface GridParams {
  range: GridRange;
  /** Intervals (levels = nGrids + 1). */
  nGrids: number;
  spacing: Spacing;
  stopOutPct: number | null;
  trailingUp: boolean;
  trailUpLimit: number | null;
  takeProfitPct: number | null;
  maxDurationMin: number | null;
  /** Rule L, measured from the average entry of the open inventory. */
  stopMarginPct?: number | null;
}

export type StrategyParams = ({ kind: "dca" } & DcaParams) | ({ kind: "grid" } & GridParams);

export interface StrategyConfig {
  schemaVersion: number;
  name: string;
  exchangeId: string;
  market: MarketKind;
  symbol: string;
  side: StrategySide;
  budget: number;
  leverage: number;
  start: StartCondition;
  restart: RestartPolicy;
  maxDrawdownPct: number | null;
  pauseOnBtcBreak: boolean;
  /** Holds new cycles unless BTC's slow trend is up (offered on long grids). Absent = off. */
  pauseInBtcDowntrend?: boolean;
  /** Inside the strategy portfolio breaker (counted, closed and held by it). */
  portfolioBreaker: boolean;
  params: StrategyParams;
  presetId: string | null;
}

export type RunState = "stopped" | "armed" | "inCycle" | "paused" | "dead";

export type ExitReason =
  | "tp"
  | "trail"
  | "sl"
  | "liq"
  | "stop"
  | "gridTp"
  | "timeout"
  | "ddstop"
  | "portfolioDd"
  | "dailyStop"
  | "remoteKill"
  | "manual"
  /** Held by a vault reset; the user closed it in the app's record only, nothing was sent. */
  | "keyResetBookClose"
  | "end"
  /** Losses shrank orders below 1% of budget or the 5 USDT exchange minimum. */
  | "sizeDown";

export interface StrategyNote {
  atMs: number;
  botId: string;
  symbol: string;
  /** i18n key under `strategy.notes.*`. */
  key: string;
  detail: string | null;
}

export interface OpenCycleView {
  seq: number;
  openedAt: number;
  anchorPrice: number;
  avgEntry: number | null;
  signedQty: number;
  notional: number;
  margin: number;
  reserved: number;
  cashQuote: number;
  unrealizedQuote: number;
  feesQuote: number;
  fundingQuote: number;
  soFilled: number | null;
  gridClosingFills: number | null;
  liqPrice: number | null;
  maxAdversePct: number;
  outOfRange: boolean;
  fundingUnknown: boolean;
}

/**
 * The open cycle's result now, after what it already paid and booked (entry
 * fees, funding, a grid's closed steps): the figure `mtmPct` is a percent of.
 * `unrealizedQuote` alone is only the price move of what is still held.
 */
export const openCycleNet = (c: Pick<OpenCycleView, "cashQuote" | "unrealizedQuote">): number => c.cashQuote + c.unrealizedQuote;

export interface StrategyBotView {
  id: string;
  kind: StrategyKind;
  name: string;
  exchangeId: string;
  symbol: string;
  side: StrategySide;
  market: MarketKind;
  leverage: number;
  /** Always true in v1. */
  paper: boolean;
  runState: RunState;
  /** Start pressed and not paused: the bot may open NEW cycles. */
  acceptingNewCycles: boolean;
  /** Gate holding new cycles now (`strategy.notes.*` key), null when none. */
  heldBy?: string | null;
  /** Armed with no cycle: what the bot waits for and when it next checks (Rust driver::waiting). */
  waiting?: { reason: "nextBar" | "priceCross" | "cooldown"; atMs: number; price: number | null; direction: "up" | "down" | null } | null;
  /** "priceStale" | "outOfRange" (i18n under strategy.notes.*). */
  pauseReason: string | null;
  budget: number;
  realizedQuote: number;
  realizedPct: number;
  /** Floating P&L of the open cycle, % of budget. */
  mtmPct: number;
  equity: number;
  /** Current drawdown from the equity peak, % of budget (<= 0). */
  drawdownPct: number;
  /** Worst drawdown seen, % of budget (<= 0). */
  maxDrawdownPct: number;
  cyclesDone: number;
  deadReason: ExitReason | null;
  /** The stop-loss exit that paused the bot (runState "stopped"); null otherwise. Start clears it. */
  stopPause?: StopPause | null;
  createdAt: number;
  presetId: string | null;
  /** The bot is `presetId` in today's unchanged form: the template's test figures describe it. */
  presetUnchanged?: boolean;
  markPrice: number | null;
  markTs: number | null;
  openCycle: OpenCycleView | null;
  lastNote: StrategyNote | null;
  utilisationInPosition: number;
  utilisationCommitted: number;
}

export type OrderRole =
  | { role: "base" }
  | { role: "safety"; index: number }
  | { role: "takeProfit" }
  | { role: "stopLoss" }
  | { role: "gridBuy"; index: number }
  | { role: "gridSell"; index: number }
  | { role: "close" };

export type OrderState =
  | "planned"
  | "submitted"
  | "open"
  | "partiallyFilled"
  | "filled"
  | "canceled"
  | "rejected"
  | "expired";

export interface SimOrder {
  clientId: string;
  role: OrderRole;
  side: "buy" | "sell";
  kind: "limit" | "market" | "stopMarket";
  price: number;
  qty: number;
  activeFromLeg: number;
  state: OrderState;
}

export interface StrategyDetail {
  view: StrategyBotView;
  config: StrategyConfig;
  openOrders: SimOrder[];
}

export interface StrategyErrorDto {
  code: string;
  field: string | null;
  /** A figure the message names (Rust `StrategyError::detail`). */
  detail?: string;
}

export interface LadderRung {
  index: number;
  deviationPct: number;
  price: number;
  notional: number;
  qty: number;
  cumNotional: number;
  cumQty: number;
  avgEntry: number;
  tpPrice: number;
  liqPrice: number | null;
}

/**
 * What the DCA stop loss costs on the fully filled ladder (Rust
 * `validate::sl_estimate`): every safety order bought, all of it closed at
 * the stop, exit fee and slippage included. `stopPrice` / `avgEntry` are
 * null when no price is known.
 */
export interface SlEstimate {
  stopPrice: number | null;
  avgEntry: number | null;
  lossQuote: number;
  lossPctOfBudget: number;
}

export interface DcaPreview {
  rungs: LadderRung[];
  lastSoPrice: number | null;
  maxCoveragePct: number;
  liqPrice: number | null;
  liqDistancePct: number | null;
  totalNotional: number;
  /** Loss of the full ladder at whichever exit comes first. */
  worstLossQuote: number | null;
  worstLossBasis: "sl" | "ddStop" | "liq" | "none";
  /** The stop loss proposed when it is switched on; null = none fits. */
  suggestedSlPct: number | null;
  /** Smallest take profit validation accepts (twice the round-trip cost), %. */
  minTpPct: number;
  /** Take profit after one round trip of fees and slippage, %. */
  tpNetPct: number;
  /** Take profit after one round trip at live costs (both legs at market: taker fee plus slippage), %. */
  tpNetLivePct: number;
  /** Smallest take profit the Live switch accepts, %. */
  liveMinTpPct: number;
  /** The stop loss's price and cost; null without a stop loss. */
  slEstimate: SlEstimate | null;
}

export interface GridLevelRow {
  index: number;
  price: number;
  side: "buy" | "sell" | "none";
  qty: number;
  notional: number;
}

export interface GridPreview {
  lower: number;
  upper: number;
  levels: GridLevelRow[];
  qtyPerLevel: number;
  profitPerGridMinPct: number;
  profitPerGridMaxPct: number;
  /** Smallest net per grid validation accepts, percent (2 x maker + slippage). */
  minNetPerGridPct: number;
  buyOrders: number;
  sellOrders: number;
  initialBaseQty: number;
  initialQuote: number;
  stopLower: number | null;
  stopUpper: number | null;
  liqPriceBottom: number | null;
  liqPriceTop: number | null;
  /** Profit per grid with both legs at market (the Live mirror), %. */
  profitPerGridLiveMinPct: number;
  profitPerGridLiveMaxPct: number;
  /** Smallest net per grid the Live switch accepts, %. */
  liveMinNetPerGridPct: number;
}

/** Fractions (0.0005 = 0.05%) the paper simulation charges. */
export interface CostModel {
  maker: number;
  taker: number;
  slippage: number;
  mmr: number;
  funding: boolean;
}

export interface PreviewDto {
  kind: StrategyKind;
  referencePrice: number;
  requiredCapital: number;
  /** Smallest budget at which every order clears the 5 USDT minimum; null = the budget cannot fix it. */
  minBudget: number | null;
  costs: CostModel;
  dca: DcaPreview | null;
  grid: GridPreview | null;
  /** i18n codes under `strategy.warnings.*`. */
  warnings: string[];
  error: StrategyErrorDto | null;
  /** The Live switch's cost refusal with its numbers ("liveTpBelowTakerFees|0.20|0.28"); null = passes. */
  liveCostError: string | null;
  /** Where the stop sits and the orders it leaves (Rust stop_rule::plan); null = no stop. */
  stopPlan?: StopPlan | null;
}

/** Rust `stop_rule::StopDistance`. */
export interface StopDistance {
  /** % from the average entry (below for a long, above for a short). */
  distancePct: number;
  /** Loss on margin at the stop, fees excluded, %. */
  marginLossPct: number;
  /** Rule L: the 0.8 x liquidation cap set the distance. Manual: the stop lies past that line. */
  cappedByLiquidation: boolean;
}

/** Rust `stop_rule::StopPlan`. */
export interface StopPlan {
  source: "leverage" | "manual";
  /** L, % of margin (rule L only). */
  marginPct: number | null;
  leverage: number;
  stop: StopDistance;
  /** DCA safety orders, or grid levels on the stop's side, in the settings and after the rule. */
  ordersBefore: number;
  ordersAfter: number;
  /** A neutral grid's short side (the fields above are its long side). */
  shortSide?: { stop: StopDistance; ordersBefore: number; ordersAfter: number };
}

export interface CycleRow {
  botId: string;
  seq: number;
  openedAt: number;
  closedAt: number | null;
  exitReason: string | null;
  anchorPrice: number;
  sizeFactor: number;
  avgEntry: number | null;
  maxNotional: number | null;
  soFilled: number | null;
  gridClosingFills: number | null;
  realizedQuote: number;
  feesQuote: number;
  fundingQuote: number;
  pnlPctBudget: number | null;
  maxAdversePct: number | null;
  fundingUnknown: boolean;
}

export interface OrderRow {
  seq: number;
  order: SimOrder;
  updatedAt: number;
}

/** Net result of closed paper DCA / Grid cycles, deleted bots included (strategy_pnl). */
export interface StrategyPnlTotals {
  cycles: number;
  /** Net: realized minus fees and funding, USDT. */
  netQuote: number;
  /** Cycles closed since the UTC day start. */
  todayCycles: number;
  todayQuote: number;
}

/** One closed cycle with its bot's name (History, alerts). */
export interface ClosedCycleRow {
  botId: string;
  botName: string;
  kind: StrategyKind;
  market: MarketKind;
  symbol: string;
  side: StrategySide;
  seq: number;
  openedAt: number;
  closedAt: number;
  exitReason: ExitReason | null;
  /** Net: realized minus fees and funding, USDT. */
  pnlQuote: number;
  pnlPctBudget: number | null;
  /** The bot was deleted; its history stays. */
  archived: boolean;
}

export interface StrategyPnl {
  totals: StrategyPnlTotals;
  /** Newest first. */
  recent: ClosedCycleRow[];
}

export interface FillRow {
  seq: number;
  clientId: string;
  ts: number;
  price: number;
  qty: number;
  liquidity: string;
  feeQuote: number;
  realizedQuote: number;
  kind: string;
}

export interface EquityRow {
  ts: number;
  equity: number;
  margin: number;
  reserved: number;
}

export interface StrategyStats {
  bots: number;
  cycles: number;
  winRate: number | null;
  meanCycleReturnPct: number | null;
  medianCycleReturnPct: number | null;
  returnPerDayOfCapitalPct: number | null;
  totalPnlQuote: number;
  totalPnlPct: number;
  maxDrawdownPct: number;
  exits: Record<string, number>;
  feesPctOfBudget: number;
  fundingPctOfBudget: number;
  safetyOrdersFilledMean: number | null;
  gridClosingFillsPerCycle: number | null;
  utilisationInPosition: number;
  utilisationCommitted: number;
}

export interface StrategyRiskView {
  portfolioDdPct: number;
  portfolioDdDefaultPct: number;
  budgetCapPct: number;
  levelBudgetCapPct: number;
  maxLeverage: number;
  balance: number;
  reservedBudget: number;
  pnlQuote: number;
  peakPnlQuote: number;
  tripped: boolean;
  dayPnlQuote: number;
  /** Bots inside the portfolio breaker, of `botCount`, and their budgets. */
  breakerBots: number;
  breakerBudget: number;
  botCount: number;
}

export interface CloseAllReport {
  closed: number;
  unpriced: number;
}

export interface ExportPaths {
  cyclesPath: string;
  fillsPath: string;
}

export interface SplitResult {
  split: "train" | "valid" | "test";
  meanPerBotMonthPct: number;
  ci95LowPct: number;
  ci95HighPct: number;
  monthsPositive: number;
  months: number;
  /** Measured for dca_long_classic only. */
  oneBotReturnPerDayPct: number | null;
}

export interface HistoricalSimulation {
  label: "historicalSimulation";
  simulator: string;
  barInterval: string;
  makerFeePct: number;
  takerFeePct: number;
  slippagePct: number;
  fillRule: string;
  /** First-test splits; empty for a template outside the first test. */
  splits: SplitResult[];
  /** First-test figures: null for a template outside the first test. */
  testBots: number | null;
  testShareBotsPositive: number | null;
  testWorstBotDrawdownPct: number | null;
  testMeanAtTaker010Pct: number | null;
  testSignTestP: number | null;
  bonferroniBar: number | null;
  oneBotWorstDrawdownPct: number | null;
  oneBotMedianDrawdownPct: number | null;
  maxDealDays: number | null;
  openDealsAtDataEnd: number | null;
  liquidations: number;
  stoppedDeals: number;
  /** A later re-run that did not confirm every check (Rust presets::Recheck). */
  recheck: PresetRecheck | null;
  /** A whole-month run with open deals valued at each month end (Rust presets::MonthEndStudy). */
  monthEnd: MonthEndStudy | null;
}

export interface MonthEndStudy {
  runOn: string;
  /** "YYYY-MM". */
  firstMonth: string;
  lastMonth: string;
  months: number;
  monthsPositive: number;
  botMonths: number;
  meanPerBotMonthPct: number;
  worstMonth: string;
  worstMonthPct: number;
  worstBotDrawdownPct: number;
  liquidatedBots: number;
  liquidatedBotsIfLeftOpen: number;
  referenceId: string;
  referenceMeanPct: number;
  monthsAheadOfReference: number;
}

export interface PresetRecheck {
  runOn: string;
  testWindowEnd: string;
  partialMonth: string;
  partialMonthDays: number;
  partialMonthMeanPct: number;
  nextRead: string;
}

export interface PresetUniverse {
  rule: string;
  /** First rank taken (1 = the most traded pair). */
  rankFrom: number;
  topN: number;
  volumeWindowDays: number;
  reselect: string;
  exclude: string[];
}

/** "underReview": outside the first test, evidence in history.monthEnd. */
export type PresetVerdict = "presetReady" | "failed" | "underReview";

export interface Preset {
  id: string;
  verdict: PresetVerdict;
  /** Checks a failed template did not pass (strategy.preset.reason.*). */
  failReasons: string[];
  /** The market it is meant for (strategy.preset.situation.*). */
  situation: string;
  /** One line shown wherever the template is described (strategy.preset.note.*), or null. */
  note: string | null;
  config: StrategyConfig;
  capitalModel: string;
  universe: PresetUniverse;
  history: HistoricalSimulation;
  /** Smallest budget at which every order clears the exchange minimum (Rust validate::min_budget, price-free). */
  minBudget: number | null;
  /** The same settings on a wider pair list, where measured (Rust presets::wide_universe). */
  wideUniverse: WideUniverse | null;
  /** The template's stop at its own leverage (Rust stop_rule::plan). */
  stopPlan?: StopPlan | null;
  /** The stop rule `history` was produced with; "previous" = each template's old stop, before rule L. */
  historyStopRule?: "previous" | "ruleL";
  /** The template to use instead for a new bot; null / absent = this one is offered. */
  replacedBy?: string | null;
}

/** Mean return per bot-month, %, on the top-N pairs; worst bot's max drawdown over all splits, %. */
export interface WideUniverse {
  topN: number;
  trainMeanPct: number;
  validMeanPct: number;
  testMeanPct: number;
  worstBotDrawdownPct: number;
}

type Mock = typeof import("./strategy.mock");
const mock = <T>(run: (m: Mock) => Promise<T>) => devMock(() => import("./strategy.mock"), run);

function call<T>(cmd: string, args: Record<string, unknown> | undefined, run: (m: Mock) => Promise<T>): Promise<T> {
  return inTauri() ? invoke<T>(cmd, args) : mock(run);
}

export const strategyList = () => call<StrategyBotView[]>("strategy_list", undefined, (m) => m.list());

export const strategyDetail = (id: string) =>
  call<StrategyDetail>("strategy_detail", { id }, (m) => m.detail(id));

export const strategyDefault = (kind: StrategyKind, exchangeId: string, symbol: string) =>
  call<StrategyConfig>("strategy_default", { kind, exchangeId, symbol }, (m) => m.defaults(kind, exchangeId, symbol));

/** `lastPrice` null = Rust reads the live price itself. */
/** `botId`: the bot being edited, so it never counts as another bot on its own symbol. */
export const strategyPreview = (config: StrategyConfig, lastPrice: number | null = null, botId: string | null = null) =>
  call<PreviewDto>("strategy_preview", { config, lastPrice, botId }, (m) => m.preview(config));

export interface ValidationReport {
  ok: boolean;
  error: StrategyErrorDto | null;
  /** As PreviewDto.minBudget (price-free). */
  minBudget: number | null;
  /** As DcaPreview.slEstimate, price-free (stopPrice / avgEntry null). */
  slEstimate: SlEstimate | null;
}

/** Bounds check without a price (used when the preview has no price). */
export const strategyValidate = (config: StrategyConfig) =>
  call<ValidationReport>("strategy_validate", { config }, (m) => m.validate(config));

/**
 * What the budget field shows under itself (Rust strategy_budget_floor).
 * `minBudget` is the save floor (every order at least `minOrder`);
 * `liveMinBudget` the floor the Live switch checks on a Binance futures bot,
 * from the symbol's smallest accepted order (`symbolMinOrder`: lot step,
 * minQty and MIN_NOTIONAL, at `symbolMinPrice`). `symbolRules`:
 * "ok" read, "unavailable" the exchange did not answer, "notApplicable" no
 * Live path (spot or another exchange).
 */
export interface BudgetFloor {
  minBudget: number | null;
  orders: number;
  minOrder: number;
  symbolRules: "ok" | "unavailable" | "notApplicable";
  symbolMinOrder: number | null;
  /** The price `symbolMinOrder` was computed at. */
  symbolMinPrice: number | null;
  liveMinBudget: number | null;
  /** The symbol's own smallest order with no margin: what paper and backtest apply (null: rules not read, 5 USDT fallback). */
  paperMinOrder: number | null;
  /** Smallest budget that clears `paperMinOrder`. */
  paperMinBudget: number | null;
  /**
   * The price the symbol minimum was read at: "now" (the bot form) or
   * "windowHigh" (the backtest form: the highest price in the window).
   */
  priceBasis?: "now" | "windowHigh";
}

export const strategyBudgetFloor = (config: StrategyConfig) =>
  call<BudgetFloor>("strategy_budget_floor", { config }, (m) => m.budgetFloor(config));

export const strategyCreate = (config: StrategyConfig) =>
  call<StrategyBotView>("strategy_create", { config }, (m) => m.create(config));

export const strategyUpdate = (id: string, config: StrategyConfig) =>
  call<StrategyBotView>("strategy_update", { id, config }, (m) => m.update(id, config));

/** What "Use this stop" did (Rust `commands::ApplyStopView`). */
export interface ApplyStopView {
  /** The open cycle got the stop now; false: from the next cycle. */
  appliedToOpen: boolean;
  price: number | null;
  avgEntry: number | null;
  /** +1 long, -1 short. */
  side: number;
  distancePct: number;
  marginLossPct: number;
  marginPct: number;
  leverage: number;
  cappedByLiquidation: boolean;
}

/**
 * "Use this stop": adds rule L to a bot without a stop-loss, also with a
 * cycle open and on real money (the one exception to those edit locks).
 * Refusals: "stopPricePast|<price>", "stopAlreadySet", "priceUnavailable".
 */
export const strategyApplyStop = (id: string) => call<ApplyStopView>("strategy_apply_stop", { id }, (m) => m.applyStop(id));

/** Resume: arms the bot for new cycles. */
export const strategyStart = (id: string) => call<StrategyBotView>("strategy_start", { id }, (m) => m.start(id));

/** Pause: no new cycles; an open cycle keeps being managed. */
export const strategyStop = (id: string) => call<StrategyBotView>("strategy_stop", { id }, (m) => m.stop(id));

/** Closes the open paper cycle at market and stops the bot. */
export const strategyClose = (id: string) =>
  call<StrategyBotView>("strategy_close", { id, mode: "market" }, (m) => m.close(id));

export const strategyCloseAll = (reason?: string) =>
  call<CloseAllReport>("strategy_close_all", { reason: reason ?? null }, (m) => m.closeAll());

/** Delete = archive: hidden from the desk, history kept. */
export const strategyArchive = (id: string) => call<void>("strategy_archive", { id }, (m) => m.archive(id));

export const strategyCycles = (id: string, limit?: number) =>
  call<CycleRow[]>("strategy_cycles", { id, limit: limit ?? null }, (m) => m.cycles(id));

/** One bot's loss tail and its total at live costs (Rust strategy_tails). */
export interface BotTail {
  botId: string;
  /** Worst bar-close MTM of any deal, open one included, % of budget (<= 0). */
  worstAdversePct: number;
  liquidations: number;
  openSince: number | null;
  /** Longest deal, the open one counted up to now, ms. */
  longestCycleMs: number;
  /** What the maker fills would have cost more at market (taker fee plus slippage). */
  liveCostGapQuote: number;
  /** Total P&L (closed + open) with every fill at live costs. */
  totalAtLiveCostsQuote: number;
}

export const strategyTails = () => call<BotTail[]>("strategy_tails", undefined, (m) => m.tails());

export const strategyOrders = (id: string) => call<OrderRow[]>("strategy_orders", { id }, (m) => m.orders(id));

export const strategyFills = (id: string, limit?: number) =>
  call<FillRow[]>("strategy_fills", { id, limit: limit ?? null }, (m) => m.fills(id));

export const strategyEquity = (id: string, fromMs?: number) =>
  call<EquityRow[]>("strategy_equity", { id, fromMs: fromMs ?? null }, (m) => m.equity(id));

export const strategyStats = (scope: "bot" | "all", id?: string) =>
  call<StrategyStats>("strategy_stats", { scope, id: id ?? null }, (m) => m.stats(id));

export const strategyPnl = (limit?: number) =>
  call<StrategyPnl>("strategy_pnl", limit === undefined ? undefined : { limit }, (m) => m.pnl());

export const strategyExportCsv = () => call<ExportPaths>("strategy_export_csv", undefined, (m) => m.exportCsv());

export const strategyRiskGet = () => call<StrategyRiskView>("strategy_risk_get", undefined, (m) => m.risk());

export const strategyRiskSet = (args: { portfolioDdPct?: number; budgetCapPct?: number; rearm?: boolean }) =>
  call<StrategyRiskView>(
    "strategy_risk_set",
    { portfolioDdPct: args.portfolioDdPct ?? null, budgetCapPct: args.budgetCapPct ?? null, rearm: args.rearm ?? null },
    (m) => m.riskSet(args),
  );

export const strategyNotes = () => call<StrategyNote[]>("strategy_notes", undefined, (m) => m.notes());

export const strategyPresets = () => call<Preset[]>("strategy_presets", undefined, (m) => m.presets());

/** A strategy-bot id ("sb_" + 12 base32 characters). */
export function isStrategyBotId(id: string): boolean {
  return /^sb_[a-z2-7]{12}$/.test(id);
}

/** "code|field" (or "code") from a rejected command. */
export function parseStrategyError(raw: string): StrategyErrorDto {
  const [code, field] = raw.split("|");
  return { code: code.trim(), field: field?.trim() || null };
}

/** True while Pause applies (the bot may open new cycles). */
export function isActive(v: Pick<StrategyBotView, "acceptingNewCycles" | "runState">): boolean {
  return v.acceptingNewCycles && v.runState !== "dead";
}

/** Real-money state of one DCA / Grid bot (bot/strategy_live.rs). */
/** Target real position notional (USDT) of a pilot cycle (strategy_live.rs PILOT_STRATEGY_USDT). */
export const PILOT_STRATEGY_USDT = 100;

export interface StrategyLiveView {
  botId: string;
  enabled: boolean;
  /** i18n key under strategy.notes when the mirror stopped acting. */
  halted: string | null;
  realQty: number;
  entryPrice: number;
  unrealizedUsdt: number;
  /** The exchange stop's trigger: the exchange's own figure when `stopConfirmed`, else the price sent. */
  stopPrice: number | null;
  /** `stopPrice` came from the exchange (its answer or the minute read-back). */
  stopConfirmed?: boolean;
  /** The exchange stop's algo id (the Exchange tab's order list shows it). */
  stopAlgoId?: number | null;
  /** Replaced stops whose cancel has not confirmed yet: still on the exchange. */
  staleStops?: number[];
  /** The symbol the mirror trades. */
  symbol?: string | null;
  /** The bot's name, kind and side, a deleted bot's too. */
  label?: { name: string; kind: StrategyKind; side: StrategySide } | null;
  lastSyncMs: number;
  /** Closed cycles' cash flow from real fills, before fees. */
  realizedGrossUsdt: number;
  /** Commission over every real fill: Binance's own for settled cycles, the 0.05% taker estimate for the rest. */
  feesEstUsdt: number;
  /** No part of `feesEstUsdt` is an estimate. */
  feesReal?: boolean;
  /** Funding received (+) or paid (-) over the settled cycles. */
  fundingUsdt?: number;
  fills: number;
  /** Each mirrored cycle's real result, newest first (strategy_live.rs real_cycles; absent before 0.4.0). */
  cycles?: RealCycle[];
  /** Pilot cycles left (0 = full size), the next cycle included when none is mirrored now. */
  pilotCyclesLeft: number;
  /** The mirrored cycle's real / simulated size; null until an open cycle is sized (never read as 100%). */
  cycleFactor: number | null;
  /** Exchange the real orders go to. */
  venue: string;
  /** A Live bot armed this session (it may start new cycles). False after every restart until LIVE is typed. */
  armed?: boolean;
}

/** One mirrored cycle's real fills, summed (strategy_live.rs RealCycle). */
export interface RealCycle {
  /** The simulated cycle it mirrored. */
  seq: number;
  /** The fills net to zero: the real position of this cycle is closed. */
  closed: boolean;
  /** Last real fill (ms): the close once `closed`. */
  lastFillMs: number;
  /** Cash flow before fees, USDT: the result once `closed`. */
  grossUsdt: number;
  /** Binance's own commission when `feesReal`, else the 0.05% taker estimate. */
  feesEstUsdt: number;
  feesReal?: boolean;
  /** Settled, but part of the commission was charged in this asset (BNB): that part is an estimate. */
  feeAsset?: string | null;
  /** Funding received (+) or paid (-); null until the cycle is settled. */
  fundingUsdt?: number | null;
  /** grossUsdt - feesEstUsdt + fundingUsdt. */
  netUsdt: number;
  maxNotionalUsdt: number;
  fills: number;
  /** The simulated cycle's close (the decision book, full size); null while it is open. */
  sim: { closedAt: number; exitReason: ExitReason | null; netUsdt: number; pctBudget: number | null } | null;
}

/** The word typed to switch a DCA / Grid bot to real money. */
export const STRATEGY_LIVE_WORD = "LIVE";

/** The money the typed LIVE would put at risk for `config` on `venue`. */
export const strategyLiveTerms = (config: StrategyConfig, venue?: string) =>
  call<LiveTerms>("strategy_live_terms", { config, venue: venue ?? null }, async () => ({
    venue: venue ?? "binance",
    marginAtRiskUsdt: Math.round(config.budget * 100) / 100,
    maxNotionalUsdt: Math.round(config.budget * Math.max(1, config.leverage) * 100) / 100,
    leverage: Math.max(1, config.leverage),
    positions: 1,
    pilotCount: 3,
    pilotNotionalUsdt: 100,
  }));

/**
 * A NEW bot in Live mode: every go-live check runs before it is saved; it is
 * saved stopped, Live and armed. Rejects with a code and saves nothing.
 */
export const strategyCreateLive = (config: StrategyConfig, confirmation: string, atRiskUsdt: number, venue?: string) =>
  call<StrategyBotView>("strategy_create_live", { config, confirmation, venue: venue ?? null, atRiskUsdt }, async () => {
    throw "liveNeedsTradeKey";
  });

/** The per-session arm of a Live DCA / Grid bot (after a restart or "Stop all live"). */
export const strategyArmLive = (id: string, confirmation: string, atRiskUsdt: number) =>
  call<StrategyLiveView[]>("strategy_arm_live", { id, confirmation, atRiskUsdt }, async () => {
    throw "liveNeedsTradeKey";
  });

export const strategyLiveStatus = () =>
  call<StrategyLiveView[]>("strategy_live_status", undefined, (m) => m.liveStatus());

/** "Go live" on a Paper bot, or back to Paper once flat. `venue`: the exchange real orders go to. */
export const strategySetLive = (id: string, enabled: boolean, confirmation: string, venue?: string, atRiskUsdt?: number) =>
  call<StrategyLiveView[]>(
    "strategy_set_live",
    { id, enabled, confirmation, venue: venue ?? null, atRiskUsdt: atRiskUsdt ?? null },
    async () => {
      throw "liveNeedsTradeKey";
    },
  );

/** One real fill against the simulated fills it mirrored (strategy_live_report). */
export interface StrategyDiffRow {
  seq: number;
  ts: number;
  kind: string;
  side: "buy" | "sell";
  realQty: number;
  realPrice: number;
  /** null: the exchange made the fill (its own stop) or nothing matched. */
  simPrice: number | null;
  /** Positive = worse than the simulation. */
  slippageBps: number | null;
  slippageUsdt: number | null;
  delayS: number | null;
}

export interface StrategyDiffReport {
  rows: StrategyDiffRow[];
  summary: {
    matched: number;
    unmatched: number;
    avgSlippageBps: number | null;
    slippageUsdt: number;
    avgDelayS: number | null;
    feesEstUsdt: number;
  };
}

export const strategyLiveReport = (id: string) =>
  call<StrategyDiffReport>("strategy_live_report", { id }, async () => ({
    rows: [],
    summary: { matched: 0, unmatched: 0, avgSlippageBps: null, slippageUsdt: 0, avgDelayS: null, feesEstUsdt: 0 },
  }));

/** Ends the pilot: full size from the next cycle. */
export const strategyEndPilot = (id: string) => call<StrategyLiveView[]>("strategy_end_pilot", { id }, async () => []);

/** Mirrors Rust `model::StopPause` (owner decision 13 Dec 2026). */
export interface StopPause {
  atMs: number;
  /** "sl" (DCA stop loss) or "stop" (grid stop). */
  exit: ExitReason;
  seq: number;
  price: number | null;
  /** The cycle's net P&L after fees, USDT; null while a Live close waits for a price. */
  pnlQuote: number | null;
}
