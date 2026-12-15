// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { activeNavItem, NAV_GROUPS } from "@/app/AppShell/navModel";
import { parseHash, ROUTES } from "@/app/router/routes";
import i18n from "@/i18n";
import type { OpenPosition } from "@/lib/ipc/bot/bot";
import { PositionsTable } from "@/pages/Positions/PositionsTable";

/**
 * v0.4 (owner, 3 Dec 2026): the Signals menu is gone. No Signals page, no
 * signal-bots page, no nav entry. What a desk saved before the retirement
 * stays reachable: a retired signal bot's detail page (#/bots/signal-*)
 * and its open positions, which can still be closed.
 */

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((query: string) =>
  ({ matches: false, media: query, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);

vi.mock("@/app/DeskProvider", () => ({
  useDeskContext: () => ({ desk: { loaded: true, status: { openPositions: [], marks: [] } } }),
}));

describe("the Signals menu is gone", () => {
  it("has no route", () => {
    const ids = ROUTES.map((r) => r.id as string);
    expect(ids).not.toContain("signals");
    expect(ids).not.toContain("signalBots");
    expect(ROUTES.some((r) => r.pattern === "/signals" || r.pattern === "/bots/signal")).toBe(false);
    expect(parseHash("#/signals").id).toBe("notFound");
    expect(parseHash("#/signals?id=s1").id).toBe("notFound");
  });

  it("has no nav entry", () => {
    const items = NAV_GROUPS.flatMap((g) => g.items);
    expect(items.some((i) => (i.id as string) === "signalBots" || i.path.startsWith("/signals") || i.path === "/bots/signal")).toBe(false);
  });

  it("a retired signal bot's page still opens, under All bots", () => {
    const r = parseHash("#/bots/signal-futures");
    expect(r.id).toBe("botDetail");
    expect(r.params.botId).toBe("signal-futures");
    expect(activeNavItem(r, null)).toBe("bots");
  });
});

function position(over: Partial<OpenPosition>): OpenPosition {
  return {
    signalId: "s-1042",
    botKind: "futures",
    exchangeId: "binance",
    symbol: "SOLUSDT",
    direction: "long",
    entry: 142.1,
    tp: 150,
    sl: 138,
    leverage: 3,
    capital: 20,
    openedAt: Date.now(),
    timeframe: null,
    signalEntry: 142.1,
    riskR: 4.1,
    plan: null,
    breakevenArmed: false,
    partialFraction: 0,
    partialPrice: null,
    horizonMs: 0,
    live: false,
    qty: 0,
    entryOrderId: null,
    stopAlgoId: null,
    tpAlgoId: null,
    stopAtBreakeven: false,
    unprotected: false,
    partialQty: 0,
    sizingMode: "fixed",
    riskPct: null,
    notionalUsdt: 60,
    effectiveLeverage: 3,
    riskCapped: false,
    tpTarget: "tp1",
    tpFallbackFrom: null,
    ...over,
  };
}

let root: Root | null = null;
let host: HTMLDivElement | null = null;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
afterEach(async () => {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

describe("a retired signal bot's open position", () => {
  it("is listed with its bot and can be closed", async () => {
    const onClose = vi.fn(() => Promise.resolve(null));
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () => root!.render(<PositionsTable positions={[position({})]} showBot onClose={onClose} />));
    for (const b of host.querySelectorAll<HTMLButtonElement>("button[aria-expanded]")) await act(async () => b.click());

    expect(host.textContent).toContain("SOLUSDT");
    expect(host.textContent).toContain(i18n.t("bots.kind.futures"));
    const close = [...host.querySelectorAll("button")].find((b) => b.textContent === i18n.t("account.close"));
    expect(close).toBeTruthy();
    await act(async () => close!.click());
    // A paper close asks for a click, no typed word.
    const confirm = document.querySelector<HTMLButtonElement>(".ae-dialog__confirm");
    expect(confirm).toBeTruthy();
    await act(async () => confirm!.click());
    expect(onClose).toHaveBeenCalledWith("s-1042", "futures");
  });
});
