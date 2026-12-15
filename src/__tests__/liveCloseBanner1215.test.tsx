// @vitest-environment jsdom
/**
 * Mac TESTNET, 15 Dec 2026: "Stop and close position" on a Live DCA bot said
 * "Net +0.11 USDT" right after the close. That was the app's full-size
 * simulated cycle net; the exchange result (+0.06) came later with the sync.
 * A Live close now says no net figure; a Paper close keeps it.
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import { ControlMessageLine } from "@/components/BotControls/BotControls";
import { SAMPLE_DESK_CONTEXT, SAMPLE_STRATEGY, SAMPLE_STRATEGY_BOTS, SAMPLE_VAULT } from "@/dev/shot/shot.mock";
import i18n from "@/i18n";
import type { CycleRow, StrategyBotView, StrategyLiveView } from "@/lib/ipc/strategy/strategy";
import { clearControlMessages } from "@/lib/botControl";
import { resetPendingDeletes } from "@/lib/softDelete";
import { StrategyControls, useStrategyControls } from "@/pages/Bots/strategy/StrategyControls";
import { refreshStrategyLive } from "@/pages/Bots/strategy/useStrategyLive";

const ipc = vi.hoisted(() => ({
  liveViews: [] as unknown[],
  cycles: vi.fn(),
}));

vi.mock("@/lib/ipc/strategy/strategy", async (orig) => {
  const real = await orig<typeof import("@/lib/ipc/strategy/strategy")>();
  return { ...real, strategyLiveStatus: async () => ipc.liveViews, strategyCycles: ipc.cycles };
});

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
let host: HTMLDivElement | null = null;

const dca = SAMPLE_STRATEGY_BOTS[1];
const withCycle: StrategyBotView = { ...dca, acceptingNewCycles: false, runState: "stopped", openCycle: dca.openCycle };
const seq = dca.openCycle!.seq;

const closedCycle: CycleRow = {
  botId: dca.id,
  seq,
  openedAt: 1,
  closedAt: 2,
  exitReason: "manual",
  anchorPrice: 150,
  sizeFactor: 1,
  avgEntry: 150,
  maxNotional: 100,
  soFilled: 1,
  gridClosingFills: null,
  realizedQuote: 0.2,
  feesQuote: 0.09,
  fundingQuote: 0,
  pnlPctBudget: 0.01,
  maxAdversePct: null,
  fundingUnknown: false,
};

const liveView = (botId: string): StrategyLiveView =>
  ({ botId, enabled: true, armed: true, halted: null, realQty: 0.01, entryPrice: 0, unrealizedUsdt: 0, stopPrice: null, lastSyncMs: 0, realizedGrossUsdt: 0, feesEstUsdt: 0, fills: 0, pilotCyclesLeft: 0, cycleFactor: 1, venue: "binance" }) as StrategyLiveView;

function Harness({ view }: { view: StrategyBotView }) {
  const api = useStrategyControls();
  return (
    <>
      <StrategyControls view={view} api={api} size="sm" />
      <ControlMessageLine botId={view.id} />
      {api.dialog}
    </>
  );
}

const ctx = (): DeskContextValue => ({
  ...SAMPLE_DESK_CONTEXT,
  strategy: { ...SAMPLE_STRATEGY, act: vi.fn(async () => null) },
  vault: SAMPLE_VAULT,
});

const closeOnce = async () => {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(<DeskContextProvider value={ctx()}><Harness view={withCycle} /></DeskContextProvider>));
  const btn = host.querySelector<HTMLButtonElement>('[data-control="stopClose"]');
  expect(btn).not.toBeNull();
  await act(async () => btn!.click());
  await act(async () => new Promise((r) => setTimeout(r, 0)));
  return host.querySelector(`[data-testid="control-msg-${dca.id}"]`)?.textContent ?? "";
};

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(() => {
  ipc.liveViews = [];
  ipc.cycles.mockReset().mockResolvedValue([closedCycle]);
});
afterEach(async () => {
  resetPendingDeletes();
  clearControlMessages();
  await act(async () => root?.unmount());
  document.body.innerHTML = "";
  root = null;
  host = null;
});

describe("Stop and close position: the banner's net figure", () => {
  it("a Live bot's close says no simulated Net figure", async () => {
    ipc.liveViews = [liveView(dca.id)];
    await refreshStrategyLive();
    const text = await closeOnce();
    expect(text).toMatch(new RegExp(`^Cycle ${seq} closed at about .+; the bot is stopped\\.`));
    expect(text).toContain("The real position is closed on the exchange on the next pass");
    expect(text).not.toContain("Net ");
    expect(ipc.cycles).not.toHaveBeenCalled();
  });

  it("a Paper bot's close keeps the Net figure", async () => {
    await refreshStrategyLive();
    const text = await closeOnce();
    expect(text).toMatch(new RegExp(`^Cycle ${seq} closed at about .+; the bot is stopped\\.`));
    expect(text).toContain("Net +0.11 USDT.");
    expect(text).not.toContain("real position");
  });
});
