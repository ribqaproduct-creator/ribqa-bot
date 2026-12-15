import type { TFunction } from "i18next";
import { formatNumber, formatPrice } from "@/lib/format";
import { hasProtectiveLevel } from "@/lib/liveMode";
import type { StopPlan, StrategyConfig } from "@/lib/ipc/strategy/strategy";
import type { FloorState } from "./budgetFloor";
import { stopPlanText } from "./stopPlanLine";

/** One Live requirement: met (true), not met (false) or not known yet (null). */
export interface LiveRequirement {
  id: "futures" | "stop" | "budget";
  ok: boolean | null;
  text: string;
}

const amount = (v: number, locale: string) => formatNumber(v, locale, { maximumFractionDigits: 2 });

/**
 * What a Live DCA / Grid bot needs, read from the form as it is now: the
 * Binance futures market, a protective level, and a budget at or above the
 * Live minimum Rust serves (`strategy_budget_floor.liveMinBudget`, the
 * symbol's smallest order on Binance). Nothing is computed here; an unread
 * minimum says so instead of showing a number. With Rust's stop plan the
 * stop row also says where the exchange stop will rest.
 */
export function liveRequirements(t: TFunction, cfg: StrategyConfig, floor: FloorState, locale: string, plan?: StopPlan | null): LiveRequirement[] {
  const futures = cfg.market === "futures" && cfg.exchangeId === "binance";
  const rows: LiveRequirement[] = [
    { id: "futures", ok: futures, text: t("liveMode.req.futures") },
    { id: "stop", ok: hasProtectiveLevel(cfg), text: plan ? `${t("liveMode.req.stop")} · ${stopPlanText(t, plan, cfg.side === "short", locale)}` : t("liveMode.req.stop") },
  ];
  if (floor.status === "loading") {
    rows.push({ id: "budget", ok: null, text: t("strategy.budgetFloor.loadingRules", { symbol: cfg.symbol }) });
  } else if (floor.status === "failed" || floor.floor.symbolRules === "unavailable") {
    rows.push({ id: "budget", ok: null, text: t("strategy.budgetFloor.liveUnknown", { symbol: cfg.symbol }) });
  } else if (floor.floor.liveMinBudget !== null && floor.floor.symbolMinOrder !== null) {
    const f = floor.floor;
    rows.push({
      id: "budget",
      ok: cfg.budget + 0.005 >= (f.liveMinBudget ?? 0),
      text: t("liveMode.req.budget", {
        min: amount(f.liveMinBudget ?? 0, locale),
        symbol: cfg.symbol,
        order: amount(f.symbolMinOrder ?? 0, locale),
        price: f.symbolMinPrice !== null ? formatPrice(f.symbolMinPrice, locale) : "?",
      }),
    });
  }
  return rows;
}
