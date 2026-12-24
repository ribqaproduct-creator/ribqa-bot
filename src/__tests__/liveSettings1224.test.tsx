// @vitest-environment jsdom
/**
 * Mac TESTNET, 24 Dec 2026 (0.4.1):
 * - the Summary card on the Settings tab of a bot on real money stayed on
 *   "Loading…", because only the form filled it and a Live bot has no form;
 * - "A verified trade key for the exchange" stayed ticked for a key Binance
 *   had just refused (-2015).
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import { SAMPLE_DESK_CONTEXT, SAMPLE_STRATEGY_BOTS } from "@/dev/shot/shot.mock";
import i18n from "@/i18n";
import type { StrategyLiveView } from "@/lib/ipc/strategy/strategy";
import { StrategyBotDetail } from "@/pages/Bots/strategy/StrategyBotDetail";
import { StrategyLivePanel } from "@/pages/Bots/strategy/StrategyLivePanel";
import { refreshStrategyLive } from "@/pages/Bots/strategy/useStrategyLive";

const ipc = vi.hoisted(() => ({ liveViews: [] as unknown[], preview: vi.fn(), account: vi.fn() }));
vi.mock("@/lib/ipc/strategy/strategy", async (orig) => {
  const real = await orig<typeof import("@/lib/ipc/strategy/strategy")>();
  ipc.preview.mockImplementation(real.strategyPreview);
  return { ...real, strategyLiveStatus: async () => ipc.liveViews, strategyPreview: ipc.preview };
});
vi.mock("@/lib/ipc/exchange/exchange", async (orig) => ({
  ...(await orig<typeof import("@/lib/ipc/exchange/exchange")>()),
  exchangeAccount: ipc.account,
}));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const dca = SAMPLE_STRATEGY_BOTS[1];
const live = { botId: dca.id, enabled: true, armed: true, halted: null, realQty: 0, entryPrice: 0, unrealizedUsdt: 0, stopPrice: null, lastSyncMs: 0, realizedGrossUsdt: 0, feesEstUsdt: 0, fills: 0, pilotCyclesLeft: 0, cycleFactor: 1, venue: "binance" } as StrategyLiveView;
const key = { exchangeId: "binance", label: "main", permission: "tradeOnly", hasPassphrase: false, addedAt: 1, updatedAt: null };
const ctx = { ...SAMPLE_DESK_CONTEXT, vault: { ...SAMPLE_DESK_CONTEXT.vault, credentials: [key] } } as DeskContextValue;

let root: Root | null = null;
let host: HTMLDivElement;
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 60))));
async function show(node: React.ReactNode) {
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
  await act(async () => root!.render(<DeskContextProvider value={ctx}>{node}</DeskContextProvider>));
  await act(async () => void (await refreshStrategyLive()));
  await settle();
}

beforeAll(() => i18n.changeLanguage("en"));
beforeEach(() => {
  ipc.liveViews = [];
  ipc.account.mockReset().mockResolvedValue({ positions: [] });
  ipc.preview.mockClear();
});
afterEach(async () => {
  await act(async () => root?.unmount());
  host.remove();
  window.location.hash = "";
});

describe("Settings tab of a bot on real money", () => {
  it("fills the Summary card although there is no form", async () => {
    ipc.liveViews = [live];
    window.location.hash = `#/bots/${dca.id}?tab=settings`;
    await show(<StrategyBotDetail view={dca} />);
    expect(host.textContent).toContain(i18n.t("strategy.errors.liveEditLocked"));
    expect(ipc.preview).toHaveBeenCalledWith(expect.objectContaining({ symbol: dca.symbol }), null, dca.id);
    expect(host.textContent).toContain(i18n.t("strategy.preview.requiredCapital"));
    expect(host.textContent).not.toContain(i18n.t("workspace.loading"));
  });

  it("says why when the figures cannot be read", async () => {
    ipc.liveViews = [live];
    ipc.preview.mockRejectedValueOnce("priceUnavailable");
    window.location.hash = `#/bots/${dca.id}?tab=settings`;
    await show(<StrategyBotDetail view={dca} />);
    expect(host.textContent).not.toContain(i18n.t("workspace.loading"));
  });
});

describe("the key row before real money", () => {
  const row = (text: string) => [...host.querySelectorAll(".ae-reqlist li")].find((li) => li.textContent?.includes(text));
  const verified = "A verified trade key for the exchange";

  it("is ticked while the exchange accepts the key, and when it cannot be reached", async () => {
    await show(<StrategyLivePanel view={dca} config={null} />);
    expect(row(verified)?.getAttribute("data-ok")).toBe("true");
    ipc.account.mockRejectedValue("binanceUnreachable");
    await act(async () => void window.dispatchEvent(new Event("focus")));
    await settle();
    expect(row(verified)?.getAttribute("data-ok")).toBe("true");
  });

  it("is not met once the exchange refuses the key, and recovers by itself", async () => {
    ipc.account.mockRejectedValue('binanceKeyRejected|key "main" · -2015: Invalid API-key');
    await show(<StrategyLivePanel view={dca} config={null} />);
    expect(row(verified)).toBeUndefined();
    expect(row("Binance rejected the key")?.getAttribute("data-ok")).toBe("false");
    ipc.account.mockResolvedValue({ positions: [] });
    await act(async () => void window.dispatchEvent(new Event("focus")));
    await settle();
    expect(row(verified)?.getAttribute("data-ok")).toBe("true");
  });
});
