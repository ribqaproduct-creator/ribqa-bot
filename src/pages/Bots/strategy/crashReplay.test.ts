import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import i18n from "@/i18n";
import type { CrashReplayDto } from "@/lib/ipc/strategy/backtest";
import type { StrategyConfig } from "@/lib/ipc/strategy/strategy";
import { crashBelowMinText, crashRows, crashSummaryText } from "./CrashReplay";
import { crashKey, crashStore, resetCrashStore } from "./crashReplayStore";

const t = i18n.t.bind(i18n);

beforeAll(async () => {
  await i18n.changeLanguage("en");
});

const cfg = {
  name: "Grid BTC",
  presetId: "grid-x",
  symbol: "BTCUSDT",
  market: "futures",
  budget: 500,
  leverage: 2,
  params: { kind: "grid", nGrids: 20, stopOutPct: 8 },
} as unknown as StrategyConfig;

const row = (net: number | null) => ({
  window: { rank: 1, fallFromMs: 0, fallToMs: 1, fallPct: -20, startMs: 0, endMs: 1 },
  result: {
    startMs: 0,
    endMs: 1,
    bars: 1,
    totalPnlPct: net,
    totalPnlQuote: net,
    maxDrawdownPct: net,
    liquidations: 0,
    closedCycles: 0,
    wins: 0,
    losses: 0,
    openAtEnd: false,
    stopFired: false,
    fundingMissingBars: 0,
  },
});

const refused = (error: string) => {
  const r = row(null);
  return { ...r, result: { ...r.result, error } };
};

const dto = (rows: ReturnType<typeof row>[], lost: number, minBudgetAtCrash: number | null = null): CrashReplayDto => ({
  symbol: "BTCUSDT",
  market: "futures",
  settingsHash: "x",
  historyFromMs: 0,
  historyToMs: 1,
  historyBars: 1,
  source: "datahub",
  coveragePct: 100,
  windowsAsked: 5,
  beforeMs: 3 * 86_400_000,
  afterMs: 4 * 86_400_000,
  lossLinePct: 10,
  rows,
  lostMoreThanLine: lost,
  minOrderSource: "symbol",
  minBudgetAtCrash,
});

describe("crash replay", () => {
  beforeEach(resetCrashStore);

  it("keys a replay by the settings, not the name, the template or the key order", () => {
    const renamed = { ...cfg, name: "Other", presetId: null } as StrategyConfig;
    const reordered = Object.fromEntries(Object.entries(cfg).reverse()) as unknown as StrategyConfig;
    expect(crashKey(renamed)).toBe(crashKey(cfg));
    expect(crashKey(reordered)).toBe(crashKey(cfg));
    expect(crashKey({ ...cfg, budget: 501 } as StrategyConfig)).not.toBe(crashKey(cfg));
    expect(crashStore.get(crashKey(cfg))).toBeNull();
  });

  it("states the windows that lost more than the line, with Rust's counts", () => {
    expect(crashSummaryText(t, dto([row(-12), row(-30), row(-4), row(2), row(-11)], 3), "en-US")).toBe(
      "Crash replay: 3 of 5 windows lost more than 10%",
    );
    expect(crashSummaryText(t, dto([row(-1), row(1)], 0), "en-US")).toBe("Crash replay: 0 of 2 windows lost more than 10%");
  });

  it("says when no window met the rule, never inventing one", () => {
    expect(crashSummaryText(t, dto([], 0), "en-US")).toBe("Crash replay: no window met the rule in the history served");
  });

  it("an unavailable history is reported as an error, not a result", async () => {
    // No Tauri here: the dev mock refuses honestly.
    await crashStore.run(cfg);
    const e = crashStore.get(crashKey(cfg));
    expect(e?.status).toBe("error");
  });

  it("folds windows refused for the budget into one line with the figure needed (8 Dec 2026)", () => {
    const below = refused("paperOrderBelowSymbolMin|55.00|78569.9");
    const all = dto([below, below, below], 0, 3050.12);
    expect(crashRows(all).ran).toHaveLength(0);
    expect(crashRows(all).belowMin).toBe(3);
    expect(crashSummaryText(t, all, "en-US")).toBe("Budget below the minimum at crash prices in 3 of 3 windows: needs 3,050.12 USDT");
    const some = dto([row(-12), below, row(2)], 1, 3050.12);
    expect(crashRows(some).ran).toHaveLength(2);
    expect(crashSummaryText(t, some, "en-US")).toBe("Crash replay: 1 of 2 windows lost more than 10%");
    expect(crashBelowMinText(t, some, "en-US")).toBe("Budget below the minimum at crash prices in 1 of 3 windows: needs 3,050.12 USDT");
    expect(crashBelowMinText(t, dto([below], 0, null), "en-US")).toBe("Budget below the minimum at crash prices in 1 of 1 windows");
    expect(crashBelowMinText(t, dto([row(1)], 0, 10), "en-US")).toBeNull();
  });

  it("keeps other refusals apart from the budget ones", () => {
    const split = crashRows(dto([refused("historyEmpty"), refused("paperOrderBelowSymbolMin|1|2"), row(3)], 0));
    expect(split.other).toHaveLength(1);
    expect(split.belowMin).toBe(1);
    expect(split.ran).toHaveLength(1);
  });
});
