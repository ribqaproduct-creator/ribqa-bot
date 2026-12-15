import type { BudgetFloor, Preset, StrategyConfig, StrategyKind, StrategyRiskView } from "@/lib/ipc/strategy/strategy";
import { fitOrders, openingDefault, saveMinimum } from "./budgetFloor";

/**
 * The config a new DCA / Grid bot opens with, valid before anyone types
 * (owner, 12 Dec 2026): the template's budget within `room` (the strategy
 * budget free under the risk level's cap; null when unknown), raised to the
 * clean minimum when that fits, else fewer safety orders / grid intervals.
 * `fitted` names the change; `cfg: null` means no order count fits the
 * room, `smallest` being the true minimum. The New bot form, the template
 * one-click start and the backtest form all open through this rule.
 */
export async function openingConfig(
  cfg: StrategyConfig,
  room: number | null,
  floorOf: (c: StrategyConfig) => Promise<BudgetFloor>,
): Promise<{ cfg: StrategyConfig; fitted: { from: number; to: number } | null } | { cfg: null; smallest: number | null }> {
  const min = saveMinimum({ status: "ready", floor: await floorOf(cfg) });
  const d = openingDefault(cfg.budget, min, room);
  const opened = { ...cfg, budget: d.budget };
  if (!d.fit) return { cfg: opened, fitted: null };
  const r = await fitOrders(opened, d.budget, floorOf);
  return r.cfg ? { cfg: r.cfg, fitted: { from: r.from, to: r.to } } : { cfg: null, smallest: r.smallest };
}

/** The pair a template opens on when it names none and the link gives none. */
export const DEFAULT_TEMPLATE_PAIR = "BTCUSDT";

/** Strategy budget free under the DCA/Grid cap now (what Start needs). */
export function freeUnderCap(risk: StrategyRiskView): number {
  return (risk.balance * risk.budgetCapPct) / 100 - risk.reservedBudget;
}

/**
 * The opening config of a template, on its own pair or on `symbol`. A
 * BTC-only template was simulated on BTCUSDT alone and opens on no other
 * pair. Throws an i18n key + params, as the page's load does.
 */
export function presetStartConfig(p: Preset, kind: StrategyKind, symbol: string | null): StrategyConfig {
  if (p.config.params.kind !== kind) throw { key: "strategy.form.presetKind", params: { id: p.id } };
  if (p.universe.rule === "btcOnly") {
    if (symbol && symbol !== "BTCUSDT") throw { key: "strategy.form.presetPairOnly", params: { id: p.id, symbol } };
    return { ...p.config, symbol: "BTCUSDT", presetId: p.id };
  }
  // A template names no pair of its own: it opens on BTCUSDT, the most
  // traded pair of its list, so the form is valid before anyone types.
  return { ...p.config, symbol: symbol ?? (p.config.symbol || DEFAULT_TEMPLATE_PAIR), presetId: p.id };
}
