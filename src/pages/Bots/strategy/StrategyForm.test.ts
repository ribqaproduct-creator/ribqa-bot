import { describe, expect, it } from "vitest";
import type { Preset, StrategyConfig } from "@/lib/ipc/strategy/strategy";
import { cleanBudget, fitWanted, openingDefault } from "./budgetFloor";
import i18n from "@/i18n";
import { matchesPreset, rangeExitOf, startBlockedReason, withRangeExit, withSide } from "./StrategyForm";

const preset = (rule: string): Preset =>
  ({
    id: rule === "btcOnly" ? "dca_long_btc" : "dca_long_classic",
    universe: { rule, rankFrom: 1, topN: rule === "btcOnly" ? 1 : 5, volumeWindowDays: 90, reselect: "monthly", exclude: [] },
    config: {
      market: "futures",
      side: "long",
      leverage: 1,
      maxDrawdownPct: null,
      pauseOnBtcBreak: false,
      portfolioBreaker: false,
      start: { type: "immediately" },
      restart: { cooldownMin: 0 },
      params: { kind: "dca", tpPct: 2 },
    },
  }) as unknown as Preset;

const cfgOf = (p: Preset, symbol: string, patch: Partial<StrategyConfig> = {}): StrategyConfig =>
  ({ ...p.config, symbol, name: "Mine", budget: 200, ...patch }) as StrategyConfig;

describe("matchesPreset", () => {
  it("keeps a BTC-only template on BTCUSDT only", () => {
    const p = preset("btcOnly");
    expect(matchesPreset(cfgOf(p, "BTCUSDT"), p)).toBe(true);
    expect(matchesPreset(cfgOf(p, "ETHUSDT"), p)).toBe(false);
  });

  it("frees name and budget, not a simulated setting", () => {
    const p = preset("topUsdtPerpsByQuoteVolume");
    expect(matchesPreset(cfgOf(p, "ETHUSDT", { budget: 177 }), p)).toBe(true);
    expect(matchesPreset(cfgOf(p, "ETHUSDT", { leverage: 2 }), p)).toBe(false);
    expect(matchesPreset(cfgOf(p, "ETHUSDT", { portfolioBreaker: true }), p)).toBe(false);
  });
});

describe("opening budget (owner, 12 Dec 2026)", () => {
  it("rounds a minimum up to a clean figure, never below it", () => {
    expect(cleanBudget(92.66)).toBe(95);
    expect(cleanBudget(95)).toBe(95);
    expect(cleanBudget(176.98)).toBe(180);
    expect(cleanBudget(741.28)).toBe(750);
    expect(cleanBudget(3279.8)).toBe(3300);
    expect(cleanBudget(12_345)).toBe(12_400);
  });

  // Fresh install: 1000 balance, Cautious 20% cap = 200 USDT free.
  it("lowers a 1000 USDT template to what is free when that clears the minimum", () => {
    expect(openingDefault(1000, 176.98, 200)).toEqual({ budget: 200, fit: false });
    expect(openingDefault(1000, 180, 187.53)).toEqual({ budget: 187, fit: false });
    // the whole USDT would fall under the minimum: keep the cents
    expect(openingDefault(1000, 180.2, 180.5)).toEqual({ budget: 180.5, fit: false });
    // Review 12 Dec #8: the room floored to the cent (180.20) is under the
    // 180.205 minimum, so no budget under the cap opens valid: fewer orders.
    expect(openingDefault(1000, 180.205, 180.209)).toEqual({ budget: 180, fit: true });
    // A budget it does open with is never below the minimum.
    for (const [min, room] of [[92.661, 92.669], [176.98, 200], [180.2, 180.5], [99.999, 100.004]]) {
      const d = openingDefault(1000, min, room);
      if (!d.fit) expect(d.budget).toBeGreaterThanOrEqual(min);
    }
  });

  it("raises the default to the clean minimum when the cap allows it", () => {
    // BTC: the smallest order is 92.66 USDT, so a 50 USDT default would be refused.
    expect(openingDefault(50, 92.66, 200)).toEqual({ budget: 95, fit: false });
    expect(openingDefault(1000, 3279.8, null)).toEqual({ budget: 3300, fit: false });
    expect(openingDefault(1000, 3279.8, 5000)).toEqual({ budget: 3300, fit: false });
  });

  it("asks for fewer orders when no budget under the cap clears the minimum", () => {
    // dca_long_safe needs 218.10
    expect(openingDefault(1000, 218.1, 200)).toEqual({ budget: 200, fit: true });
    // The reported case: 1000 over a 200 cap and under a 3,326 minimum.
    expect(openingDefault(1000, 3326, 200)).toEqual({ budget: 200, fit: true });
  });

  it("never raises a budget that already fits", () => {
    expect(openingDefault(100, 50, 200)).toEqual({ budget: 100, fit: false });
    expect(openingDefault(1000, null, 4000)).toEqual({ budget: 1000, fit: false });
  });
});

describe("grid range exit", () => {
  const grid = (stopOutPct: number | null, afterStop: boolean) =>
    ({
      market: "futures",
      restart: { cooldownMin: 0, maxCycles: null, afterStop, afterLiquidation: false, priceBand: null, endAtMs: null },
      params: { kind: "grid", range: { type: "relative", lowerPct: 8, upperPct: 8 }, nGrids: 20, spacing: "geom", stopOutPct, trailingUp: false, trailUpLimit: null, takeProfitPct: null, maxDurationMin: null },
    }) as unknown as StrategyConfig;
  const exitOf = (c: StrategyConfig) => (c.params.kind === "grid" ? rangeExitOf(c.params) : null);

  // Since 13 Dec 2026 every stop-loss exit pauses the bot: there is no
  // "restart after the stop" choice, and the old afterStop flag is not read.
  it("reads the stop distance as the choice", () => {
    expect(exitOf(grid(null, true))).toBe("wait");
    expect(exitOf(grid(null, false))).toBe("wait");
    expect(exitOf(grid(5, false))).toBe("close");
    expect(exitOf(grid(5, true))).toBe("close");
  });

  it("writes each choice back to the stop distance only", () => {
    const close = withRangeExit(grid(null, true), "close");
    expect(close.params).toMatchObject({ stopOutPct: 3 });
    expect(close.restart).toEqual(grid(null, true).restart);
    const wait = withRangeExit(grid(5, false), "wait");
    expect(wait.params).toMatchObject({ stopOutPct: null });
    for (const e of ["wait", "close"] as const) expect(exitOf(withRangeExit(grid(4, true), e))).toBe(e);
  });

  it("leaves a DCA config alone", () => {
    const dca = { params: { kind: "dca" }, restart: { afterStop: true } } as unknown as StrategyConfig;
    expect(withRangeExit(dca, "close")).toBe(dca);
  });
});

describe("withSide", () => {
  const grid = {
    market: "futures",
    side: "long",
    pauseInBtcDowntrend: true,
    params: { kind: "grid", trailingUp: true, trailUpLimit: 120 },
  } as unknown as StrategyConfig;

  it("clears the BTC downtrend gate and trailing up when a grid leaves long", () => {
    for (const side of ["short", "neutral"] as const) {
      const c = withSide(grid, side);
      expect(c.side).toBe(side);
      expect(c.pauseInBtcDowntrend).toBe(false);
      expect(c.params).toMatchObject({ trailingUp: false, trailUpLimit: null });
    }
  });

  it("keeps the gate on a grid that stays long", () => {
    expect(withSide(grid, "long").pauseInBtcDowntrend).toBe(true);
  });

  it("clears a gate left on a DCA bot", () => {
    const dca = { ...grid, params: { kind: "dca", tpPct: 2 } } as unknown as StrategyConfig;
    expect(withSide(dca, "long").pauseInBtcDowntrend).toBe(false);
    expect(withSide(dca, "short").pauseInBtcDowntrend).toBe(false);
  });
});

describe("Create and start: the reason it is off", () => {
  const base = { saving: false, invalidCount: 0, verdictText: null, budgetCapText: null, available: 1000, budget: 500 };
  const t = i18n.t.bind(i18n);

  it("names the first thing that keeps it off, and nothing when it is on", async () => {
    await i18n.changeLanguage("en");
    expect(startBlockedReason(t, base, "en-US")).toBeNull();
    expect(startBlockedReason(t, { ...base, invalidCount: 2 }, "en-US")).toBe("Fix the marked fields first.");
    expect(startBlockedReason(t, { ...base, verdictText: "The take profit must be at least 0.18%." }, "en-US")).toBe("The take profit must be at least 0.18%.");
    expect(startBlockedReason(t, { ...base, budgetCapText: "Over the DCA/Grid budget cap" }, "en-US")).toBe("Over the DCA/Grid budget cap");
    expect(startBlockedReason(t, { ...base, budget: 1200 }, "en-US")).toBe("The budget, 1,200 USDT, is above the 1,000 USDT free under the budget cap. Create bot saves it stopped.");
    // No line while a save runs or the settings are being checked (no flicker while typing).
    expect(startBlockedReason(t, { ...base, saving: true, invalidCount: 1 }, "en-US")).toBeNull();
    expect(startBlockedReason(t, { ...base, verdictText: undefined }, "en-US")).toBeNull();
    expect(t("strategy.form.startBlocked", { reason: "Fix the marked fields first." })).toBe("Create and start is off. Fix the marked fields first.");
  });
});

// Review 12 Dec #5: an order count the user typed is never changed by a fit.
describe("fitWanted", () => {
  const base = { budgetTyped: true, ordersTyped: false, budget: 150, min: 200, declined: null, openingFit: false };
  it("fits a typed budget under the minimum", () => {
    expect(fitWanted(base)).toBe(true);
  });
  it("never once the order count was typed", () => {
    expect(fitWanted({ ...base, ordersTyped: true })).toBe(false);
    expect(fitWanted({ ...base, budgetTyped: false, ordersTyped: true, openingFit: true })).toBe(false);
  });
  it("not after Revert at that budget, and not at or above the minimum", () => {
    expect(fitWanted({ ...base, declined: 150 })).toBe(false);
    expect(fitWanted({ ...base, budget: 200 })).toBe(false);
  });
  it("an untouched opening budget follows openingDefault", () => {
    expect(fitWanted({ ...base, budgetTyped: false, openingFit: true })).toBe(true);
    expect(fitWanted({ ...base, budgetTyped: false, openingFit: false })).toBe(false);
  });
});
