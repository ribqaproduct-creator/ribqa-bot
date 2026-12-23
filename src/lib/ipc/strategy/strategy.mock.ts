/**
 * DEV-ONLY browser preview for the strategy IPC (no Rust in `npm run dev`).
 * Reached through `devMock`, so the released bundle drops this module. The
 * preview math is a rough stand-in for the Rust preview (no liquidation
 * model, no fees) so the form is reviewable; it is not the authority and it
 * never ships. Every bot here starts empty: no sample history is invented.
 */

import type {
  ApplyStopView,
  BotTail,
  BudgetFloor,
  CloseAllReport,
  CycleRow,
  EquityRow,
  ExportPaths,
  FillRow,
  OrderRow,
  Preset,
  PresetRecheck,
  PreviewDto,
  StrategyBotView,
  StrategyConfig,
  StrategyDetail,
  StrategyKind,
  StrategyLiveView,
  StrategyPnl,
  StrategyNote,
  StrategyRiskView,
  StrategyStats,
} from "./strategy";

const REF_PRICE: Record<string, number> = { BTCUSDT: 63000, ETHUSDT: 2500, SOLUSDT: 150, BNBUSDT: 560 };
const bots = new Map<string, { cfg: StrategyConfig; view: StrategyBotView }>();
let riskState: StrategyRiskView = {
  portfolioDdPct: 15,
  portfolioDdDefaultPct: 15,
  budgetCapPct: 40,
  levelBudgetCapPct: 40,
  maxLeverage: 5,
  balance: 10000,
  reservedBudget: 0,
  pnlQuote: 0,
  peakPnlQuote: 0,
  tripped: false,
  dayPnlQuote: 0,
  breakerBots: 0,
  breakerBudget: 0,
  botCount: 0,
};

const ok = <T>(v: T) => Promise.resolve(v);
const fail = (code: string) => Promise.reject(code);

function newId(): string {
  const a = "abcdefghijklmnopqrstuvwxyz234567";
  let s = "sb_";
  for (let i = 0; i < 12; i += 1) s += a[Math.floor(Math.random() * 32)];
  return s;
}

export function defaults(kind: StrategyKind, exchangeId: string, symbol: string): Promise<StrategyConfig> {
  const common = {
    schemaVersion: 1,
    exchangeId,
    market: "futures" as const,
    symbol,
    budget: 1000,
    leverage: 1,
    start: { type: "immediately" as const },
    restart: { cooldownMin: 0, maxCycles: null, afterStop: true, afterLiquidation: false, priceBand: null, endAtMs: null },
    maxDrawdownPct: 25,
    pauseOnBtcBreak: true,
    portfolioBreaker: true,
    presetId: null,
  };
  if (kind === "dca") {
    return ok({
      ...common,
      name: "DCA",
      side: "long",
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
        stopMarginPct: 20,
      },
    });
  }
  return ok({
    ...common,
    name: "Grid",
    side: "neutral",
    params: {
      kind: "grid",
      range: { type: "relative", lowerPct: 8, upperPct: 8 },
      nGrids: 16,
      spacing: "geom",
      stopOutPct: null,
      trailingUp: false,
      trailUpLimit: null,
      takeProfitPct: null,
      maxDurationMin: null,
      stopMarginPct: 20,
    },
  });
}

function check(cfg: StrategyConfig): { code: string; field: string } | null {
  const name = cfg.name.trim();
  if (!name || name.length > 40) return { code: "nameInvalid", field: "name" };
  if (!/^[A-Z0-9]{1,16}USDT$/.test(cfg.symbol)) return { code: "symbolInvalid", field: "symbol" };
  if (!(cfg.budget > 0)) return { code: "budgetInvalid", field: "budget" };
  if (cfg.market === "spot" && cfg.side !== "long") return { code: "spotShortRefused", field: "side" };
  if (cfg.leverage > riskState.maxLeverage) return { code: "leverageAboveCeiling", field: "leverage" };
  const p = cfg.params;
  if (p.kind === "dca") {
    if (cfg.side === "neutral") return { code: "neutralDcaRefused", field: "side" };
    if (p.tpPct <= 0) return { code: "tpInvalid", field: "tpPct" };
    // dca::min_tp_pct: twice taker + slippage + maker (futures 0.18%, spot 0.44%).
    if (p.tpPct < (cfg.market === "futures" ? 0.18 : 0.44) - 1e-9) return { code: "tpBelowFees", field: "tpPct" };
    if (p.stepScale < 1 || p.stepScale > 10) return { code: "stepScaleInvalid", field: "stepScale" };
    if (p.volumeScale < 1 || p.volumeScale > 10) return { code: "volumeScaleInvalid", field: "volumeScale" };
    if (p.maxSo > 25) return { code: "maxSoAboveCap", field: "maxSo" };
  } else {
    if (p.nGrids < 2 || p.nGrids > 100) return { code: "gridLevelsInvalid", field: "nGrids" };
    if (p.trailingUp && cfg.side !== "long") return { code: "trailingUpLongOnly", field: "trailingUp" };
  }
  return null;
}

/** Rough stand-in for validate::min_budget (5 USDT smallest order). */
function minBudget(cfg: StrategyConfig): number | null {
  const lev = Math.max(1, cfg.leverage);
  const p = cfg.params;
  if (p.kind === "dca") {
    const raw = [p.baseOrder ?? p.baseWeight ?? 1];
    for (let k = 1; k <= p.maxSo; k += 1) raw.push((p.safetyOrder ?? p.safetyWeight ?? 1) * p.volumeScale ** (k - 1));
    const sum = raw.reduce((a, b) => a + b, 0);
    if (p.baseOrder !== null) return Math.min(...raw) >= 5 ? sum / lev : null;
    return Math.ceil(((5 * sum) / (Math.min(...raw) * lev)) * 100) / 100;
  }
  const price = REF_PRICE[cfg.symbol] ?? 100;
  const lower = p.range.type === "absolute" ? p.range.lower : price * (1 - p.range.lowerPct / 100);
  const upper = p.range.type === "absolute" ? p.range.upper : price * (1 + p.range.upperPct / 100);
  const n = Math.max(1, p.nGrids);
  const levels = Array.from({ length: n + 1 }, (_, i) => (p.spacing === "geom" ? lower * (upper / lower) ** (i / n) : lower + ((upper - lower) * i) / n));
  return Math.ceil(((5 * levels.slice(1).reduce((a, b) => a + b, 0)) / (lev * levels[0])) * 100) / 100;
}

/** Dev stand-in for validate::sl_estimate (taker + slippage on the exit). */
function slEstimate(cfg: StrategyConfig, notional: number, avgEntry: number | null) {
  const p = cfg.params;
  if (p.kind !== "dca" || p.slPct === null) return null;
  const s = cfg.side === "short" ? -1 : 1;
  const lossQuote = (notional * p.slPct) / 100 + notional * (0.0005 + 0.0005);
  return {
    stopPrice: avgEntry === null ? null : avgEntry * (1 - (s * p.slPct) / 100),
    avgEntry,
    lossQuote,
    lossPctOfBudget: cfg.budget > 0 ? (lossQuote / cfg.budget) * 100 : 0,
  };
}

export function validate(cfg: StrategyConfig) {
  const error = check(cfg);
  const p = cfg.params;
  const notional = p.kind === "dca" ? (p.baseOrder ?? 0) + (p.safetyOrder ?? 0) * p.maxSo : 0;
  return ok({ ok: error === null, error, minBudget: minBudget(cfg), slEstimate: slEstimate(cfg, notional, null) });
}

/** Dev stand-in for strategy_budget_floor: smallest accepted orders of two pairs (7 Dec 2026), 5 USDT elsewhere. */
const MOCK_SYMBOL_MIN: Record<string, number> = { BTCUSDT: 92.66, ETHUSDT: 21.55 };
export function budgetFloor(cfg: StrategyConfig): Promise<BudgetFloor> {
  const min = minBudget(cfg);
  const orders = cfg.params.kind === "dca" ? 1 + cfg.params.maxSo : cfg.params.nGrids;
  if (cfg.exchangeId !== "binance" || cfg.market !== "futures") {
    return ok({ minBudget: min, orders, minOrder: 5, symbolRules: "notApplicable", symbolMinOrder: null, symbolMinPrice: null, liveMinBudget: null, paperMinOrder: null, paperMinBudget: null });
  }
  const symbolMin = MOCK_SYMBOL_MIN[cfg.symbol] ?? 5;
  const live = min === null ? null : cfg.params.kind === "dca" && cfg.params.baseOrder !== null ? (symbolMin <= 5 ? min : null) : Math.ceil(((min * Math.max(5, symbolMin)) / 5) * 100) / 100;
  return ok({ minBudget: min, orders, minOrder: 5, symbolRules: "ok", symbolMinOrder: symbolMin, symbolMinPrice: REF_PRICE[cfg.symbol] ?? 100, liveMinBudget: live, paperMinOrder: Math.max(5, symbolMin), paperMinBudget: live });
}

export function preview(cfg: StrategyConfig): Promise<PreviewDto> {
  const price = REF_PRICE[cfg.symbol] ?? 100;
  const lev = Math.max(1, cfg.leverage);
  const warnings: string[] = [];
  if (cfg.leverage > 1) warnings.push("leveraged");
  if (cfg.maxDrawdownPct === null) warnings.push("noDrawdownStop");
  const error = check(cfg);
  const costs =
    cfg.market === "futures"
      ? { maker: 0.0002, taker: 0.0005, slippage: 0.0002, mmr: 0.005, funding: true }
      : { maker: 0.001, taker: 0.001, slippage: 0.0002, mmr: 0, funding: false };
  const p = cfg.params;
  // Mirrors validate::live_* : both legs at market (taker fee plus slippage).
  const liveLeg = (costs.taker + costs.slippage) * 100;
  if (p.kind === "dca") {
    if (p.slPct === null && !(p.stopMarginPct ?? 0)) warnings.push(cfg.maxDrawdownPct !== null ? "ddStopOnly" : "noStopLoss");
    const s = cfg.side === "short" ? -1 : 1;
    const devs: number[] = [0];
    let gap = p.soStepPct;
    for (let k = 1; k <= p.maxSo; k += 1) {
      devs.push(devs[k - 1] + gap);
      gap *= p.stepScale;
    }
    const raw = devs.map((_, k) => (k === 0 ? p.baseOrder ?? p.baseWeight ?? 1 : (p.safetyOrder ?? p.safetyWeight ?? 1) * p.volumeScale ** (k - 1)));
    const weightForm = p.baseOrder === null;
    const scale = weightForm ? (cfg.budget * lev) / raw.reduce((a, b) => a + b, 0) : 1;
    let cumN = 0;
    let cumQ = 0;
    const rungs = devs.map((d, k) => {
      const px = price * (1 - (s * d) / 100);
      const notional = raw[k] * scale;
      cumN += notional;
      cumQ += notional / px;
      const avg = cumN / cumQ;
      return { index: k, deviationPct: d, price: px, notional, qty: notional / px, cumNotional: cumN, cumQty: cumQ, avgEntry: avg, tpPrice: avg * (1 + (s * p.tpPct) / 100), liqPrice: null };
    });
    const worst: [number, "sl" | "ddStop"][] = [];
    if (p.slPct !== null) worst.push([(cumN * p.slPct) / 100, "sl"]);
    if (cfg.maxDrawdownPct !== null) worst.push([(cfg.maxDrawdownPct / 100) * cfg.budget, "ddStop"]);
    worst.sort((a, b) => a[0] - b[0]);
    return ok({
      kind: "dca",
      referencePrice: price,
      requiredCapital: cumN / lev,
      minBudget: minBudget(cfg),
      costs,
      dca: {
        rungs,
        lastSoPrice: p.maxSo > 0 ? rungs[rungs.length - 1].price : null,
        maxCoveragePct: devs[devs.length - 1],
        liqPrice: null,
        liqDistancePct: null,
        totalNotional: cumN,
        worstLossQuote: worst[0]?.[0] ?? null,
        worstLossBasis: worst[0]?.[1] ?? "none",
        suggestedSlPct: Math.min(90, Math.round(devs[devs.length - 1] + 5)),
        // Mirrors dca::min_tp_pct / round_trip_cost_pct.
        minTpPct: 2 * (costs.taker + costs.slippage + costs.maker) * 100,
        tpNetPct: p.tpPct - (costs.taker + costs.slippage + costs.maker) * 100,
        slEstimate: slEstimate(cfg, cumN, rungs[rungs.length - 1].avgEntry),
        tpNetLivePct: p.tpPct - 2 * liveLeg,
        liveMinTpPct: 4 * liveLeg,
      },
      grid: null,
      warnings,
      error,
      liveCostError: p.tpPct < 4 * liveLeg ? `liveTpBelowTakerFees|${p.tpPct.toFixed(2)}|${(4 * liveLeg).toFixed(2)}` : null,
    });
  }
  if (p.stopOutPct === null && !(p.stopMarginPct ?? 0)) warnings.push(cfg.maxDrawdownPct !== null ? "ddStopOnly" : "noStopOut");
  const lower = p.range.type === "absolute" ? p.range.lower : price * (1 - p.range.lowerPct / 100);
  const upper = p.range.type === "absolute" ? p.range.upper : price * (1 + p.range.upperPct / 100);
  const n = Math.max(1, p.nGrids);
  const levels = Array.from({ length: n + 1 }, (_, i) =>
    p.spacing === "geom" ? lower * (upper / lower) ** (i / n) : lower + ((upper - lower) * i) / n,
  );
  const q = (cfg.budget * lev) / levels.reduce((a, b) => a + b, 0);
  const rows = levels.map((l, i) => ({ index: i, price: l, side: (l < price ? "buy" : l > price ? "sell" : "none") as "buy" | "sell" | "none", qty: q, notional: q * l }));
  const buys = rows.filter((r) => r.side === "buy").length;
  const sells = rows.filter((r) => r.side === "sell").length;
  const step = (levels[1] / levels[0] - 1) * 100;
  const stepTop = (levels[n] / levels[n - 1] - 1) * 100;
  const initialBaseQty = cfg.side === "long" ? q * sells : cfg.side === "short" ? q * buys : 0;
  return ok({
    kind: "grid",
    referencePrice: price,
    requiredCapital: cfg.budget,
    minBudget: minBudget(cfg),
    costs,
    dca: null,
    grid: {
      lower,
      upper,
      levels: rows,
      qtyPerLevel: q,
      profitPerGridMinPct: Math.min(step, stepTop) - 0.04,
      profitPerGridMaxPct: Math.max(step, stepTop) - 0.04,
      minNetPerGridPct: (2 * costs.maker + costs.slippage) * 100,
      buyOrders: buys,
      sellOrders: sells,
      initialBaseQty,
      initialQuote: initialBaseQty * price,
      stopLower: p.stopOutPct !== null ? lower * (1 - p.stopOutPct / 100) : null,
      stopUpper: p.stopOutPct !== null && !p.trailingUp ? upper * (1 + p.stopOutPct / 100) : null,
      liqPriceBottom: null,
      liqPriceTop: null,
      profitPerGridLiveMinPct: Math.min(step, stepTop) - 2 * liveLeg,
      profitPerGridLiveMaxPct: Math.max(step, stepTop) - 2 * liveLeg,
      liveMinNetPerGridPct: 2 * liveLeg,
    },
    warnings,
    error,
    liveCostError:
      Math.min(step, stepTop) - 2 * liveLeg < 2 * liveLeg
        ? `liveGridStepBelowTakerFees|${(Math.min(step, stepTop) - 2 * liveLeg).toFixed(3)}|${(2 * liveLeg).toFixed(2)}`
        : null,
  });
}

/** Dev stand-in for presets::is_current_template. */
function isTemplateForm(cfg: StrategyConfig): boolean {
  const p = TEMPLATES.find((x) => x.id === cfg.presetId);
  return !!p && JSON.stringify([p.config.params, p.config.side, p.config.leverage]) === JSON.stringify([cfg.params, cfg.side, cfg.leverage]);
}

function makeView(id: string, cfg: StrategyConfig): StrategyBotView {
  return {
    id,
    kind: cfg.params.kind,
    name: cfg.name.trim(),
    exchangeId: cfg.exchangeId,
    symbol: cfg.symbol,
    side: cfg.side,
    market: cfg.market,
    leverage: cfg.leverage,
    paper: true,
    runState: "stopped",
    acceptingNewCycles: false,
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
    createdAt: Date.now(),
    presetId: cfg.presetId,
    presetUnchanged: isTemplateForm(cfg),
    markPrice: null,
    markTs: null,
    openCycle: null,
    lastNote: null,
    utilisationInPosition: 0,
    utilisationCommitted: 0,
  };
}

function reserved(): number {
  return [...bots.values()].filter((b) => b.view.acceptingNewCycles).reduce((s, b) => s + b.cfg.budget, 0);
}

/** Screenshot harness only: registers sample bots (labelled "Sample data" there). */
export function seed(entries: { cfg: StrategyConfig; view: StrategyBotView }[]) {
  for (const e of entries) bots.set(e.view.id, e);
}

let sampleLive: StrategyLiveView[] = [];

/** Dev screenshot harness only: the labelled sample Live bots' real positions. Empty otherwise. */
export function setSampleLiveStatus(rows: StrategyLiveView[]): void {
  sampleLive = rows;
}

export const liveStatus = () => ok(structuredClone(sampleLive));

export const list = () => ok([...bots.values()].map((b) => b.view));

export function detail(id: string): Promise<StrategyDetail> {
  const b = bots.get(id);
  return b ? ok({ view: b.view, config: b.cfg, openOrders: [] }) : fail("botUnknown");
}

export function create(cfg: StrategyConfig): Promise<StrategyBotView> {
  const e = check(cfg);
  if (e) return fail(`${e.code}|${e.field}`);
  if (cfg.budget > (riskState.balance * riskState.budgetCapPct) / 100) return fail("budgetCapReached|budget");
  const id = newId();
  const view = makeView(id, cfg);
  bots.set(id, { cfg, view });
  return ok(view);
}

export function update(id: string, cfg: StrategyConfig): Promise<StrategyBotView> {
  const b = bots.get(id);
  if (!b) return fail("botUnknown");
  const e = check(cfg);
  if (e) return fail(`${e.code}|${e.field}`);
  const view = { ...makeView(id, cfg), runState: b.view.runState, acceptingNewCycles: b.view.acceptingNewCycles, createdAt: b.view.createdAt };
  bots.set(id, { cfg, view });
  return ok(view);
}

/** "Use this stop" (Rust `strategy_apply_stop`): rule L at 20% of margin. */
export function applyStop(id: string): Promise<ApplyStopView> {
  const b = bots.get(id);
  if (!b) return fail("botUnknown");
  const p = b.cfg.params;
  const on = (v: number | null | undefined) => v != null && v > 0;
  if (on(p.stopMarginPct) || (p.kind === "dca" ? on(p.slPct) : on(p.stopOutPct))) return fail("stopAlreadySet");
  b.cfg = { ...b.cfg, params: { ...p, stopMarginPct: 20 } } as StrategyConfig;
  const lev = Math.max(1, b.cfg.leverage);
  const side = b.cfg.side === "short" ? -1 : 1;
  const dist = 20 / lev;
  const avg = b.view.openCycle?.avgEntry ?? null;
  return ok({
    appliedToOpen: b.view.openCycle !== null,
    price: avg !== null ? avg * (1 - (side * dist) / 100) : null,
    avgEntry: avg,
    side,
    distancePct: dist,
    marginLossPct: 20,
    marginPct: 20,
    leverage: lev,
    cappedByLiquidation: false,
  });
}

function setRun(id: string, on: boolean): Promise<StrategyBotView> {
  const b = bots.get(id);
  if (!b) return fail("botUnknown");
  if (on && reserved() + b.cfg.budget > (riskState.balance * riskState.budgetCapPct) / 100) return fail("budgetCapReached");
  // Start (Resume) clears a stop-loss pause, as Rust `driver::arm` does.
  b.view = { ...b.view, runState: on ? "armed" : "stopped", acceptingNewCycles: on, stopPause: on ? null : b.view.stopPause };
  return ok(b.view);
}

export const start = (id: string) => setRun(id, true);
export const stop = (id: string) => setRun(id, false);
export const close = (id: string) => setRun(id, false);
export const closeAll = (): Promise<CloseAllReport> => ok({ closed: 0, unpriced: 0 });

export function archive(id: string): Promise<void> {
  const b = bots.get(id);
  if (!b) return fail("botUnknown");
  if (b.view.acceptingNewCycles) return fail("stopFirst");
  bots.delete(id);
  return ok(undefined);
}

export const cycles = (_id: string): Promise<CycleRow[]> => ok([]);
/** Bots start empty here: no deal, no tail. */
export const tails = (): Promise<BotTail[]> => ok([]);
export const pnl = (): Promise<StrategyPnl> =>
  ok({ totals: { cycles: 0, netQuote: 0, todayCycles: 0, todayQuote: 0 }, recent: [] });
export const orders = (_id: string): Promise<OrderRow[]> => ok([]);
export const fills = (_id: string): Promise<FillRow[]> => ok([]);
export const equity = (_id: string): Promise<EquityRow[]> => ok([]);

export function stats(id?: string): Promise<StrategyStats> {
  return ok({
    bots: id ? 1 : bots.size,
    cycles: 0,
    winRate: null,
    meanCycleReturnPct: null,
    medianCycleReturnPct: null,
    returnPerDayOfCapitalPct: null,
    totalPnlQuote: 0,
    totalPnlPct: 0,
    maxDrawdownPct: 0,
    exits: {},
    feesPctOfBudget: 0,
    fundingPctOfBudget: 0,
    safetyOrdersFilledMean: null,
    gridClosingFillsPerCycle: null,
    utilisationInPosition: 0,
    utilisationCommitted: 0,
  });
}

export const exportCsv = (): Promise<ExportPaths> =>
  ok({ cyclesPath: "strategy-cycles-export.csv", fillsPath: "strategy-fills-export.csv" });

export function risk(): Promise<StrategyRiskView> {
  const covered = [...bots.values()].filter((b) => b.cfg.portfolioBreaker);
  return ok({
    ...riskState,
    reservedBudget: reserved(),
    breakerBots: covered.length,
    breakerBudget: covered.reduce((s, b) => s + b.cfg.budget, 0),
    botCount: bots.size,
  });
}

export function riskSet(args: { portfolioDdPct?: number; budgetCapPct?: number; rearm?: boolean }): Promise<StrategyRiskView> {
  riskState = {
    ...riskState,
    portfolioDdPct: args.portfolioDdPct ?? riskState.portfolioDdPct,
    budgetCapPct: args.budgetCapPct ?? riskState.budgetCapPct,
    tripped: args.rearm ? false : riskState.tripped,
  };
  return risk();
}

export const notes = (): Promise<StrategyNote[]> => ok([]);

/**
 * Every template 0.4.0 ships, with the figures of presets.rs `all()` (the Rust
 * copy is the source; keep both in step). Passed ones first, then the
 * website's order, like Rust.
 */
type DcaP = Extract<Preset["config"]["params"], { kind: "dca" }>;
type GridP = Extract<Preset["config"]["params"], { kind: "grid" }>;
type Sp = [number, number, number, number, number];
const EXCLUDE = ["USDCUSDT", "BTCDOMUSDT", "FDUSDUSDT", "TUSDUSDT", "BUSDUSDT", "USDPUSDT", "DEFIUSDT"];
const dcaP = (maxSo: number, soStepPct: number, stepScale: number, volumeScale: number, tpPct: number, slPct: number | null = null): DcaP => ({
  kind: "dca",
  baseOrder: null,
  safetyOrder: null,
  baseWeight: 1,
  safetyWeight: 1,
  maxSo,
  soStepPct,
  stepScale,
  volumeScale,
  tpPct,
  trailingPct: null,
  slPct,
  maxDurationMin: null,
});
const gridP = (lowerPct: number, upperPct: number, nGrids: number, stopOutPct: number, trailingUp: boolean, maxDurationMin: number): GridP => ({
  kind: "grid",
  range: { type: "relative", lowerPct, upperPct },
  nGrids,
  spacing: "geom",
  stopOutPct,
  trailingUp,
  trailUpLimit: null,
  takeProfitPct: null,
  maxDurationMin,
});
/** [mean, ci low, ci high, months positive, months] for train, valid, test. */
const splits = (train: Sp, valid: Sp, test: Sp, perDay: [number, number, number] | null = null): Preset["history"]["splits"] =>
  (["train", "valid", "test"] as const).map((split, i) => {
    const [m, lo, hi, pos, months] = [train, valid, test][i];
    return { split, meanPerBotMonthPct: m, ci95LowPct: lo, ci95HighPct: hi, monthsPositive: pos, months, oneBotReturnPerDayPct: perDay ? perDay[i] : null };
  });
const octoberRecheck = (partialMonthMeanPct: number) => ({
  runOn: "2026-10-09",
  testWindowEnd: "2026-09-27",
  partialMonth: "2026-10",
  partialMonthDays: 8.5,
  partialMonthMeanPct,
  nextRead: "2026-11-01",
});
interface Tmpl {
  id: string;
  name: string;
  side: StrategyConfig["side"];
  params: Preset["config"]["params"];
  verdict: Preset["verdict"];
  failReasons?: string[];
  situation: string;
  note?: string | null;
  universe?: [string, number, number];
  monthEnd?: Preset["history"]["monthEnd"];
  /** First-test figures; absent for a template outside the first test. */
  test?: {
    splits: Preset["history"]["splits"];
    bots: number;
    sharePositive: number;
    worstDd: number;
    signP: number;
    bonferroni: number;
    maxDealDays: number;
    openAtEnd: number;
    liquidations: number;
    stopped: number;
    recheck?: PresetRecheck | null;
    taker010?: number | null;
    oneBotWorstDd?: number | null;
    oneBotMedianDd?: number | null;
  };
}

function template(t: Tmpl): Preset {
  const [rule, rankFrom, topN] = t.universe ?? ["topUsdtPerpsByQuoteVolume", 1, 5];
  const x = t.test;
  return {
    id: t.id,
    verdict: t.verdict,
    failReasons: t.failReasons ?? [],
    situation: t.situation,
    note: t.note ?? null,
    config: {
      schemaVersion: 1,
      name: t.name,
      exchangeId: "binance",
      market: "futures",
      symbol: "",
      side: t.side,
      budget: 1000,
      leverage: 1,
      start: { type: "immediately" },
      restart: { cooldownMin: 0, maxCycles: null, afterStop: true, afterLiquidation: false, priceBand: null, endAtMs: null },
      maxDrawdownPct: null,
      pauseOnBtcBreak: false,
      pauseInBtcDowntrend: false,
      portfolioBreaker: false,
      params: t.params,
      presetId: t.id,
    },
    capitalModel: t.monthEnd ? "botPerSymbolMonthEnd" : "botPerSymbolMonth",
    universe: { rule, rankFrom, topN, volumeWindowDays: 90, reselect: "monthly", exclude: EXCLUDE },
    history: {
      label: "historicalSimulation",
      simulator: "botsim",
      barInterval: "1h",
      makerFeePct: 0.02,
      takerFeePct: 0.05,
      slippagePct: 0.02,
      fillRule: "conservativeIntrabar",
      splits: x?.splits ?? [],
      testBots: x?.bots ?? null,
      testShareBotsPositive: x?.sharePositive ?? null,
      testWorstBotDrawdownPct: x?.worstDd ?? null,
      testMeanAtTaker010Pct: x?.taker010 ?? null,
      testSignTestP: x?.signP ?? null,
      bonferroniBar: x?.bonferroni ?? null,
      oneBotWorstDrawdownPct: x?.oneBotWorstDd ?? null,
      oneBotMedianDrawdownPct: x?.oneBotMedianDd ?? null,
      maxDealDays: x?.maxDealDays ?? null,
      openDealsAtDataEnd: x?.openAtEnd ?? null,
      liquidations: x?.liquidations ?? 0,
      stoppedDeals: x?.stopped ?? 0,
      recheck: x?.recheck ?? null,
      monthEnd: t.monthEnd ?? null,
    },
    minBudget: null,
    wideUniverse: null,
    // the mock does not run Rust's stop rule: no plan, but the results are labelled
    stopPlan: null,
    historyStopRule: "previous",
    replacedBy: t.id === "dca_long_stop" ? "dca_long_classic" : null,
  };
}

const FAILED_RANGE = ["negativeSplit", "ciIncludesZero", "monthsNotAllPositive"];
const FAILED_LIQ = [...FAILED_RANGE, "liquidations"];

/** presets.rs, function by function (T01 to T12, then Steady). */
const TEMPLATES: Preset[] = [
  template({
    id: "dca_long_classic", name: "DCA Long Classic", side: "long", params: dcaP(8, 2.5, 1.3, 1.4, 2), verdict: "presetReady", situation: "bullMajors",
    test: {
      splits: splits([2.93, 2.34, 3.44, 7, 7], [1.86, 0.82, 2.96, 7, 7], [1.9, 1.38, 2.44, 8, 8], [0.054, 0.022, 0.038]),
      bots: 40, sharePositive: 1, worstDd: -20.7, taker010: 1.95, signP: 0.0039, bonferroni: 0.00625, oneBotWorstDd: -46.8, oneBotMedianDd: -16.6,
      maxDealDays: 329, openAtEnd: 5, liquidations: 0, stopped: 0, recheck: octoberRecheck(-0.44),
    },
  }),
  template({
    id: "dca_long_safe", name: "DCA Long Wide", side: "long", params: dcaP(10, 2.5, 1.2, 1.3, 1.5), verdict: "presetReady", situation: "uncertainMajors",
    test: {
      splits: splits([2.19, 1.74, 2.57, 7, 7], [1.69, 1.24, 2.17, 7, 7], [1.45, 1.08, 1.84, 8, 8]),
      bots: 40, sharePositive: 1, worstDd: -15.8, signP: 0.0039, bonferroni: 0.00417, maxDealDays: 330, openAtEnd: 3, liquidations: 0, stopped: 0, recheck: octoberRecheck(-0.14),
    },
  }),
  template({
    id: "dca_long_quick", name: "DCA Long Quick", side: "long", params: dcaP(5, 1.5, 1.2, 1.5, 1), verdict: "failed", failReasons: ["negativeSplit"], situation: "quickMajors",
    test: {
      splits: splits([-0.24, -5.93, 5.32, 4, 7], [-6.84, -21.01, 3.16, 3, 7], [5.63, 4.28, 7.01, 8, 8]),
      bots: 40, sharePositive: 0.975, worstDd: -38.2, signP: 0.0039, bonferroni: 0.00417, maxDealDays: 654, openAtEnd: 17, liquidations: 0, stopped: 0,
    },
  }),
  template({
    id: "dca_long_btc", name: "DCA Long BTC", side: "long", params: dcaP(6, 2, 1.3, 1.4, 1.5), verdict: "failed", failReasons: ["negativeSplit"], situation: "btcOnly", universe: ["btcOnly", 1, 1],
    test: {
      splits: splits([3.04, 2.26, 3.86, 7, 7], [-0.58, -4.99, 1.89, 6, 7], [1.94, 1.33, 2.55, 8, 8]),
      bots: 8, sharePositive: 1, worstDd: -16, signP: 0.0039, bonferroni: 0.00417, maxDealDays: 339, openAtEnd: 2, liquidations: 0, stopped: 0,
    },
  }),
  template({
    id: "dca_long_alts", name: "DCA Long Alts", side: "long", params: dcaP(8, 3, 1.3, 1.4, 3), verdict: "failed", failReasons: FAILED_RANGE, situation: "volatileAlts", universe: ["topUsdtPerpsByQuoteVolume", 6, 15],
    test: {
      splits: splits([1.28, -5.61, 5.18, 6, 7], [0.16, -3.87, 3.4, 5, 7], [-2.89, -6.38, 0.47, 2, 8]),
      bots: 80, sharePositive: 0.887, worstDd: -97.2, signP: 0.9648, bonferroni: 0.00417, maxDealDays: 663, openAtEnd: 26, liquidations: 0, stopped: 0,
    },
  }),
  template({
    id: "dca_long_stop", name: "DCA Long Stop", side: "long", params: dcaP(6, 2.5, 1.3, 1.4, 2, 25), verdict: "failed", failReasons: ["negativeSplit", "monthsNotAllPositive"], situation: "limitedLoss",
    test: {
      splits: splits([2.82, 0.27, 5.27, 6, 7], [-2.87, -10.18, 3.31, 4, 7], [2.06, 0.12, 3.7, 6, 8]),
      bots: 40, sharePositive: 0.925, worstDd: -26.9, signP: 0.1445, bonferroni: 0.00417, maxDealDays: 106, openAtEnd: 4, liquidations: 0, stopped: 16,
    },
  }),
  template({
    id: "dca_short_classic", name: "DCA Short Classic", side: "short", params: dcaP(6, 2.5, 1.3, 1.4, 2), verdict: "failed", failReasons: FAILED_LIQ, situation: "bearMajors",
    test: {
      splits: splits([1.7, -6.58, 8.8, 5, 7], [4.75, 4.07, 5.48, 7, 7], [-8.61, -20.47, 0.87, 3, 8]),
      bots: 40, sharePositive: 0.675, worstDd: -100.4, signP: 0.8555, bonferroni: 0.00417, maxDealDays: 226, openAtEnd: 11, liquidations: 4, stopped: 0,
    },
  }),
  template({
    id: "dca_short_safe", name: "DCA Short Wide", side: "short", params: dcaP(8, 3.5, 1.4, 1.3, 1.5), verdict: "failed", failReasons: FAILED_LIQ, situation: "bearMajorsSafe",
    test: {
      splits: splits([3.07, 2.33, 3.69, 7, 7], [2.06, 1.73, 2.46, 7, 7], [-6.72, -15.03, -0.14, 3, 8]),
      bots: 40, sharePositive: 0.625, worstDd: -100, signP: 0.8555, bonferroni: 0.00417, maxDealDays: 220, openAtEnd: 13, liquidations: 2, stopped: 0,
    },
  }),
  template({
    id: "grid_neutral", name: "Grid Neutral", side: "neutral", params: gridP(10, 10, 20, 5, false, 20160), verdict: "failed", failReasons: FAILED_RANGE, situation: "rangeWide",
    test: {
      splits: splits([-3, -5.7, -0.48, 2, 7], [-2.62, -5.56, 0.21, 2, 7], [-2.43, -5.92, 0.85, 4, 8]),
      bots: 40, sharePositive: 0.475, worstDd: -34.1, signP: 0.6367, bonferroni: 0.00417, maxDealDays: 14, openAtEnd: 3, liquidations: 0, stopped: 264,
    },
  }),
  template({
    id: "grid_neutral_tight", name: "Grid Neutral Tight", side: "neutral", params: gridP(5, 5, 20, 3, false, 10080), verdict: "failed", failReasons: FAILED_RANGE, situation: "rangeTight",
    test: {
      splits: splits([-12.13, -16.41, -7.99, 0, 7], [-8.68, -10.65, -6.83, 0, 7], [-6.26, -10.32, -2.72, 0, 8]),
      bots: 40, sharePositive: 0.325, worstDd: -50.2, signP: 1, bonferroni: 0.00417, maxDealDays: 7, openAtEnd: 0, liquidations: 0, stopped: 891,
    },
  }),
  template({
    id: "grid_long_trail", name: "Grid Long Trailing", side: "long", params: gridP(15, 10, 15, 5, true, 43200), verdict: "failed", failReasons: FAILED_RANGE, situation: "slowUptrend",
    test: {
      splits: splits([-5.38, -13.09, 0.11, 3, 7], [-5.01, -12.32, 2.09, 2, 7], [1.22, -6.64, 8.17, 5, 8]),
      bots: 40, sharePositive: 0.6, worstDd: -40.1, signP: 0.3633, bonferroni: 0.00417, maxDealDays: 30, openAtEnd: 4, liquidations: 0, stopped: 98,
    },
  }),
  template({
    id: "grid_short", name: "Grid Short", side: "short", params: gridP(10, 10, 20, 5, false, 20160), verdict: "failed", failReasons: FAILED_RANGE, situation: "slowDowntrend",
    test: {
      splits: splits([-1.26, -5.04, 3.3, 2, 7], [-0.33, -7.25, 6.06, 4, 7], [-5.05, -11.38, 0.09, 2, 8]),
      bots: 40, sharePositive: 0.375, worstDd: -48.4, signP: 0.9648, bonferroni: 0.00417, maxDealDays: 14, openAtEnd: 3, liquidations: 0, stopped: 264,
    },
  }),
  // The 13th (presets.rs dca_long_steady): outside the first test, its
  // figures are the 23-month month-end run's.
  template({
    id: "dca_long_steady", name: "DCA Long Steady", side: "long", params: dcaP(8, 2, 1.3, 1.6, 1.5), verdict: "underReview", situation: "risingMajors", note: "dca_long_steady",
    monthEnd: {
      runOn: "2026-11-26",
      firstMonth: "2024-12",
      lastMonth: "2026-10",
      months: 23,
      monthsPositive: 20,
      botMonths: 115,
      meanPerBotMonthPct: 0.64,
      worstMonth: "2026-01",
      worstMonthPct: -2.88,
      worstBotDrawdownPct: -14.9,
      liquidatedBots: 0,
      liquidatedBotsIfLeftOpen: 0,
      referenceId: "dca_long_classic",
      referenceMeanPct: 0.53,
      monthsAheadOfReference: 11,
    },
  }),
];

export function presets(): Promise<Preset[]> {
  const list = [...TEMPLATES]
    // Rust: a stable sort, the passed ones first.
    .sort((a, b) => Number(a.verdict !== "presetReady") - Number(b.verdict !== "presetReady"))
    .map((p) => ({
      ...p,
      minBudget: minBudget(p.config),
      // Same figures as presets.rs wide_universe.
      wideUniverse: p.id === "dca_long_classic" ? { topN: 30, trainMeanPct: -0.44, validMeanPct: -0.79, testMeanPct: 0.62, worstBotDrawdownPct: -97.7 } : null,
    }));
  return ok(list);
}
