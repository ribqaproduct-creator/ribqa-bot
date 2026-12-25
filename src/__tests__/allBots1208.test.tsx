// @vitest-environment jsdom
// Owner's TESTNET 0.4.0 review of All bots, 8 Dec 2026: three retired signal
// bots read "Capital allocated 300.00 USDT" with nothing open, and the five
// stopped book bots (Futures, Spot, Pump, TradingView "deneme", Pine) had no
// Delete; the bulk bar offered only "Stop selected (0 running)".
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import i18n from "@/i18n";
import type { BotConfig, BotDeskStatus, OpenPosition } from "@/lib/ipc/bot/bot";
import { SAMPLE_DESK, SAMPLE_DESK_CONTEXT, SAMPLE_DESK_STATUS, SAMPLE_FUTURES_CONFIG, SAMPLE_SPOT_CONFIG, SAMPLE_STRATEGY } from "@/dev/shot/shot.mock";
import { allBotRows, deletableRows, deleteBlockKey, signalCapitalAllocated } from "@/pages/Bots/botRows";
import { flushDelete, resetPendingDeletes } from "@/lib/softDelete";
import { BotsPage, HIDE_RETIRED_KEY } from "@/pages/Bots/BotsPage";
import { localizeError } from "@/lib/errorText";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
let host: HTMLDivElement | null = null;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(() => {
  localStorage.clear();
  window.location.hash = "#/bots";
});
afterEach(async () => {
  resetPendingDeletes();
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

const userCfg = (kind: "tradingview" | "pine", name: string): BotConfig =>
  ({
    ...SAMPLE_FUTURES_CONFIG,
    kind,
    capital: 50,
    mode: "live",
    live: false,
    [kind === "tradingview" ? "tv" : "pine"]: { name, budgetUsdt: 100, maxSizeUsdt: 50 },
  }) as unknown as BotConfig;

/** The owner's desk: everything stopped, nothing open, TV and Pine labelled Live. */
const ownerStatus: BotDeskStatus = {
  ...SAMPLE_DESK_STATUS,
  futures: { ...SAMPLE_FUTURES_CONFIG, capital: 100 },
  spot: { ...SAMPLE_SPOT_CONFIG, capital: 100 },
  pump: { ...SAMPLE_FUTURES_CONFIG, kind: "pump", capital: 100 },
  tradingview: userCfg("tradingview", "deneme"),
  pine: userCfg("pine", "Pine"),
  futuresRunning: false,
  spotRunning: false,
  pumpRunning: false,
  tradingviewRunning: false,
  pineRunning: false,
  openPositions: [],
  marks: [],
  atStop: [],
};

describe("Signal card: capital allocated", () => {
  it("retired signal bots with nothing open allocate nothing (was 300.00 USDT)", () => {
    const rows = allBotRows(ownerStatus).filter((r) => r.type === "signal");
    expect(rows).toHaveLength(3);
    expect(rows.reduce((s, r) => s + (r.capital ?? 0), 0)).toBe(300);
    expect(signalCapitalAllocated(rows)).toBe(0);
  });
});

describe("Delete for signal, TradingView and Pine bots", () => {
  it("the owner's five stopped bots with nothing open can all be deleted", () => {
    const rows = allBotRows(ownerStatus);
    expect(rows.map((r) => r.kind)).toEqual(["futures", "spot", "pump", "tradingview", "pine"]);
    expect(deletableRows(rows)).toHaveLength(5);
  });

  it("a running bot or one holding a position is refused with its reason", () => {
    expect(deleteBlockKey(true, 0, true)).toBe("botsList.delete.blockedRunning");
    expect(deleteBlockKey(false, 2, true)).toBe("botsList.delete.blockedPositions");
    expect(deleteBlockKey(false, 0, false)).toBe("botsList.delete.blockedNotConfigured");
    const pos = { botKind: "tradingview", signalId: "x" } as OpenPosition;
    const rows = allBotRows({ ...ownerStatus, pineRunning: true, openPositions: [pos] });
    expect(rows.find((r) => r.kind === "pine")?.deleteBlockKey).toBe("botsList.delete.blockedRunning");
    expect(rows.find((r) => r.kind === "tradingview")?.deleteBlockKey).toBe("botsList.delete.blockedPositions");
  });

  it("Rust's refusals read as sentences", () => {
    for (const code of ["deleteRunning", "deleteOpenPositions", "deleteEntryInFlight", "deleteExchangeOrders", "deleteCheckFailed"]) {
      expect(localizeError(code), code).not.toBe(code);
    }
  });

});

describe("All bots page: bulk bar and Hide retired bots", () => {
  const render = async (status: BotDeskStatus, remove = vi.fn(async () => [])) => {
    const ctx: DeskContextValue = { ...SAMPLE_DESK_CONTEXT, desk: { ...SAMPLE_DESK, status, remove }, strategy: { ...SAMPLE_STRATEGY, bots: [] } };
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () =>
      root!.render(
        <DeskContextProvider value={ctx}>
          <BotsPage />
        </DeskContextProvider>,
      ),
    );
    return remove;
  };
  const button = (label: RegExp) => [...host!.querySelectorAll("button")].find((b) => label.test(b.textContent ?? "")) as HTMLButtonElement | undefined;

  it("with all five selected: Stop is off (0 running); Delete selected (5) deletes with one click, Undo first", async () => {
    const remove = await render(ownerStatus);
    const selectAll = [...host!.querySelectorAll("label")].find((l) => l.textContent === "Select all")!.querySelector("input")!;
    await act(async () => selectAll.click());
    // It sits on the retired bots and takes those rows only; the others are ticked one by one.
    expect(button(/^Delete selected/)!.textContent).toBe("Delete selected (3)");
    for (const box of [...host!.querySelectorAll<HTMLInputElement>('tbody input[type="checkbox"]')].filter((b) => !b.checked)) await act(async () => box.click());
    expect(button(/^Stop selected/)?.disabled).toBe(true);
    const del = button(/^Delete selected/)!;
    // Two of the five are Live: the label says they go back to paper first.
    expect(del.textContent).toBe("Delete selected (5, 2 back to paper first)");
    expect(del.disabled).toBe(false);
    await act(async () => del.click());
    // No typed DELETE: the rows leave the list now, Rust is asked after the Undo window.
    expect(document.body.textContent).not.toContain("Delete 5 bots?");
    expect(host!.querySelectorAll('[data-control="delete"]')).toHaveLength(0);
    expect(remove).not.toHaveBeenCalled();
    await act(async () => {
      for (const k of ["futures", "spot", "pump", "tradingview", "pine"]) await flushDelete(k === "futures" || k === "spot" || k === "pump" ? `signal-${k}` : k);
    });
  });

  it("every row has Delete; Hide retired bots hides the three signal bots and is remembered", async () => {
    await render(ownerStatus);
    expect(host!.querySelectorAll('[data-control="delete"]')).toHaveLength(5);
    const hide = [...host!.querySelectorAll("label")].find((l) => l.textContent === "Hide retired bots (3)")!.querySelector("input")!;
    await act(async () => hide.click());
    expect(host!.querySelectorAll('[data-control="delete"]')).toHaveLength(2);
    expect(localStorage.getItem(HIDE_RETIRED_KEY)).toBe("1");
  });

  const typeLabels = () => {
    const group = [...host!.querySelectorAll(".ae-filter")].find((el) => el.querySelector(".ae-filter__label")?.textContent === "Type")!;
    return [...group.querySelectorAll(".ae-filter__text")].map((el) => el.textContent ?? "");
  };

  it("Type filter: Signal shows only while retired signal bots exist, labelled retired", async () => {
    await render(ownerStatus);
    expect(typeLabels()).toEqual(["Signal · retired", "TradingView", "Pine", "DCA", "Grid"]);
    await act(async () => root?.unmount());
    host?.remove();
    await render({ ...ownerStatus, futures: null, spot: null, pump: null });
    expect(typeLabels()).toEqual(["TradingView", "Pine", "DCA", "Grid"]);
  });

  it("a running bot with nothing open offers Stop and still Delete (stopped at the click, restarted on Undo)", async () => {
    await render({ ...ownerStatus, tradingviewRunning: true });
    const tv = [...host!.querySelectorAll("tr")].find((r) => r.textContent?.includes("deneme"))!;
    expect([...tv.querySelectorAll("[data-control]")].map((b) => b.textContent)).toEqual(["Stop", "Back to paper and delete"]);
  });
});
