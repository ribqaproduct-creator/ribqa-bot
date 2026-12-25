import { describe, expect, it } from "vitest";
import { SAMPLE_AT_STOP, SAMPLE_POSITIONS } from "@/dev/shot/shot.mock";
import type { StrategyRiskView } from "@/lib/ipc/strategy/strategy";
import { stopDistancePct } from "@/pages/Risk/OpenRiskTable";
import { dailyLossUsed, judgedPositions, stopRisk, stopsWouldTrip, strategyRoom } from "./riskReadout";

describe("daily stop room", () => {
  it("is used by a loss only, and unknown without a limit", () => {
    expect(dailyLossUsed({ todayPnl: -20, limit: 60 })).toBeCloseTo(1 / 3);
    expect(dailyLossUsed({ todayPnl: 8, limit: 60 })).toBe(0);
    expect(dailyLossUsed({ todayPnl: -20, limit: null })).toBe(0);
    expect(dailyLossUsed(null)).toBe(0);
  });

  it("says whether every stop hitting would reach it", () => {
    expect(stopsWouldTrip(-59.99, 60)).toBe(false);
    expect(stopsWouldTrip(-60, 60)).toBe(true);
    expect(stopsWouldTrip(12, 60)).toBe(false);
  });

  it("counts only the positions of its own scope", () => {
    const [a, b, c] = SAMPLE_POSITIONS;
    const mixed = [{ ...a, live: true }, { ...b, live: false }, { ...c, live: false }];
    expect(judgedPositions(mixed, "real")).toHaveLength(1);
    expect(judgedPositions(mixed, "simulated")).toHaveLength(2);
  });
});

describe("stop risk", () => {
  it("sums each position at its current stop, with the capital in use", () => {
    const r = stopRisk(SAMPLE_POSITIONS, SAMPLE_AT_STOP);
    expect(r.positions).toBe(3);
    expect(r.atStops).toBeCloseTo(SAMPLE_AT_STOP.reduce((n, a) => n + a.pnlUsdt, 0));
    expect(r.capital).toBe(SAMPLE_POSITIONS.reduce((n, p) => n + p.capital, 0));
  });

  it("measures the distance to the stop on its own side", () => {
    expect(stopDistancePct({ direction: "long" }, 100, 95)).toBeCloseTo(5);
    expect(stopDistancePct({ direction: "short" }, 100, 104)).toBeCloseTo(4);
  });
});

describe("DCA/Grid room", () => {
  it("reads the budget cap and the breaker from the strategy risk view", () => {
    const r = strategyRoom({
      balance: 10_000,
      budgetCapPct: 40,
      reservedBudget: 1_000,
      peakPnlQuote: 30,
      pnlQuote: 20,
      breakerBudget: 1_800,
      portfolioDdPct: 15,
    } as StrategyRiskView);
    expect(r).toEqual({ cap: 4_000, reserved: 1_000, free: 3_000, ddUsed: 10, ddLimit: 270, ddLeft: 260 });
  });
});
