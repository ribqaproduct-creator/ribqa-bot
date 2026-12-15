import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import en from "@/i18n/locales/en/en.json";
import { hasProtectiveLevel } from "@/lib/liveMode";
import type { StopPlan, StrategyConfig } from "@/lib/ipc/strategy/strategy";
import { droppedOrdersText, stopCapText, stopPlanText } from "./stopPlanLine";
import { liveRequirements } from "./liveRequirements";

/** Real English strings, so the test reads the sentence the user sees. */
const t = ((k: string, o?: Record<string, unknown>) => {
  let s = k.split(".").reduce<unknown>((a, p) => (a as Record<string, unknown>)?.[p], en) as string;
  for (const [n, v] of Object.entries(o ?? {})) s = s.replaceAll(`{{${n}}}`, String(v));
  return s;
}) as unknown as TFunction;

const plan = (over: Partial<StopPlan> = {}, stop: Partial<StopPlan["stop"]> = {}): StopPlan => ({
  source: "leverage",
  marginPct: 20,
  leverage: 3,
  stop: { distancePct: 6.67, marginLossPct: 20, cappedByLiquidation: false, ...stop },
  ordersBefore: 6,
  ordersAfter: 4,
  ...over,
});

describe("stop plan words", () => {
  it("says where the stop sits and what it may cost on margin", () => {
    expect(stopPlanText(t, plan(), false, "en-US")).toBe("Stop: 6.67% below the average entry · at most 20% of margin at 3× leverage");
    expect(stopPlanText(t, plan(), true, "en-US")).toBe("Stop: 6.67% above the average entry · at most 20% of margin at 3× leverage");
  });

  it("names the dropped safety orders with the stop that dropped them", () => {
    expect(droppedOrdersText(t, plan(), "dca", false, "en-US")).toBe("6 safety orders → 4 (the stop at −6.67% leaves room for 4)");
    expect(droppedOrdersText(t, plan(), "grid", true, "en-US")).toBe("4 of 6 sell levels above the start keep an order (the stop at +6.67% comes before the rest)");
    expect(droppedOrdersText(t, plan({ ordersAfter: 6 }), "dca", false, "en-US")).toBeNull();
  });

  it("a manual stop shows its implied margin loss and warns past the liquidation cap", () => {
    const manual = plan({ source: "manual", marginPct: null, leverage: 2, ordersAfter: 6 }, { distancePct: 45, marginLossPct: 90, cappedByLiquidation: true });
    expect(stopPlanText(t, manual, false, "en-US")).toBe("Stop: 45% below the average entry · 90% of margin at 2× leverage (your own stop)");
    expect(stopCapText(t, manual)).toContain("past 80% of the distance to liquidation");
    // rule L at the cap: the real (smaller) margin loss is the "at most" figure
    const capped = plan({ marginPct: 90 }, { distancePct: 26.4, marginLossPct: 79.2, cappedByLiquidation: true });
    expect(stopPlanText(t, capped, false, "en-US")).toContain("at most 79.2% of margin");
    expect(stopCapText(t, capped)).toContain("liquidation cap sets this stop");
  });

  it("rule L counts as the protective level Live needs, and the requirement shows the stop", () => {
    const cfg = { exchangeId: "binance", market: "futures", symbol: "BTCUSDT", budget: 500, side: "long", maxDrawdownPct: null, params: { kind: "dca", slPct: null, stopMarginPct: 20 } } as unknown as StrategyConfig;
    expect(hasProtectiveLevel(cfg)).toBe(true);
    expect(hasProtectiveLevel({ ...cfg, params: { ...cfg.params, stopMarginPct: null } } as StrategyConfig)).toBe(false);
    const stop = liveRequirements(t, cfg, { status: "failed" }, "en-US", plan()).find((r) => r.id === "stop");
    expect(stop?.ok).toBe(true);
    expect(stop?.text).toContain("6.67% below the average entry");
  });
});
