import { beforeAll, describe, expect, it } from "vitest";
import i18n from "@/i18n";
import type { BacktestRun } from "@/lib/ipc/strategy/backtest";
import { costModelItems } from "./BacktestPage";

const t = i18n.t.bind(i18n);
const run = (data: Partial<BacktestRun["data"]>, market: "futures" | "spot" = "futures") =>
  ({
    market,
    symbol: "BTCUSDT",
    data: { source: "datahub", candleCount: 0, expectedCandles: null, coveragePct: null, missingBars: 0, droppedCandles: 0, requests: 1, fundingIncluded: false, ...data },
  }) as Pick<BacktestRun, "market" | "symbol" | "data">;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});

describe("backtest cost model line", () => {
  it("marks a run made before 8 Dec 2026 and its missing funding", () => {
    const items = costModelItems(t, run({}), "en-US");
    expect(items[0]).toEqual({ text: "Made before the 2026-12-08 cost model: flat 5 USDT minimum, no lot rounding, no funding", warn: true });
    expect(items).toContainEqual({ text: "Funding not included", warn: true });
  });

  it("says funding was charged, flags missing bars and names the minimum order source", () => {
    const ok = costModelItems(t, run({ costModel: 2, fundingIncluded: true, fundingMissingBars: 0, minOrderSource: "symbol", minOrderUsdt: 92.66 }), "en-US");
    expect(ok.map((i) => i.text)).toEqual([
      "Cost model of 2026-12-08: symbol minimum order, whole lot steps, funding",
      "Funding charged from history",
      "Smallest order 92.66 USDT (BTCUSDT rules)",
    ]);
    const gaps = costModelItems(t, run({ costModel: 2, fundingIncluded: true, fundingMissingBars: 3, minOrderSource: "fallback" }), "en-US");
    expect(gaps).toContainEqual({ text: "Funding missing on 3 bars: charged 0", warn: true });
    expect(gaps).toContainEqual({ text: "Smallest order 5 USDT: fallback, BTCUSDT rules could not be read", warn: true });
  });

  it("says nothing about funding on spot", () => {
    // Only the cost-model line itself: no funding fact for a spot run.
    expect(costModelItems(t, run({ costModel: 2 }, "spot"), "en-US")).toHaveLength(1);
  });
});
