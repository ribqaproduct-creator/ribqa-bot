import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { liveRequirements } from "./liveRequirements";
import type { BudgetFloor, StrategyConfig } from "@/lib/ipc/strategy/strategy";

const t = ((k: string, o?: Record<string, unknown>) => (o ? `${k} ${JSON.stringify(o)}` : k)) as unknown as TFunction;

const cfg = (over: Partial<StrategyConfig> = {}): StrategyConfig =>
  ({
    name: "x",
    exchangeId: "binance",
    market: "futures",
    symbol: "BTCUSDT",
    budget: 60,
    maxDrawdownPct: null,
    params: { kind: "dca", slPct: 15 },
    ...over,
  }) as unknown as StrategyConfig;

const floor = (over: Partial<BudgetFloor> = {}) =>
  ({
    status: "ready",
    floor: { minBudget: 30, orders: 3, minOrder: 5, symbolRules: "ok", symbolMinOrder: 52.38, symbolMinPrice: 47613.9, liveMinBudget: 120, paperMinOrder: 5, paperMinBudget: 30, ...over },
  }) as const;

describe("liveRequirements", () => {
  it("names futures, the stop and the live minimum with its reason", () => {
    const rows = liveRequirements(t, cfg(), floor() as never, "en-US");
    expect(rows.map((r) => [r.id, r.ok])).toEqual([
      ["futures", true],
      ["stop", true],
      ["budget", false],
    ]);
    expect(rows[2].text).toContain('"min":"120"');
    expect(rows[2].text).toContain('"order":"52.38"');
    expect(liveRequirements(t, cfg({ budget: 120 }), floor() as never, "en-US")[2].ok).toBe(true);
  });

  it("spot or no stop is not met; an unread minimum is unknown, never a number", () => {
    const rows = liveRequirements(t, cfg({ market: "spot", params: { kind: "dca", slPct: null } as never }), { status: "failed" }, "en-US");
    expect(rows.map((r) => [r.id, r.ok])).toEqual([
      ["futures", false],
      ["stop", false],
      ["budget", null],
    ]);
    expect(rows[2].text).toContain("liveUnknown");
    expect(liveRequirements(t, cfg(), { status: "loading" }, "en-US")[2].ok).toBeNull();
  });
});
