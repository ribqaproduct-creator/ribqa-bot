import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { strategyLiveRows } from "@/pages/Positions/StrategyLivePositions";
import { waitingText } from "@/lib/strategyText";
import type { StrategyBotView, StrategyLiveView } from "@/lib/ipc/strategy/strategy";

const t = ((k: string, o?: Record<string, unknown>) => (o ? `${k} ${JSON.stringify(o)}` : k)) as unknown as TFunction;

describe("10 Dec testnet round", () => {
  it("bot positions on the exchange include a Live DCA bot holding a real position", () => {
    const views = [
      { botId: "a", realQty: 0.002 },
      { botId: "b", realQty: 0 },
    ] as StrategyLiveView[];
    const bots = [{ id: "a", name: "DCA BTCUSDT #1", symbol: "BTCUSDT" }] as StrategyBotView[];
    const rows = strategyLiveRows(views, bots);
    expect(rows.map((r) => [r.view.botId, r.bot?.name])).toEqual([["a", "DCA BTCUSDT #1"]]);
  });

  it("waiting names the engine's own condition and time", () => {
    expect(waitingText(t, null, "en-US")).toBeNull();
    expect(waitingText(t, { reason: "nextBar", atMs: 1_765_000_020_000, price: null, direction: null }, "en-US")).toMatch(/^strategy\.waiting\.nextBar /);
    expect(waitingText(t, { reason: "priceCross", atMs: 1, price: 90000, direction: "down" }, "en-US")).toMatch(/^strategy\.waiting\.priceCrossDown .*90,000/);
  });
});
