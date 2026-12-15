/**
 * Words for the stop a DCA / Grid bot will rest at, from Rust's
 * `stop_rule::plan` (`PreviewDto.stopPlan`, `Preset.stopPlan`). Every number
 * is Rust's: the distance from the average entry, the loss on margin at the
 * stop, whether the liquidation cap set it, and how many orders the stop
 * leaves room for. This file only words them.
 */
import type { TFunction } from "i18next";
import { formatNumber } from "@/lib/format";
import type { StopPlan, StrategyKind } from "@/lib/ipc/strategy/strategy";
import "./stopPlanLine.css";

const pct = (v: number, locale: string) => formatNumber(v, locale, { maximumFractionDigits: 2 });

/** "Stop: 10% below the average entry · at most 20% of margin at 2× leverage". */
export function stopPlanText(t: TFunction, plan: StopPlan, short: boolean, locale: string): string {
  const vars = {
    dist: pct(plan.stop.distancePct, locale),
    l: pct(plan.source === "leverage" && plan.marginPct !== null ? Math.min(plan.marginPct, plan.stop.marginLossPct) : plan.stop.marginLossPct, locale),
    lev: plan.leverage,
  };
  const dir = short ? "Above" : "Below";
  return t(plan.source === "manual" ? `strategy.stopRule.manual${dir}` : `strategy.stopRule.line${dir}`, vars);
}

/** The second line, when there is one: the liquidation cap, or a manual stop past it. */
export function stopCapText(t: TFunction, plan: StopPlan): string | null {
  if (!plan.stop.cappedByLiquidation) return null;
  return t(plan.source === "manual" ? "strategy.stopRule.manualPastCap" : "strategy.stopRule.capped");
}

/** "6 safety orders → 4 (the stop at −6.7% leaves room for 4)"; null when none was dropped. */
export function droppedOrdersText(t: TFunction, plan: StopPlan, kind: StrategyKind, short: boolean, locale: string): string | null {
  if (plan.ordersAfter >= plan.ordersBefore) return null;
  const stop = `${short ? "+" : "−"}${pct(plan.stop.distancePct, locale)}%`;
  // Every safety order gone: said outright, the bot buys once.
  if (kind === "dca" && plan.ordersAfter === 0) return t("strategy.stopRule.noSafetyOrders", { stop });
  if (kind === "dca") return t("strategy.stopRule.droppedDca", { before: plan.ordersBefore, after: plan.ordersAfter, stop });
  // A grid keeps every interval (the budget fit counts those); the stop
  // leaves the levels past it empty. Named as buy / sell
  // levels so it never reads as a second, different interval count.
  return t(short ? "strategy.stopRule.droppedGridSell" : "strategy.stopRule.droppedGridBuy", { before: plan.ordersBefore, after: plan.ordersAfter, stop });
}

/** The lines of one side. `side` prefixes them on a neutral grid. */
function sideLines(t: TFunction, plan: StopPlan, kind: StrategyKind, short: boolean, locale: string, side: string | null) {
  const pre = side ? `${side}: ` : "";
  const dropped = droppedOrdersText(t, plan, kind, short, locale);
  return (
    <>
      <span className="ae-stopplan__line">{pre + stopPlanText(t, plan, short, locale)}</span>
      {dropped ? <span className={`ae-stopplan__line${kind === "dca" && plan.ordersAfter === 0 ? " ae-warntext" : ""}`}>{pre + dropped}</span> : null}
    </>
  );
}

/** The lines together, for the preview panel, the form and the preset page. A neutral grid shows both sides. */
export function StopPlanNote({ t, plan, kind, short, locale }: { t: TFunction; plan: StopPlan; kind: StrategyKind; short: boolean; locale: string }) {
  const s = plan.shortSide;
  const shortPlan: StopPlan | null = s ? { ...plan, stop: s.stop, ordersBefore: s.ordersBefore, ordersAfter: s.ordersAfter, shortSide: undefined } : null;
  const cap = stopCapText(t, plan) ?? (shortPlan ? stopCapText(t, shortPlan) : null);
  // Spans, so the note also fits inside a field's hint paragraph.
  return (
    <span className="ae-stopplan" data-testid="stop-plan">
      {sideLines(t, plan, kind, short, locale, shortPlan ? t("strategy.stopRule.sideLong") : null)}
      {shortPlan ? sideLines(t, shortPlan, kind, true, locale, t("strategy.stopRule.sideShort")) : null}
      {cap ? <span className="ae-stopplan__line ae-warntext">{cap}</span> : null}
    </span>
  );
}
