// @vitest-environment jsdom
/**
 * Owner's TESTNET, 14 Dec 2026: a Live DCA bot (SOLUSDT 20x, pilot) closed
 * its cycle at take profit and the cycle simply left Positions; nothing said
 * that it won or how much. A closed cycle now carries its result everywhere
 * the user looks: the Log line, the bot's State panel, the bot list, a
 * "Closed today" line under the open cycles and the alert. A Live bot's
 * figure is the real one from the exchange fills (fees estimated), with the
 * app's full-size simulation after it, never in its place.
 */
import { act, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import { deriveAlerts } from "@/app/alerts";
import i18n from "@/i18n";
import { setTestnetWording } from "@/i18n/testnetWording";
import { SAMPLE_DESK, SAMPLE_DESK_CONTEXT, SAMPLE_DESK_STATUS, SAMPLE_STRATEGY, SAMPLE_STRATEGY_BOTS } from "@/dev/shot/shot.mock";
import type { ClosedCycleRow, RealCycle, StrategyBotView, StrategyLiveView } from "@/lib/ipc/strategy/strategy";
import { closedToday } from "@/lib/cycleResult";
import { strategyNoteText } from "@/lib/strategyText";
import { utcDayStart } from "@/lib/tradeStats";
import { resetPendingDeletes } from "@/lib/softDelete";
import { BotsPage } from "@/pages/Bots/BotsPage";
import { StrategyBotDetail } from "@/pages/Bots/strategy/StrategyBotDetail";
import { useStrategyLive } from "@/pages/Bots/strategy/useStrategyLive";
import { PositionsPage } from "@/pages/Positions/PositionsPage";

/** One closed simulated cycle for the Cycles tab: +8.73 at full size. */
vi.mock("@/lib/ipc/strategy/strategy", async (orig) => ({
  ...(await orig<typeof import("@/lib/ipc/strategy/strategy")>()),
  strategyDetail: async () => null,
  strategyStats: async () => null,
  strategyCycles: async (id: string) => [
    { botId: id, seq: 1, openedAt: Date.now() - 3_600_000, closedAt: Date.now() - 60_000, exitReason: "tp", anchorPrice: 100, sizeFactor: 1, avgEntry: 100, maxNotional: 800, soFilled: 0, gridClosingFills: null, realizedQuote: 9, feesQuote: 0.27, fundingQuote: 0, pnlPctBudget: 0.873, maxAdversePct: 0, fundingUnknown: false },
  ],
}));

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
  setTestnetWording(false);
  resetPendingDeletes();
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

const t = i18n.t.bind(i18n);
const NOW = Date.now();
/** Earlier today (never before the UTC day start). */
const today = (agoMs: number) => Math.max(utcDayStart(NOW), NOW - agoMs);

/** The owner's Live pilot bot, flat after its first cycle. */
const liveBot: StrategyBotView = {
  ...SAMPLE_STRATEGY_BOTS[1],
  id: "sb_live",
  name: "DCA SOL Live",
  symbol: "SOLUSDT",
  leverage: 20,
  budget: 1000,
  cyclesDone: 1,
  openCycle: null,
  runState: "armed",
  acceptingNewCycles: true,
  lastNote: null,
};
const paperBot: StrategyBotView = { ...liveBot, id: "sb_paper", name: "DCA SOL Paper", cyclesDone: 4 };

/** Cycle 1 at take profit: +0.48 real after the fee estimate, +8.73 simulated at full size. */
const tpCycle: RealCycle = {
  seq: 1,
  closed: true,
  lastFillMs: today(60_000),
  grossUsdt: 0.53,
  feesEstUsdt: 0.05,
  netUsdt: 0.48,
  maxNotionalUsdt: 100,
  fills: 2,
  sim: { closedAt: today(60_000), exitReason: "tp", netUsdt: 8.73, pctBudget: 0.873 },
};
/** Cycle 2 at the stop: -1.20 real, -20.10 simulated. */
const slCycle: RealCycle = {
  ...tpCycle,
  seq: 2,
  grossUsdt: -1.15,
  netUsdt: -1.2,
  sim: { closedAt: today(30_000), exitReason: "sl", netUsdt: -20.1, pctBudget: -2.01 },
};

const liveView = (cycles: RealCycle[]): StrategyLiveView => ({
  botId: "sb_live",
  enabled: true,
  halted: null,
  realQty: 0,
  entryPrice: 0,
  unrealizedUsdt: 0,
  stopPrice: null,
  lastSyncMs: NOW,
  realizedGrossUsdt: cycles.filter((c) => c.closed).reduce((n, c) => n + c.grossUsdt, 0),
  feesEstUsdt: cycles.reduce((n, c) => n + c.feesEstUsdt, 0),
  fills: cycles.reduce((n, c) => n + c.fills, 0),
  cycles,
  pilotCyclesLeft: 2,
  cycleFactor: null,
  venue: "binance",
  armed: true,
});

const paperRow = (over: Partial<ClosedCycleRow> = {}): ClosedCycleRow => ({
  botId: "sb_paper",
  botName: "DCA SOL Paper",
  kind: "dca",
  market: "futures",
  symbol: "SOLUSDT",
  side: "long",
  seq: 4,
  openedAt: today(3_600_000),
  closedAt: today(120_000),
  exitReason: "tp",
  pnlQuote: 2,
  pnlPctBudget: 0.2,
  archived: false,
  ...over,
});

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

const deskWith = (bots: StrategyBotView[], recent: ClosedCycleRow[]): DeskContextValue => ({
  ...SAMPLE_DESK_CONTEXT,
  desk: { ...SAMPLE_DESK, status: { ...SAMPLE_DESK_STATUS, tradingview: null, pine: null, futures: null, spot: null, pump: null, openPositions: [] } },
  strategy: {
    ...SAMPLE_STRATEGY,
    bots,
    // strategy_pnl leaves Live bots out: only the paper bot's cycles.
    pnl: { totals: { cycles: recent.length, netQuote: 0, todayCycles: recent.length, todayQuote: recent.reduce((n, r) => n + r.pnlQuote, 0) }, recent },
  },
});

describe("1. the Log line of a closed cycle says what it made", () => {
  it("a Paper cycle: its result after fees, and the % of budget", () => {
    const text = strategyNoteText(t, { key: "cycleClosed", detail: "tp|3|0.52|0.052", atMs: NOW });
    expect(text).toBe("Cycle #3 closed (Take profit): +0.52 USDT (+0.05% of budget), fees included");
  });

  it("a Live cycle: the real result first, the full-size simulation after it and named as the app's", () => {
    const ctx = { liveNow: true, live: liveView([tpCycle]) };
    const text = strategyNoteText(t, { key: "cycleClosed", detail: "tp|1|8.73|0.873", atMs: NOW }, ctx);
    expect(text).toBe("Cycle #1 closed (Take profit): +0.48 USDT (real), fees estimated · app's full-size simulation +8.73 USDT");
    expect(text.indexOf("+0.48")).toBeLessThan(text.indexOf("+8.73"));
  });

  it("a Live loss at the stop is shown the same way", () => {
    const ctx = { liveNow: true, live: liveView([tpCycle, slCycle]) };
    const text = strategyNoteText(t, { key: "cycleClosed", detail: "sl|2|-20.1|-2.01", atMs: NOW }, ctx);
    expect(text).toContain("(Stop loss)");
    expect(text).toMatch(/[-−]1\.20 USDT \(real\), fees estimated/);
    expect(text).toMatch(/app's full-size simulation [-−]20\.10 USDT/);
  });

  it("before the exchange close is read back: pending sync, and no simulated figure called real", () => {
    const ctx = { liveNow: true, live: liveView([{ ...tpCycle, seq: 3, closed: false, sim: null }]) };
    const text = strategyNoteText(t, { key: "cycleClosed", detail: "tp|3|8.73|0.873", atMs: NOW }, ctx);
    expect(text).toBe("Cycle #3 closed (Take profit): exchange result pending sync · app's full-size simulation +8.73 USDT");
    expect(text).not.toContain("(real)");
    // A Live cycle the mirror never traded, long after its close: said so.
    const none = strategyNoteText(t, { key: "cycleClosed", detail: "manual|4|1|0.1", atMs: NOW - 3_600_000 }, { liveNow: true, live: liveView([]) });
    expect(none).toContain("no exchange order in this cycle");
  });

  it("a note from before 0.4.0 (reason only) keeps its plain line", () => {
    expect(strategyNoteText(t, { key: "cycleClosed", detail: "tp", atMs: NOW })).toBe("Cycle closed: Take profit");
  });

  it("the TESTNET build says testnet, not real", () => {
    setTestnetWording(true);
    const text = strategyNoteText(t, { key: "cycleClosed", detail: "tp|1|8.73|0.873", atMs: NOW }, { liveNow: true, live: liveView([tpCycle]) });
    expect(text).toContain("+0.48 USDT (testnet)");
    expect(text).not.toMatch(/\breal\b/i);
  });
});

describe("2. the bot's State panel and the bot list show the last closed cycle", () => {
  it("State: a Live bot's real result, the simulation marked, which cycle, why and when", async () => {
    window.location.hash = "#/bots/sb_live";
    await mount(
      <DeskContextProvider value={deskWith([liveBot], [])}>
        <LiveViews views={[liveView([tpCycle])]} />
        <StrategyBotDetail view={liveBot} />
      </DeskContextProvider>,
    );
    const row = [...host!.querySelectorAll(".ae-facts__row")].find((r) => r.querySelector("dt")?.textContent === "Last closed cycle")!;
    const value = row.querySelector("dd")!;
    expect(value.textContent).toContain("+0.48 USDT (real), fees estimated · app's full-size simulation +8.73 USDT · #1 · Take profit");
    expect(value.getAttribute("data-tone")).toBe("up");
  });

  it("Cycles tab: a Live bot's simulated P&L is named so, its real result has its own column", async () => {
    window.location.hash = "#/bots/sb_live?tab=cycles";
    const cw = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientWidth");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 4_000 });
    try {
      await mount(
        <DeskContextProvider value={deskWith([liveBot], [])}>
          <LiveViews views={[liveView([tpCycle])]} />
          <StrategyBotDetail view={liveBot} />
        </DeskContextProvider>,
      );
      await act(async () => new Promise((r) => setTimeout(r, 400)));
    } finally {
      if (cw) Object.defineProperty(HTMLElement.prototype, "clientWidth", cw);
      else delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
    }
    const heads = [...host!.querySelectorAll("th")].map((h) => h.textContent);
    expect(heads).toContain("P&L USDT (app's estimate)");
    expect(heads).toContain("P&L USDT (real)");
    expect(host!.textContent).toContain("+0.48");
    expect(heads).not.toContain("P&L USDT");
    expect(host!.querySelector("[data-testid=sim-note]")?.textContent).toContain("The app's estimate");
  });

  it("State: a Paper bot's loss, with its share of the budget", async () => {
    window.location.hash = "#/bots/sb_paper";
    await mount(
      <DeskContextProvider value={deskWith([paperBot], [paperRow({ exitReason: "sl", pnlQuote: -3.1, pnlPctBudget: -0.31 })])}>
        <LiveViews views={[]} />
        <StrategyBotDetail view={paperBot} />
      </DeskContextProvider>,
    );
    const row = [...host!.querySelectorAll(".ae-facts__row")].find((r) => r.querySelector("dt")?.textContent === "Last closed cycle")!;
    const value = row.querySelector("dd")!;
    expect(value.textContent).toMatch(/[-−]3\.10 USDT \([-−]0\.31% of budget\), fees included · #4 · Stop loss/);
    expect(value.getAttribute("data-tone")).toBe("down");
  });

  it("the list's Cycles cell: last result, real for the Live bot", async () => {
    window.location.hash = "#/bots";
    // A wide window: the low-priority Cycles column is shown, not folded.
    const cw = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientWidth");
    Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 4_000 });
    try {
      await mount(
        <DeskContextProvider value={deskWith([liveBot, paperBot], [paperRow()])}>
          <LiveViews views={[liveView([tpCycle])]} />
          <BotsPage />
        </DeskContextProvider>,
      );
    } finally {
      if (cw) Object.defineProperty(HTMLElement.prototype, "clientWidth", cw);
    }
    const cells = [...host!.querySelectorAll(".ae-lastcell")].map((c) => c.textContent);
    expect(cells).toContain("last +0.48 (real)");
    expect(cells).toContain("last +2.00");
    expect(cells.join(" ")).not.toContain("8.73");
    const live = [...host!.querySelectorAll(".ae-lastcell")].find((c) => c.textContent === "last +0.48 (real)")!;
    expect(live.getAttribute("title")).toContain("Cycle #1 closed (Take profit)");
  });
});

describe("3. Positions: a closed cycle does not vanish silently", () => {
  it("under the open cycles: closed today, Paper and Live apart, the newest result and a link to History", async () => {
    window.location.hash = "#/positions";
    await mount(
      <DeskContextProvider value={deskWith([liveBot, paperBot], [paperRow()])}>
        <LiveViews views={[liveView([tpCycle])]} />
        <PositionsPage />
      </DeskContextProvider>,
    );
    const box = host!.querySelector("[data-testid='closed-today']")!;
    const text = box.textContent!;
    expect(text).toContain("Closed today");
    expect(text).toContain("Paper cycles: 1, +2.00 USDT");
    expect(text).toContain("Live cycles: 1, +0.48 USDT (real), fees estimated");
    // The Live cycle's simulated figure is named as such, never summed.
    expect(text).toContain("Last: DCA SOL Live · Cycle #1 closed (Take profit): +0.48 USDT (real)");
    expect(text).not.toContain("+10.73");
    expect(box.querySelector("a")?.getAttribute("href")).toContain("/history");
  });

  it("nothing closed today: no line", async () => {
    window.location.hash = "#/positions";
    await mount(
      <DeskContextProvider value={deskWith([paperBot], [paperRow({ closedAt: utcDayStart(NOW) - 60_000 })])}>
        <LiveViews views={[]} />
        <PositionsPage />
      </DeskContextProvider>,
    );
    expect(host!.querySelector("[data-testid='closed-today']")).toBeNull();
  });

  it("the summary counts a Live cycle still syncing apart, with no money", () => {
    const s = closedToday([paperRow()], [liveView([tpCycle, { ...slCycle, closed: false }])], new Set(["sb_live"]), NOW);
    expect(s.paper).toEqual({ count: 1, net: 2 });
    expect(s.live).toEqual({ count: 1, net: 0.48, pending: 1, settled: false });
    // A row of a Live bot in the paper list is never counted as paper money.
    const mixed = closedToday([paperRow({ botId: "sb_live", seq: 1, pnlQuote: 8.73 })], [liveView([tpCycle])], new Set(["sb_live"]), NOW);
    expect(mixed.paper.count).toBe(0);
  });
});

describe("4. the alert says what the day's closed cycles made", () => {
  it("counts the Live cycle and gives Paper and Live results apart", () => {
    const ctx = deskWith([liveBot, paperBot], [paperRow()]);
    const alert = deriveAlerts(ctx, t, null, NOW, [liveView([tpCycle, slCycle])]).find((a) => a.key === "cycleClosed")!;
    expect(alert.count).toBe(3);
    expect(alert.detail).toContain("Paper cycles: 1, +2.00 USDT");
    expect(alert.detail).toMatch(/Live cycles: 2, [-−]0\.72 USDT \(real\), fees estimated/);
  });

  it("says estimated only while a cycle still is", () => {
    const settled = { feesReal: true, fundingUsdt: -0.01 };
    const views = (second: Partial<RealCycle>) => [liveView([{ ...tpCycle, ...settled }, { ...slCycle, ...second }])];
    const detail = (v: StrategyLiveView[]) => deriveAlerts(deskWith([liveBot], []), t, null, NOW, v).find((a) => a.key === "cycleClosed")!.detail;
    expect(detail(views(settled))).toContain("(real), after fees and funding");
    expect(detail(views({}))).toContain("(real), fees estimated");
  });
});
