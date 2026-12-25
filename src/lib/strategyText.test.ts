import { beforeAll, describe, expect, it } from "vitest";
import i18n from "@/i18n";
import { configErrorText, cycleNetQuote, neverStarted, strategyErrorText, strategyNoteText, universeText } from "./strategyText";
import { isLiveView } from "@/pages/Bots/strategy/useStrategyLive";
import type { StrategyLiveView } from "@/lib/ipc/strategy/strategy";

beforeAll(async () => {
  await i18n.changeLanguage("en");
});

describe("strategyErrorText", () => {
  it("puts the Rust detail into the sentence instead of a raw {{detail}}", () => {
    const text = strategyErrorText(i18n.t.bind(i18n), "liveOrderBelowMinNotional|100.00");
    expect(text).toContain("100.00");
    expect(text).not.toContain("{{");
    expect(strategyErrorText(i18n.t.bind(i18n), "liveConfirmRequired|LIVE")).toContain("LIVE");
  });

  it("states what is free under the budget cap and the cap itself", () => {
    const text = strategyErrorText(i18n.t.bind(i18n), "budgetCapReached|budget|600|1000");
    expect(text).toContain("600");
    expect(text).toContain("1000");
    expect(strategyErrorText(i18n.t.bind(i18n), "budgetCapReached||0|200")).toContain("200");
  });

  it("says why Live refuses a take profit or grid step inside taker costs, with the numbers", () => {
    const tp = strategyErrorText(i18n.t.bind(i18n), "liveTpBelowTakerFees|0.20|0.28");
    expect(tp).toContain("0.20");
    expect(tp).toContain("0.28");
    expect(tp).not.toContain("{{");
    const grid = strategyErrorText(i18n.t.bind(i18n), "liveGridStepBelowTakerFees|0.058|0.14");
    expect(grid).toContain("0.058");
    expect(grid).toContain("0.14");
  });

  it("names the symbol minimum paper applies", () => {
    const text = strategyErrorText(i18n.t.bind(i18n), "paperOrderBelowSymbolMin|92.66|46327.7");
    expect(text).toContain("92.66");
    expect(text).toContain("46327.7");
  });

  it("keeps an unknown code visible", () => {
    expect(strategyErrorText(i18n.t.bind(i18n), "someNewRustCode")).toBe("someNewRustCode");
  });

  // Every code strategy_live.rs can return has a sentence.
  it.each([
    "liveBuildDisabled",
    "liveFuturesBinanceOnly",
    "liveNeedsTradeKey",
    "liveNeedsVerifiedKey",
    "liveNeedsIdleBot",
    "liveNeedsStop",
    "liveSymbolBusy",
    "liveCloseFirst",
    "liveOffPending",
    "liveSymbolNotTrading",
    "liveExchangeCheckFailed",
    "liveEditLocked",
    "liveHaltedStart",
  ])("%s has a sentence", (code) => {
    expect(strategyErrorText(i18n.t.bind(i18n), code)).not.toBe(code);
  });
});

it("names the leverage asked for and the highest that works", () => {
  const text = strategyErrorText(i18n.t.bind(i18n), "liveStopPastLiquidation|10x|8x");
  expect(text).toContain("At 10x");
  expect(text).toContain("8x or less");
});

describe("cycleNetQuote", () => {
  // Stored % x today's budget would misread a +20 USDT cycle after a budget change.
  it("is the row's own net money, whatever the budget is now", () => {
    expect(cycleNetQuote({ realizedQuote: 21, feesQuote: 0.8, fundingQuote: 0.2, closedAt: 1 })).toBeCloseTo(20, 12);
    expect(cycleNetQuote({ realizedQuote: 21, feesQuote: 0.8, fundingQuote: 0.2, closedAt: null })).toBeNull();
  });
});

describe("universeText", () => {
  it("names a rank range for a template that skips the top", () => {
    const t = i18n.t.bind(i18n);
    const alts = { rule: "topUsdtPerpsByQuoteVolume", rankFrom: 6, topN: 15, volumeWindowDays: 90, reselect: "monthly", exclude: [] };
    expect(universeText(t, alts)).toContain("6");
    expect(universeText(t, alts)).toContain("15");
    expect(universeText(t, alts)).not.toMatch(/^Top 15/);
    expect(universeText(t, { ...alts, rankFrom: 1, topN: 5 })).toMatch(/5/);
  });
});

describe("configErrorText", () => {
  it("names the budget that passes the 5 USDT minimum", () => {
    const t = i18n.t.bind(i18n);
    expect(configErrorText(t, "budgetBelowMinNotional", 218.1, "en")).toContain("218.10");
    // fixed sizes: no budget fixes it, the plain sentence stays
    expect(configErrorText(t, "budgetBelowMinNotional", null, "en")).toBe(strategyErrorText(t, "budgetBelowMinNotional"));
    expect(configErrorText(t, "tpInvalid", 218.1, "en")).toBe(strategyErrorText(t, "tpInvalid"));
  });
});

describe("strategyNoteText", () => {
  it("names the symbol minimum a paper bot stopped on", () => {
    expect(strategyNoteText(i18n.t.bind(i18n), { key: "symbolMinimumNotMet", detail: "92.66" })).toBe(
      "Stopped: an order is under this symbol's smallest order (92.66 USDT). Raise the budget, then Start.",
    );
  });

  it("says which Start check kept a bot stopped after a restart", () => {
    const t = i18n.t.bind(i18n);
    const text = strategyNoteText(t, { key: "resumeRefused", detail: "leverageAboveCeiling|leverage" });
    expect(text).toContain(strategyErrorText(t, "leverageAboveCeiling"));
    expect(text).not.toContain("{{");
  });
});

describe("isLiveView", () => {
  const base: StrategyLiveView = {
    botId: "b",
    enabled: false,
    halted: null,
    realQty: 0,
    entryPrice: 0,
    unrealizedUsdt: 0,
    stopPrice: null,
    lastSyncMs: 0,
    realizedGrossUsdt: 0,
    feesEstUsdt: 0,
    fills: 0,
    pilotCyclesLeft: 0,
    cycleFactor: 1,
    venue: "binance",
  };
  it("is real money when switched on or while a real position is held", () => {
    expect(isLiveView(base)).toBe(false);
    expect(isLiveView({ ...base, enabled: true })).toBe(true);
    expect(isLiveView({ ...base, realQty: -0.01 })).toBe(true);
    expect(isLiveView(null)).toBe(false);
  });
});

describe("first run", () => {
  const fresh = { acceptingNewCycles: false, cyclesDone: 0, openCycle: null, runState: "stopped" as const };
  it("a bot that never ran is told apart from one that ran (Start, not Resume)", () => {
    // New DCA / Grid bots are created stopped.
    expect(neverStarted(fresh)).toBe(true);
    expect(neverStarted({ ...fresh, cyclesDone: 3 })).toBe(false);
    expect(neverStarted({ ...fresh, openCycle: {} as never })).toBe(false);
  });
});
