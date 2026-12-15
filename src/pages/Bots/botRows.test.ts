import { describe, expect, it } from "vitest";
import type { BotConfig, BotDeskStatus } from "@/lib/ipc/bot/bot";
import { defaultSettings } from "@/lib/ipc/pine/pine.mock";
import { allBotRows, botRowName, legacySignalRows, pineBotRow, rowStatus, signalBotRows, tvBotRow } from "./botRows";

const status = (patch: Partial<BotDeskStatus> = {}): BotDeskStatus => ({
  liveTradingEnabled: false,
  binanceIsProduction: true,
  futures: null,
  spot: null,
  pump: null,
  futuresRunning: false,
  spotRunning: false,
  pumpRunning: false,
  openPositions: [],
  recentSkips: [],
  killSwitchTripped: false,
  btcRegime: "normal",
  ...patch,
});

// Signals were retired on 3 Nov 2026 (0.3.24): Rust never starts a signal bot again.
describe("retired signal bot rows", () => {
  it("every signal bot is retired: no Start, and its state says so", () => {
    const pumpConfig = { kind: "pump", exchangeId: "binance", capital: 100, leverage: 2, maxPositions: 1 } as BotConfig;
    const rows = signalBotRows(status({ pump: pumpConfig }));
    expect(rows.map((r) => r.kind)).toEqual(["futures", "spot", "pump"]);
    for (const r of rows) {
      expect(r.retired).toBe(true);
      expect(r.startBlockKey).toBe("signalsRetired.short");
    }
    const pump = rows.find((r) => r.kind === "pump")!;
    expect(rowStatus(pump).labelKey).toBe("botState.retired");
    expect(rowStatus(pump).reasonKey).toBe("signalsRetired.short");
  });

  it("a desk lists only the signal bots it saved or that still hold a position", () => {
    expect(legacySignalRows(status())).toEqual([]);
    const futures = { kind: "futures", exchangeId: "binance", capital: 20, leverage: 3, maxPositions: 3 } as BotConfig;
    expect(legacySignalRows(status({ futures })).map((r) => r.kind)).toEqual(["futures"]);
    const held = { botKind: "spot", live: false } as BotDeskStatus["openPositions"][number];
    expect(legacySignalRows(status({ openPositions: [held] })).map((r) => r.kind)).toEqual(["spot"]);
    expect(allBotRows(status()).length).toBe(0);
  });
});

// Rust refuses to start a bot whose capital is above the per-position cap,
// and nothing starts on a tripped daily stop: the row says why before anyone
// presses Start. The TradingView bot's capital is its budget.
describe("Start blocks on a bot that can still start", () => {
  const tvCfg = (budget: number): BotConfig => ({
    kind: "tradingview",
    exchangeId: "binance",
    maxPositions: 1,
    capital: budget,
    leverage: 3,
    tv: { name: "", budgetUsdt: budget, maxSizeUsdt: budget, maxOpensPerDay: 10, staleS: 30, priceGuardPct: 0.5, requirePrice: true },
  });

  it("the daily stop blocks the start", () => {
    expect(tvBotRow(status({ tradingview: tvCfg(20), killSwitchTripped: true })).startBlockKey).toBe("botsList.blocked.killSwitch");
  });

  it("above the cap it cannot be started from its row; at or under it, or with the cap unknown, nothing is blocked", () => {
    const over = tvBotRow(status({ tradingview: tvCfg(100) }), 20);
    expect(over.capitalAboveCap).toBe(true);
    expect(over.startBlockKey).toBe("botsList.blocked.capitalAboveCap");
    for (const [capital, cap] of [
      [20, 20],
      [100, null],
    ] as const) {
      const row = tvBotRow(status({ tradingview: tvCfg(capital) }), cap);
      expect(row.capitalAboveCap).toBe(false);
      expect(row.startBlockKey).toBeNull();
    }
  });
});

// Testnet run, 21 Oct: "Running 1 of 5" and the bot tables left the
// TradingView bot out while the header said "Live running: 1".
describe("the TradingView bot in every bot list and count", () => {
  const tv: BotConfig = {
    kind: "tradingview",
    exchangeId: "binance",
    maxPositions: 3,
    capital: 33.33,
    leverage: 3,
    mode: "live",
    live: true,
    tv: { name: "Trend", budgetUsdt: 100, maxSizeUsdt: 50, maxOpensPerDay: 10, staleS: 30, priceGuardPct: 0.5, requirePrice: true },
  };
  const pos = { botKind: "tradingview", live: true } as BotDeskStatus["openPositions"][number];

  it("is its own row: type, mode, state, open positions and Start / Stop", () => {
    const s = status({ tradingview: tv, tradingviewRunning: true, openPositions: [pos] });
    const row = tvBotRow(s);
    expect(row.id).toBe("tradingview");
    expect(row.type).toBe("tradingview");
    expect(row.running && row.live && row.armed).toBe(true);
    expect(row.openPositions).toBe(1);
    expect(rowStatus(row).labelKey).toBe("botState.running");
    // A Live one after a restart: Start says it needs LIVE.
    const idle = tvBotRow(status({ tradingview: { ...tv, live: false } }));
    expect(idle.startBlockKey).toBe("botsList.blocked.liveArm");
  });

  // Owner check, 21 Oct: the All bots row read "TradingView" and "Capital 200.00 USDT".
  it("carries its own name, its budget as capital and its max size per alert", () => {
    const t = ((k: string) => `t:${k}`) as unknown as Parameters<typeof botRowName>[0];
    const named = { ...tv, capital: 200, tv: { ...tv.tv!, name: "deneme", budgetUsdt: 1000, maxSizeUsdt: 200 } };
    const row = tvBotRow(status({ tradingview: named }));
    expect(botRowName(t, row)).toBe("deneme");
    expect(row.capital).toBe(1000);
    expect(row.maxSizeUsdt).toBe(200);
    // A blank name falls back to the kind's name; a signal bot keeps its kind's name and capital.
    const blank = tvBotRow(status({ tradingview: { ...named, tv: { ...named.tv, name: "  " } } }));
    expect(botRowName(t, blank)).toBe("t:bots.kind.tradingview");
    const futures = { kind: "futures", exchangeId: "binance", capital: 20, leverage: 3, maxPositions: 3 } as BotConfig;
    const sig = signalBotRows(status({ futures })).find((r) => r.kind === "futures")!;
    expect(botRowName(t, sig)).toBe("t:bots.kind.futures");
    expect(sig.capital).toBe(20);
    expect(sig.maxSizeUsdt).toBeNull();
  });

  it("counts with a saved signal bot once it exists", () => {
    const futures = { kind: "futures", exchangeId: "binance", capital: 20, leverage: 3, maxPositions: 3 } as BotConfig;
    const s = status({ futures, futuresRunning: false, tradingview: tv, tradingviewRunning: true });
    const rows = allBotRows(s);
    const configured = rows.filter((r) => r.config);
    expect(configured.map((r) => r.kind)).toEqual(["futures", "tradingview"]);
    expect(configured.filter((r) => r.running).length).toBe(1);
    expect(rows.filter((r) => r.live && r.running).map((r) => r.type)).toEqual(["tradingview"]);
    // Not made yet: no row, nothing counted.
    expect(allBotRows(status({ futures })).some((r) => r.kind === "tradingview")).toBe(false);
    expect(signalBotRows(s).some((r) => r.kind === "tradingview")).toBe(false);
  });
});

describe("the Pine bot's row", () => {
  it("is its own type with its budget and size per entry, and a row only once made", () => {
    const pine: BotConfig = { kind: "pine", exchangeId: "binance", maxPositions: 2, capital: 50, leverage: 3, pine: { ...defaultSettings(), name: "EMA", budgetUsdt: 100, maxSizeUsdt: 40 } };
    const row = pineBotRow(status({ pine, pineRunning: true }));
    expect(row).toMatchObject({ id: "pine", type: "pine", name: "EMA", capital: 100, maxSizeUsdt: 40, running: true });
    expect(allBotRows(status({ pine })).map((r) => r.kind)).toContain("pine");
    expect(allBotRows(status()).some((r) => r.kind === "pine")).toBe(false);
  });
});
