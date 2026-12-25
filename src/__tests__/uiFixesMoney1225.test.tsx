// @vitest-environment jsdom
/**
 * UI audit of 25 Dec 2026, money part: which money a figure is about, and
 * answers that stay on screen.
 */
import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { alertTarget } from "@/app/alerts";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import { KillSwitchCard } from "@/components/Desk/Readouts";
import { LiveRunning } from "@/components/LiveMode/LiveRunning";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog/ConfirmDialog";
import { SAMPLE_DESK_CONTEXT, SAMPLE_LIVE_STATUS, SAMPLE_PNL, SAMPLE_STRATEGY_BOTS, SAMPLE_TRADES } from "@/dev/shot/shot.mock";
import i18n from "@/i18n";
import { cycleTotals, realHistoryCycles } from "@/lib/cycleResult";
import type { DailyStopView } from "@/lib/ipc/risk/dailyStop";
import type { RealCycle, StrategyLiveView } from "@/lib/ipc/strategy/strategy";
import { BotsSummary } from "@/pages/Bots/BotsSummary";
import { useStrategyLive } from "@/pages/Bots/strategy/useStrategyLive";
import { HistoryPage } from "@/pages/History/HistoryPage";
import { RiskSummary } from "@/pages/Risk/RiskSummary";

const ipc = vi.hoisted(() => ({ stopAll: vi.fn(), trades: vi.fn(), views: [] as unknown[] }));
vi.mock("@/lib/ipc/bot/bot", async (orig) => ({ ...(await orig<typeof import("@/lib/ipc/bot/bot")>()), liveStopAll: ipc.stopAll }));
vi.mock("@/lib/ipc/trades/trades", async (orig) => ({ ...(await orig<typeof import("@/lib/ipc/trades/trades")>()), tradesList: ipc.trades }));
vi.mock("@/lib/ipc/strategy/strategy", async (orig) => ({
  ...(await orig<typeof import("@/lib/ipc/strategy/strategy")>()),
  strategyLiveStatus: async () => ipc.views,
}));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((media: string) =>
  ({ matches: false, media, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);

const now = Date.now();
const cycle = (seq: number, over: Partial<RealCycle> = {}): RealCycle => ({
  seq,
  closed: true,
  lastFillMs: now,
  grossUsdt: 1.5,
  feesEstUsdt: 0.25,
  netUsdt: 1.25,
  maxNotionalUsdt: 100,
  fills: 2,
  sim: { closedAt: now - seq * 1000, exitReason: "tp", netUsdt: 777, pctBudget: 7 },
  ...over,
});
const LIVE_ID = SAMPLE_LIVE_STATUS[0].botId;
const withCycles = (cycles: RealCycle[]): StrategyLiveView[] => [{ ...SAMPLE_LIVE_STATUS[0], cycles }];

let root: Root | null = null;
let host: HTMLDivElement;
let setViews: (v: StrategyLiveView[]) => void = () => undefined;
function Views() {
  setViews = useStrategyLive().setViews;
  return null;
}
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 30))));
async function show(node: ReactNode, over: Partial<DeskContextValue> = {}, views: StrategyLiveView[] = []) {
  ipc.views = views;
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
  await rerender(node, over);
  await act(async () => setViews(views));
  await settle();
}
const rerender = (node: ReactNode, over: Partial<DeskContextValue> = {}) =>
  act(async () =>
    root!.render(
      <DeskContextProvider value={{ ...SAMPLE_DESK_CONTEXT, ...over }}>
        <Views />
        {node}
      </DeskContextProvider>,
    ),
  );
const button = (label: string, within: ParentNode = document.body) => [...within.querySelectorAll("button")].find((b) => b.textContent?.trim() === label);

beforeAll(() => i18n.changeLanguage("en"));
beforeEach(() => {
  ipc.stopAll.mockReset();
  ipc.trades.mockReset().mockResolvedValue([]);
  window.location.hash = "#/history";
});
afterEach(async () => {
  await act(async () => setViews([]));
  await act(async () => root?.unmount());
  host.remove();
  root = null;
});

describe("left before the daily stop", () => {
  const real: DailyStopView = { scope: "real", todayPnl: -4, limitPct: 5, balance: 200, limit: 10, room: 6 };

  it("shows the engine's room and names its scope, whatever History is set to", async () => {
    await show(<RiskSummary />, { dailyStop: { view: real, failed: false }, pnl: { ...SAMPLE_PNL, split: true, scope: "simulated" } });
    expect(host.textContent).toContain("Left before the daily stop (Real money)");
    expect(host.textContent).toContain("6.00 USDT");
    await rerender(<RiskSummary />, { dailyStop: { view: { ...real, scope: "simulated", room: 40 }, failed: false } });
    expect(host.textContent).toContain("Left before the daily stop (Paper)");
    expect(host.textContent).toContain("40.00 USDT");
  });

  it("no wallet yet or no answer: says so, never a number", async () => {
    await show(<RiskSummary />, { dailyStop: { view: { ...real, balance: null, limit: null, room: null }, failed: false } });
    expect(host.textContent).toContain("Waiting for the wallet balance");
    await rerender(<RiskSummary />, { dailyStop: { view: null, failed: true } });
    expect(host.textContent).toContain("The daily stop could not be read.");
  });

  it("the daily stop card says which trades count", async () => {
    await show(<KillSwitchCard />, { dailyStop: { view: real, failed: false } });
    expect(host.textContent).toContain("Counts real trades, against the wallet balance.");
    expect(host.textContent).toContain("Realized today (Real money)");
  });
});

describe("Stop all live", () => {
  async function stopAll() {
    await show(<LiveRunning />, {}, withCycles([]));
    await act(async () => host.querySelector<HTMLButtonElement>(".ae-header__scope")!.click());
    await act(async () => button(i18n.t("liveMode.header.stopAll"), host)!.click());
    const box = document.querySelector<HTMLElement>('[aria-modal="true"]')!;
    // A real press starts with mousedown, which used to close the menu.
    const confirm = box.querySelector<HTMLButtonElement>(".ae-dialog__confirm")!;
    await act(async () => {
      confirm.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
      confirm.click();
    });
    await settle();
  }

  it("keeps the failure on screen", async () => {
    ipc.stopAll.mockRejectedValue("storeWriteFailed");
    await stopAll();
    expect(host.querySelector('.ae-liverun__menu [role="alert"]')?.textContent).toBeTruthy();
    expect(document.querySelector('[aria-modal="true"]')).toBeNull();
  });

  it("keeps the result on screen", async () => {
    ipc.stopAll.mockResolvedValue({ signalStopped: 1, strategyStopped: 2 });
    await stopAll();
    expect(host.querySelector('.ae-liverun__menu [role="status"]')?.textContent).toBe(i18n.t("liveMode.header.stopped", { count: 3 }));
  });
});

describe("ConfirmDialog while its action runs", () => {
  it("Esc, the backdrop and Cancel do nothing until it is done", async () => {
    const cancel = vi.fn();
    const dialog = (busy: boolean) => <ConfirmDialog open title="Close" confirmLabel="Close now" busy={busy} onConfirm={() => undefined} onCancel={cancel} />;
    await show(dialog(true));
    const press = async () => {
      await act(async () => void document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })));
      await act(async () => document.querySelector<HTMLButtonElement>(".ae-dialog__scrim")!.click());
      await act(async () => button("Cancel")!.click());
    };
    await press();
    expect(cancel).not.toHaveBeenCalled();
    expect(button("Cancel")!.disabled).toBe(true);
    await rerender(dialog(false));
    await press();
    expect(cancel).toHaveBeenCalledTimes(3);
  });
});

describe("closed Live DCA/Grid cycles", () => {
  it("a deleted bot keeps its name, type and side in the real history", () => {
    const [view] = withCycles([cycle(1)]);
    const [row] = realHistoryCycles([{ ...view, botId: "sb_gone", label: { name: "DCA Short Wide", kind: "dca", side: "short" } }], []);
    expect(row).toMatchObject({ botName: "DCA Short Wide", kind: "dca", side: "short", archived: true });
  });

  it("are listed with their real result; unread ones have none and stay out of the total", () => {
    const rows = realHistoryCycles(withCycles([cycle(1), cycle(2, { closed: false }), cycle(3, { sim: null })]), SAMPLE_STRATEGY_BOTS);
    expect(rows.map((r) => [r.seq, r.net, r.real])).toEqual([
      [1, 1.25, true],
      [2, null, true],
    ]);
    expect(cycleTotals(rows, 0)).toMatchObject({ net: 1.25, pending: 1 });
  });

  it("the alert opens History on the scope of the row", () => {
    expect(alertTarget({ key: "cycleClosed", category: "dealClosed", scope: "real" })?.to).toBe("/history?scope=real");
    expect(alertTarget({ key: "dealClosed", category: "dealClosed" })?.to).toBe("/history");
  });

  it("History shows them under Real money, marked, and never the simulated figure", async () => {
    await show(<HistoryPage />, { pnl: { ...SAMPLE_PNL, split: true, scope: "real" } }, withCycles([cycle(1)]));
    expect(host.textContent).toContain("DCA/Grid cycles, real money");
    expect(host.textContent).toContain("+1.25");
    expect(host.textContent).not.toContain("777");
    const bot = SAMPLE_STRATEGY_BOTS.find((b) => b.id === LIVE_ID)!;
    expect(host.textContent).toContain(bot.name);
  });

  it("the exit filter reaches the cycles too", async () => {
    window.location.hash = "#/history?exit=sl";
    await show(<HistoryPage />, { pnl: { ...SAMPLE_PNL, split: true, scope: "real" } }, withCycles([cycle(1)]));
    expect(host.textContent).not.toContain("+1.25");
  });
});

describe("History scope and period", () => {
  it("drops the old rows at once when the scope changes", async () => {
    const real = { ...SAMPLE_TRADES[0], id: 900, symbol: "REALUSDT", live: true };
    ipc.trades.mockResolvedValue([SAMPLE_TRADES[1], real]);
    await show(<HistoryPage />, { pnl: { ...SAMPLE_PNL, split: true, scope: "simulated" } });
    expect(host.textContent).toContain("ADA");
    ipc.trades.mockReturnValue(new Promise(() => undefined));
    await rerender(<HistoryPage />, { pnl: { ...SAMPLE_PNL, split: true, scope: "real" } });
    expect(host.textContent).not.toContain("ADA");
  });

  it("names UTC as the period's time basis, like the chart's days", async () => {
    ipc.trades.mockResolvedValue(SAMPLE_TRADES);
    await show(<HistoryPage />);
    expect(host.textContent).toContain("Period (UTC)");
  });
});

describe("bot list totals", () => {
  it("real money is the headline and marked; the Paper bots' figure stands apart", async () => {
    await show(<BotsSummary scope="dca" />, {}, withCycles([cycle(1)]));
    expect(host.textContent).toContain("(real)");
    expect(host.textContent).toMatch(/Paper: [+−-]?[\d.,]+/);
  });

  it("without a Live bot the figures carry no real mark", async () => {
    await show(<BotsSummary scope="dca" />);
    expect(host.textContent).not.toContain("(real)");
  });
});
