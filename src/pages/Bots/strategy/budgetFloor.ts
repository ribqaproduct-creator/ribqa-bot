import type { TFunction } from "i18next";
import { formatNumber, formatPrice } from "@/lib/format";
import type { BudgetFloor, StrategyBotView, StrategyConfig, StrategyRiskView } from "@/lib/ipc/strategy/strategy";

/**
 * The minimum budget the DCA / Grid form shows under the Budget field, as
 * Rust serves it (strategy_budget_floor). Nothing here computes a bound:
 * "loading" and "failed" say so instead of showing a number.
 */
export type FloorState = { status: "loading" } | { status: "failed" } | { status: "ready"; floor: BudgetFloor };

const amount = (v: number, locale: string) => formatNumber(v, locale, { maximumFractionDigits: 2 });

/**
 * The save floor (Rust refuses a smaller budget), or null while unknown.
 * Paper applies the symbol's own minimum order when its rules were read
 * (8 Dec 2026), so the higher of the two counts.
 */
export function saveMinimum(s: FloorState): number | null {
  if (s.status !== "ready") return null;
  const f = s.floor;
  if (f.minBudget === null) return null;
  return f.paperMinBudget !== null ? Math.max(f.minBudget, f.paperMinBudget) : f.minBudget;
}

/** The smallest order paper and backtest apply: the symbol's own, else the 5 USDT fallback. */
export function paperOrder(f: BudgetFloor): number {
  return f.paperMinOrder !== null ? Math.max(f.minOrder, f.paperMinOrder) : f.minOrder;
}

/**
 * "Minimum 176.98 USDT · orders: 8, smallest 5 USDT". The smallest order is
 * the symbol's own minimum when its Binance rules were read, else 5 USDT,
 * labelled a fallback for a Binance futures pair. The Live line adds the
 * Live margin on top.
 * `rulesSymbol`: the pair whose Binance rules the pending call reads (a
 * Binance futures bot), or null.
 */
export function minimumLine(t: TFunction, s: FloorState, locale: string, rulesSymbol: string | null): string {
  if (s.status === "loading") return rulesSymbol ? t("strategy.budgetFloor.loadingRules", { symbol: rulesSymbol }) : t("strategy.budgetFloor.loading");
  if (s.status === "failed") return t("strategy.budgetFloor.failed");
  const f = s.floor;
  const order = amount(paperOrder(f), locale);
  const fallback = f.symbolRules === "unavailable" && rulesSymbol ? ` ${t("strategy.budgetFloor.fallback", { symbol: rulesSymbol })}` : "";
  if (f.minBudget === null) return t("strategy.budgetFloor.fixedSmall", { order }) + fallback;
  const min = amount(saveMinimum(s) ?? f.minBudget, locale);
  if (f.paperMinOrder !== null && f.paperMinOrder > f.minOrder + 1e-9 && rulesSymbol) {
    const price = f.symbolMinPrice !== null ? formatPrice(f.symbolMinPrice, locale) : "?";
    // The backtest form's floor is read at the window's highest price, the
    // dearest point any order of the run can meet (8 Dec 2026).
    const key = f.priceBasis === "windowHigh" ? "strategy.budgetFloor.minSymbolWindow" : "strategy.budgetFloor.minSymbol";
    return t(key, { min, orders: f.orders, order, symbol: rulesSymbol, price });
  }
  return t("strategy.budgetFloor.min", { min, orders: f.orders, order }) + fallback;
}

/**
 * The Live minimum of a Binance futures symbol whose smallest accepted
 * order (lot step, minQty, MIN_NOTIONAL) is above the save floor, with the
 * price it was read at, or why it is unknown; null when Live asks for
 * nothing more (or there is no Live path).
 */
export function liveLine(t: TFunction, s: FloorState, locale: string, symbol: string): string | null {
  if (s.status !== "ready") return null;
  const f = s.floor;
  if (f.symbolRules === "notApplicable") return null;
  if (f.symbolRules === "unavailable") return t("strategy.budgetFloor.liveUnknown", { symbol });
  const order = f.symbolMinOrder;
  if (order === null || order <= paperOrder(f) + 1e-9) return null;
  if (f.liveMinBudget === null) return t("strategy.budgetFloor.liveFixedSmall", { symbol, order: amount(order, locale) });
  const saveMin = saveMinimum(s);
  if (saveMin !== null && f.liveMinBudget <= saveMin + 0.005) return null;
  const price = f.symbolMinPrice !== null ? formatPrice(f.symbolMinPrice, locale) : "?";
  return t("strategy.budgetFloor.live", { min: amount(f.liveMinBudget, locale), symbol, order: amount(order, locale), price });
}

/**
 * A Paper bot whose smallest order Binance would not take on this symbol at
 * today's price: it runs on paper, but could not run live at this budget.
 * Null when it could, or when the rules are unknown or do not apply.
 */
export function paperBelowLiveLine(t: TFunction, s: FloorState, locale: string, symbol: string, budget: number): string | null {
  if (s.status !== "ready") return null;
  const f = s.floor;
  if (f.symbolRules !== "ok" || f.symbolMinOrder === null || f.symbolMinOrder <= paperOrder(f) + 1e-9) return null;
  const price = f.symbolMinPrice !== null ? formatPrice(f.symbolMinPrice, locale) : "?";
  const order = amount(f.symbolMinOrder, locale);
  if (f.liveMinBudget === null) return t("strategy.budgetFloor.paperBelowLiveFixed", { symbol, order, price });
  if (budget + 0.005 >= f.liveMinBudget) return null;
  return t("strategy.budgetFloor.paperBelowLive", { symbol, order, price, min: amount(f.liveMinBudget, locale) });
}

/** The three Budget field errors: empty, not a number, below the minimum. */
export function budgetErrors(t: TFunction, s: FloorState, locale: string) {
  const min = saveMinimum(s);
  const minText = min !== null ? amount(min, locale) : null;
  const order = s.status === "ready" ? amount(paperOrder(s.floor), locale) : "5";
  const orders = s.status === "ready" ? s.floor.orders : 0;
  return {
    empty: minText !== null ? t("strategy.budgetFloor.empty", { min: minText }) : t("strategy.budgetFloor.emptyNoMin"),
    notANumber: minText !== null ? `${t("strategy.form.notANumber")} ${t("strategy.budgetFloor.minShort", { min: minText })}` : t("strategy.form.notANumber"),
    below: minText !== null ? t("strategy.budgetFloor.below", { min: minText, orders, order }) : null,
  };
}

// ---- Opening budget and budget-first fit (owner, 12 Dec 2026) -------------

/**
 * A minimum budget rounded up to a clean figure: steps of 5 up to 100, 10
 * up to 1,000, 50 up to 10,000, 100 above (92.66 -> 95, 176.98 -> 180,
 * 3,326 -> 3,350). Never below the minimum.
 */
export function cleanBudget(min: number): number {
  const step = min <= 100 ? 5 : min <= 1000 ? 10 : min <= 10_000 ? 50 : 100;
  return Math.ceil((min - 1e-9) / step) * step;
}

/** The orders a config places: base + safety orders (DCA) or grid intervals. */
export function orderCount(cfg: StrategyConfig): number {
  return cfg.params.kind === "dca" ? cfg.params.maxSo : cfg.params.nGrids;
}

/** The fewest the fit may go to: no safety orders (DCA), two intervals (Grid, Rust's MIN_GRID_LEVELS). */
export function fewestOrders(cfg: StrategyConfig): number {
  return cfg.params.kind === "dca" ? 0 : 2;
}

export function withOrders(cfg: StrategyConfig, n: number): StrategyConfig {
  return cfg.params.kind === "dca" ? { ...cfg, params: { ...cfg.params, maxSo: n } } : { ...cfg, params: { ...cfg.params, nGrids: n } };
}

const floorMinOf = (f: BudgetFloor) => saveMinimum({ status: "ready", floor: f });

/**
 * The orders the config actually runs, as Rust counts them
 * (`validate::order_count` on `stop_rule::effective`): a DCA ladder after
 * rule L dropped the safety orders its stop reaches first, grid intervals
 * as set (the grid's stop drops levels per cycle, not intervals).
 */
export function runningOrders(cfg: StrategyConfig, floor: BudgetFloor): number {
  return cfg.params.kind === "dca" ? Math.min(cfg.params.maxSo, Math.max(0, floor.orders - 1)) : cfg.params.nGrids;
}

/**
 * Budget first: the most orders (safety orders or grid intervals) whose
 * minimum budget is within `budget`, searched down from the count the
 * config runs. The stop rule trims first (Rust): safety orders past the
 * stop are already gone, and keeping more of them in the settings leaves
 * the minimum unchanged, so the search starts below the running count and
 * `from` is that count, the number the stop note ends on ("8 → 4", then
 * "3 instead of 4"). `configured` is the count in the settings, which
 * Revert restores. `floorOf` is Rust's strategy_budget_floor (or the
 * backtest one). The budget itself never changes. Null when even the
 * fewest orders need more: `smallest` is then that true minimum.
 */
export async function fitOrders(
  cfg: StrategyConfig,
  budget: number,
  floorOf: (c: StrategyConfig) => Promise<BudgetFloor>,
): Promise<{ cfg: StrategyConfig; from: number; to: number; configured: number } | { cfg: null; smallest: number | null }> {
  const configured = orderCount(cfg);
  const from = cfg.params.kind === "dca" ? runningOrders(cfg, await floorOf(cfg)) : configured;
  let last: number | null = null;
  for (let n = from - 1; n >= fewestOrders(cfg); n -= 1) {
    const c = withOrders(cfg, n);
    const min = floorMinOf(await floorOf(c));
    last = min;
    if (min === null) return { cfg: null, smallest: null };
    if (min <= budget + 1e-9) return { cfg: c, from, to: n, configured };
  }
  return { cfg: null, smallest: last };
}

/**
 * The budget a new bot opens with (form not touched yet): the template's
 * budget fitted under the free cap room, raised to the clean minimum when
 * that still fits. `fit` says the template's order count cannot fit the
 * room at any budget the cap allows, so fewer orders are needed.
 * `room` null = the cap is unknown (risk settings unread).
 */
export function openingDefault(base: number, min: number | null, room: number | null): { budget: number; fit: boolean } {
  const capped = room !== null ? Math.max(0, Math.min(base, Math.floor(room))) : base;
  if (min === null) return { budget: capped, fit: false };
  const clean = cleanBudget(min);
  if (capped >= min - 1e-9) return { budget: capped, fit: false };
  if (room === null || clean <= room + 1e-9) return { budget: clean, fit: false };
  // What is free to the cent, but never below the minimum (flooring the
  // room can land a cent under it and open the form invalid).
  const roomCents = Math.floor(room * 100) / 100;
  if (roomCents >= min - 1e-9) return { budget: roomCents, fit: false };
  const minCents = Math.ceil(min * 100 - 1e-6) / 100;
  if (minCents <= room + 1e-9) return { budget: minCents, fit: false };
  return { budget: capped, fit: true };
}

/**
 * Whether the form should fit the order count to the budget now. An order
 * count the user typed is never changed; a typed budget gets a fit only
 * below the minimum and not after Revert at that same budget; an untouched
 * opening budget follows `openingDefault`.
 */
export function fitWanted(o: { budgetTyped: boolean; ordersTyped: boolean; budget: number; min: number; declined: number | null; openingFit: boolean }): boolean {
  if (o.ordersTyped) return false;
  if (!o.budgetTyped) return o.openingFit;
  return o.budget < o.min - 1e-9 && o.declined !== o.budget;
}

/** Strategy budget still free under the cap, this bot's own reservation added back; null while unknown. */
export function freeBudget(risk: StrategyRiskView | null, bot: StrategyBotView | null | undefined): number | null {
  if (!risk) return null;
  const own = bot && (bot.acceptingNewCycles || bot.openCycle) ? bot.budget : 0;
  return (risk.balance * risk.budgetCapPct) / 100 - risk.reservedBudget + own;
}
