// @vitest-environment jsdom
/**
 * Owner's 0.4.0 TESTNET findings, 14 Dec 2026. DCA Long Classic went Live
 * on BTCUSDT at 3x; the pilot mirrored 0.0011 BTC (about 52 USDT, -0.98)
 * of a simulated 878 USDT cycle (-16.21), but the screens showed the
 * simulated cycle as the bot's money, the Live panel said "3 cycles left at
 * 100%" before the cycle, the All bots summary's "cycles 0" (open) read
 * against the bot page's "Cycles 1" (closed), and a Live row folded its
 * State column away.
 */
import { act, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import i18n from "@/i18n";
import { SAMPLE_DESK, SAMPLE_DESK_CONTEXT, SAMPLE_DESK_STATUS, SAMPLE_STRATEGY, SAMPLE_STRATEGY_BOTS } from "@/dev/shot/shot.mock";
import type { OpenCycleView, StrategyBotView, StrategyLiveView } from "@/lib/ipc/strategy/strategy";
import { pilotLine } from "@/lib/strategyText";
import { droppedOrdersText, stopPlanText } from "@/pages/Bots/strategy/stopPlanLine";
import type { StopPlan } from "@/lib/ipc/strategy/strategy";
import { resetPendingDeletes } from "@/lib/softDelete";
import { BotsPage } from "@/pages/Bots/BotsPage";
import { realCycle, strategyBotMoney, totalOf } from "@/pages/Bots/botMoney";
import { useStrategyLive } from "@/pages/Bots/strategy/useStrategyLive";
import { PositionsPage } from "@/pages/Positions/PositionsPage";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
let host: HTMLDivElement | null = null;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(() => {
  localStorage.clear();
});
afterEach(async () => {
  resetPendingDeletes();
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

/** The owner's bot: the simulated cycle at full size. */
const ownerBot: StrategyBotView = {
  ...SAMPLE_STRATEGY_BOTS[1],
  id: "sb_owner",
  name: "DCA Long Classic",
  symbol: "BTCUSDT",
  leverage: 3,
  budget: 1000,
  realizedQuote: 4.1,
  equity: 1000 + 4.1 - 16.21,
  cyclesDone: 1,
  acceptingNewCycles: true,
  runState: "inCycle",
  openCycle: {
    ...(SAMPLE_STRATEGY_BOTS[0].openCycle as OpenCycleView),
    seq: 2,
    avgEntry: 47_732,
    signedQty: 0.0184,
    notional: 878.27,
    cashQuote: 0,
    unrealizedQuote: -16.21,
  },
};

/** Its mirror: 0.0011 BTC at 47,724 on the exchange, pilot ratio about 6%. */
const ownerLive: StrategyLiveView = {
  botId: "sb_owner",
  enabled: true,
  halted: null,
  realQty: 0.0011,
  entryPrice: 47_724,
  unrealizedUsdt: -0.98,
  stopPrice: 44_550,
  stopConfirmed: true,
  lastSyncMs: Date.now(),
  realizedGrossUsdt: 0,
  feesEstUsdt: 0.03,
  fills: 1,
  pilotCyclesLeft: 3,
  cycleFactor: 0.0598,
  venue: "binance",
  armed: true,
};

/** Publishes live views through the app-wide store, as the poll would. */
function LiveViews({ views }: { views: StrategyLiveView[] }) {
  const { setViews } = useStrategyLive();
  useEffect(() => setViews(views), [setViews, views]);
  return null;
}

const mount = async (node: React.ReactNode) => {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(node));
};

const deskWith = (bots: StrategyBotView[]): DeskContextValue => ({
  ...SAMPLE_DESK_CONTEXT,
  desk: { ...SAMPLE_DESK, status: { ...SAMPLE_DESK_STATUS, tradingview: null, pine: null, futures: null, spot: null, pump: null, openPositions: [] } },
  strategy: { ...SAMPLE_STRATEGY, bots },
});

describe("1. a Live bot's money is its real money, never the full-size simulation", () => {
  it("reads the real position for notional, entry and P&L", () => {
    const r = realCycle(ownerLive)!;
    expect(r.notional).toBeCloseTo(52.5, 1);
    expect(r.pnl).toBe(-0.98);
    expect(r.entry).toBe(47_724);
    expect(realCycle({ ...ownerLive, enabled: false, realQty: 0 })).toBeNull();
  });

  it("sums real open and real realized for a Live bot; a paper bot keeps its own view", () => {
    const live = strategyBotMoney(ownerBot, ownerLive);
    expect(live).toEqual({ open: 1, openPnl: -0.98, realized: -0.03 });
    expect(totalOf(live)).toBeCloseTo(-1.01, 9);
    expect(strategyBotMoney(ownerBot, null)).toEqual({ open: 1, openPnl: -16.21, realized: 4.1 });
  });

  it("a paper bot's total in the lists is the total on its own page: what the cycle already paid counts", () => {
    const bot = { ...ownerBot, equity: 1000 + 4.1 - 16.21 - 0.05, openCycle: { ...ownerBot.openCycle!, cashQuote: -0.05 } };
    expect(totalOf(strategyBotMoney(bot, null))).toBeCloseTo(bot.equity - bot.budget, 9);
  });

  it("the Positions Paper tab shows the real figures first, the simulated ones marked, and keeps the Live cycle out of the paper totals", async () => {
    window.location.hash = "#/positions";
    const paper = { ...SAMPLE_STRATEGY_BOTS[1], id: "sb_paper", openCycle: { ...(SAMPLE_STRATEGY_BOTS[0].openCycle as OpenCycleView), cashQuote: 0, unrealizedQuote: 2.5 } };
    await mount(
      <DeskContextProvider value={deskWith([ownerBot, paper])}>
        <LiveViews views={[ownerLive]} />
        <PositionsPage />
      </DeskContextProvider>,
    );
    const row = [...host!.querySelectorAll("tr")].find((tr) => tr.textContent?.includes("DCA Long Classic"))!;
    expect(row.textContent).toContain("-0.98");
    expect(row.textContent).toContain("full size -16.21");
    expect(row.textContent).toContain("(app's estimate)");
    // The headline is the real figure, the simulated one comes after it.
    expect(row.textContent!.indexOf("-0.98")).toBeLessThan(row.textContent!.indexOf("-16.21"));
    // Paper totals: the paper bot's +2.50 only, and a line saying why.
    const panel = [...host!.querySelectorAll(".ae-panel")].find((p) => p.querySelector(".ae-panel__title")?.textContent === "Totals");
    const totals = panel!.textContent!;
    expect(totals).toContain("+2.50");
    expect(totals).toContain("Live DCA and Grid bots are not in these totals");
    expect(totals).not.toContain("-16.21");
  });
});

describe("2. the pilot line never says 100% for a cycle the pilot will shrink", () => {
  const t = i18n.t.bind(i18n);
  it("before the mirror sizes the cycle it says the size is set when it opens", () => {
    const text = pilotLine(t, { pilotCyclesLeft: 3, cycleFactor: null }, "en-US");
    expect(text).toContain("cycles left: 3");
    expect(text).toContain("about 100 USDT");
    expect(text).not.toContain("%");
  });

  it("during the cycle it shows the cycle's own ratio", () => {
    expect(pilotLine(t, { pilotCyclesLeft: 3, cycleFactor: 0.0598 }, "en-US")).toContain("at 6% of the simulated size");
    expect(pilotLine(t, { pilotCyclesLeft: 1, cycleFactor: 0.5 }, "en-US")).toContain("at 50% of the simulated size");
    // owner testnet: a ratio of about 0.50% read "1%"
    expect(pilotLine(t, { pilotCyclesLeft: 3, cycleFactor: 0.00498 }, "en-US")).toContain("at 0.5% of the simulated size");
    expect(pilotLine(t, { pilotCyclesLeft: 3, cycleFactor: 0.063 }, "en-US")).toContain("at 6.3% of the simulated size");
    expect(pilotLine(t, { pilotCyclesLeft: 3, cycleFactor: 0.0004 }, "en-US")).toContain("at 0.04% of the simulated size");
    expect(pilotLine(t, { pilotCyclesLeft: 3, cycleFactor: 0.127 }, "en-US")).toContain("at 13% of the simulated size");
  });
});

describe("2b. the pilot count reads right for one cycle", () => {
  // owner testnet, 14 Dec 2026: "Pilot: 1 cycles left."
  const t = i18n.t.bind(i18n);
  afterEach(async () => {
    await i18n.changeLanguage("en");
  });
  it("en and de put the count after a label, so 1 needs no plural", async () => {
    expect(pilotLine(t, { pilotCyclesLeft: 1, cycleFactor: null }, "en-US")).toMatch(/^Pilot, cycles left: 1\./);
    expect(pilotLine(t, { pilotCyclesLeft: 1, cycleFactor: 0.005 }, "en-US")).toMatch(/^Pilot, cycles left: 1, at 0\.5% /);
    expect(t("bots.live.pilot", { count: 1, cap: "100" })).toMatch(/^Pilot, real entries left: 1,/);
    await i18n.changeLanguage("de");
    expect(pilotLine(t, { pilotCyclesLeft: 1, cycleFactor: null }, "de-DE")).toMatch(/^Pilotphase, verbleibende Zyklen: 1\./);
    expect(pilotLine(t, { pilotCyclesLeft: 1, cycleFactor: null }, "de-DE")).not.toContain("1 Zyklen");
  });
});

describe("3. All bots: the State column never folds; the summary says open cycles", () => {
  it("keeps State on a row whose controls leave no room, and the summary's count is of open cycles", async () => {
    window.location.hash = "#/bots";
    // A frame far too narrow: every column that may fold, folds.
    const cw = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientWidth");
    const sw = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollWidth");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 320 });
    Object.defineProperty(HTMLElement.prototype, "scrollWidth", { configurable: true, get: () => 5_000 });
    try {
      const closed = { ...ownerBot, openCycle: null, runState: "stopped" as const, acceptingNewCycles: false };
      await mount(
        <DeskContextProvider value={deskWith([closed])}>
          <LiveViews views={[{ ...ownerLive, realQty: 0, cycleFactor: null }]} />
          <BotsPage />
        </DeskContextProvider>,
      );
      const table = host!.querySelector("table[aria-label='Bots']") ?? host!.querySelector("table")!;
      const heads = [...table.querySelectorAll("thead th")].map((th) => th.textContent);
      expect(heads).toContain("State");
      // The result stays too (owner, 22 Dec 2026), and the pair under the name.
      expect(heads).toContain("Total (closed + open)");
      expect(table.querySelector("[data-testid=bot-pair]")).not.toBeNull();
      // Folding did happen: the open cycle's figure moved into the row detail.
      expect(heads).not.toContain("This cycle");
      expect(host!.textContent).toContain("open cycles 0");
    } finally {
      if (cw) Object.defineProperty(HTMLElement.prototype, "clientWidth", cw);
      if (sw) Object.defineProperty(HTMLElement.prototype, "scrollWidth", sw);
    }
  });
});

describe("4. an own stop inside the ladder drops the safety orders past it, as the leverage stop does", () => {
  // DCA Long Quick, SOLUSDT, 20x, 2 safety orders from 1.5%, own stop 1%:
  // Rust's plan (stop_rule_tests) is manual, 1%, 20% of margin, 2 -> 0.
  const plan: StopPlan = {
    source: "manual",
    marginPct: null,
    leverage: 20,
    stop: { distancePct: 1, marginLossPct: 20, cappedByLiquidation: false },
    ordersBefore: 2,
    ordersAfter: 0,
  };
  it("the summary names the own stop and says no safety order is left", () => {
    const t = i18n.t.bind(i18n);
    expect(stopPlanText(t, plan, false, "en-US")).toBe("Stop: 1% below the average entry · 20% of margin at 20× leverage (your own stop)");
    expect(droppedOrdersText(t, plan, "dca", false, "en-US")).toContain("0 safety orders: the stop at −1% comes before the first safety order");
  });
  it("the refusal text, where it still applies, says what is wrong and what to do", () => {
    expect(i18n.t("strategy.errors.slInsideLadder")).toContain("closer than the next safety order");
    expect(i18n.t("strategy.errors.slInsideLadder")).toContain("Widen the stop or lower Max safety orders");
  });
});
