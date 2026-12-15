import type { TFunction } from "i18next";
import { formatNumber } from "@/lib/format";
import { COST_MODEL_CHANGED, COST_MODEL_VERSION, type BacktestRun } from "@/lib/ipc/strategy/backtest";

/**
 * The cost-model facts of a stored run: which model it was made under
 * (runs before 8 Dec 2026 had a flat 5 USDT minimum, no lot rounding and no
 * funding), funding charged or missing, and where its minimum order came from.
 */
export function costModelItems(t: TFunction, run: Pick<BacktestRun, "market" | "symbol" | "data">, locale: string): { text: string; warn?: boolean }[] {
  const d = run.data;
  const items: { text: string; warn?: boolean }[] = [];
  const current = (d.costModel ?? 0) >= COST_MODEL_VERSION;
  items.push({ text: t(current ? "backtest.label.costModel" : "backtest.label.costModelOld", { date: COST_MODEL_CHANGED }), warn: !current });
  if (run.market === "futures") {
    const missing = d.fundingMissingBars ?? 0;
    if (!d.fundingIncluded) items.push({ text: t("backtest.label.noFunding"), warn: true });
    else if (missing > 0) items.push({ text: t("backtest.label.fundingMissing", { n: formatNumber(missing, locale) }), warn: true });
    else items.push({ text: t("backtest.label.fundingCharged") });
  }
  if (d.minOrderSource === "symbol" && d.minOrderUsdt != null) {
    items.push({ text: t("backtest.label.minOrderSymbol", { value: formatNumber(d.minOrderUsdt, locale, { maximumFractionDigits: 2 }), symbol: run.symbol }) });
  } else if (d.minOrderSource === "fallback") {
    items.push({ text: t("backtest.label.minOrderFallback", { symbol: run.symbol }), warn: true });
  }
  return items;
}
