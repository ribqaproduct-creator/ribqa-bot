// @vitest-environment jsdom
// Owner decision 13 Dec 2026: a stop-loss exit pauses the bot. Its state
// reads "Paused after stop-loss", the bot page says which cycle stopped, at
// what price, when and for how much, and Resume is one click.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import * as mock from "@/lib/ipc/strategy/strategy.mock";
import type { StopPause, StrategyBotView, StrategyConfig } from "@/lib/ipc/strategy/strategy";
import { runStateText } from "@/lib/strategyText";
import { StopPauseBanner, stopPauseText } from "@/pages/Bots/strategy/StopPauseBanner";
import { strategyButtons, strategyControlState } from "@/pages/Bots/strategy/StrategyControls";
import { fitOrders } from "@/pages/Bots/strategy/budgetFloor";
import type { BudgetFloor, StrategyLiveView } from "@/lib/ipc/strategy/strategy";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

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

const pause: StopPause = { atMs: Date.UTC(2026, 11, 13, 9, 30), exit: "sl", seq: 4, price: 61234.5, pnlQuote: -48.2 };

async function pausedView(): Promise<StrategyBotView> {
  const cfg = await mock.defaults("dca", "binance", "BTCUSDT");
  const v = await mock.create(cfg);
  return { ...v, runState: "stopped", acceptingNewCycles: false, cyclesDone: 4, stopPause: pause };
}

describe("pause after a stop-loss exit", () => {
  it("names the state and the stop", async () => {
    const t = i18n.t.bind(i18n);
    const v = await pausedView();
    expect(runStateText(t, v)).toBe("Paused after stop-loss");
    expect(runStateText(t, { ...v, stopPause: null })).toBe("Stopped");
    const text = stopPauseText(t, pause, "en-US");
    expect(text).toContain("(Stop loss)");
    expect(text).toContain("cycle #4");
    expect(text).toContain("closed at 61,235");
    expect(text).toContain("-48.20 USDT");
    expect(text).toContain("press Resume");
    expect(stopPauseText(t, { ...pause, price: null, exit: "stop" }, "en-US")).toContain("(Grid stop): cycle #4 closed");
    expect(text).not.toMatch(/safe|optimal/i);
  });

  it("shows one Resume button that starts the bot", async () => {
    const v = await pausedView();
    const onResume = vi.fn();
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () => root!.render(<StopPauseBanner view={v} busy={false} onResume={onResume} />));
    const buttons = host.querySelectorAll("button");
    expect(buttons).toHaveLength(1);
    expect(buttons[0].textContent).toBe("Resume");
    await act(async () => buttons[0].click());
    expect(onResume).toHaveBeenCalledOnce();
  });

  it("is gone once the bot runs again", async () => {
    const v = await pausedView();
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () => root!.render(<StopPauseBanner view={{ ...v, runState: "armed" }} busy={false} onResume={() => {}} />));
    expect(host.textContent).toBe("");
  });
});

describe("pause after a stop-loss with the bot controls (merge of v04-stops into v04-integration)", () => {
  it("the state chip reads Paused after stop-loss and the control is Resume", async () => {
    const t = i18n.t.bind(i18n);
    const v = await pausedView();
    expect(strategyControlState(t, v, null)).toEqual({ kind: "needsSetup", label: "Paused after stop-loss" });
    expect(strategyControlState(t, { ...v, stopPause: null }, null).label).toBe("Stopped");
    const labels = strategyButtons(t, v, null, () => {}, false).map((b) => b.label);
    expect(labels).toContain("Resume");
    // A Live bot not armed this session: still "Paused after stop-loss", Resume arms first.
    const live = { enabled: true, armed: false, halted: null } as unknown as StrategyLiveView;
    expect(strategyControlState(t, v, live).label).toBe("Paused after stop-loss");
    expect(strategyButtons(t, v, live, () => {}, false).map((b) => b.label)).toContain("Arm and resume");
  });

  it("the banner's Resume says Arm and resume for an unarmed Live bot and is disabled while busy", async () => {
    const v = await pausedView();
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () => root!.render(<StopPauseBanner view={v} busy arm onResume={() => {}} />));
    const b = host.querySelector("button")!;
    expect(b.textContent).toBe("Arm and resume");
    expect(b.disabled).toBe(true);
  });
});

describe("budget fit after the stop rule trimmed the safety orders", () => {
  // Rust's floor counts the ladder that runs: rule L keeps at most 4 safety orders here.
  const KEPT = 4;
  const floorOf = async (c: StrategyConfig): Promise<BudgetFloor> => {
    const so = c.params.kind === "dca" ? Math.min(c.params.maxSo, KEPT) : 0;
    return { minBudget: 50 + so * 25, orders: 1 + so, minOrder: 5, symbolRules: "notApplicable", symbolMinOrder: null, symbolMinPrice: null, liveMinBudget: null, paperMinOrder: null, paperMinBudget: null } as BudgetFloor;
  };

  it("counts down from the orders the stop left, and Revert keeps the configured count", async () => {
    const cfg = await mock.defaults("dca", "binance", "BTCUSDT");
    const eight = { ...cfg, params: { ...cfg.params, maxSo: 8 } } as StrategyConfig;
    const r = await fitOrders(eight, 130, floorOf);
    expect(r.cfg).not.toBeNull();
    if (!r.cfg) return;
    // "8 safety orders → 4" from the stop, then "3 instead of 4" from the budget, never "3 instead of 8".
    expect({ from: r.from, to: r.to, configured: r.configured }).toEqual({ from: 4, to: 3, configured: 8 });
  });
});

// Review of 13 Dec: a close still waiting for a price, the largest L in the
// refusal, both sides of a neutral grid, 0 safety orders said outright, and
// the one-click stop for old bots without one.
describe("review fixes", () => {
  it("shows result pending until the Live close is priced", () => {
    const t = i18n.t.bind(i18n);
    expect(stopPauseText(t, { ...pause, pnlQuote: null }, "en-US")).toContain("net result pending");
  });

  it("names the largest L in the liquidation refusal", async () => {
    const { strategyErrorText } = await import("@/lib/strategyText");
    const t = i18n.t.bind(i18n);
    expect(strategyErrorText(t, "stopMarginPastLiquidation|stopMarginPct|41.0")).toContain("41.0%");
    expect(strategyErrorText(t, "gridStopDropsAllLevels|stopMarginPct")).toContain("Spacing too wide");
  });

  it("words both sides of a neutral grid and a ladder with no safety order left", async () => {
    const { StopPlanNote } = await import("@/pages/Bots/strategy/stopPlanLine");
    const t = i18n.t.bind(i18n);
    const stop = { distancePct: 2, marginLossPct: 20, cappedByLiquidation: false };
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    const grid = { source: "leverage" as const, marginPct: 20, leverage: 10, stop, ordersBefore: 10, ordersAfter: 7, shortSide: { stop, ordersBefore: 10, ordersAfter: 6 } };
    await act(async () => root!.render(<StopPlanNote t={t} plan={grid} kind="grid" short={false} locale="en-US" />));
    expect(host.textContent).toContain("Long side: Stop: 2% below");
    expect(host.textContent).toContain("Short side: Stop: 2% above");
    expect(host.textContent).toContain("Short side: 6 of 10 sell levels above the start keep an order");
    const dca = { ...grid, ordersBefore: 8, ordersAfter: 0, shortSide: undefined };
    await act(async () => root!.render(<StopPlanNote t={t} plan={dca} kind="dca" short={false} locale="en-US" />));
    expect(host.textContent).toContain("0 safety orders");
  });

  it("adds the template stop in one click, also to an open cycle, and says where it sits", async () => {
    const { NoStopNotice, hasNoStopLoss, appliedStopText } = await import("@/pages/Bots/strategy/NoStopNotice");
    const { controlMessage } = await import("@/lib/botControl");
    const cfg = await mock.defaults("dca", "binance", "BTCUSDT");
    const bare = { ...cfg, params: { ...cfg.params, slPct: null, stopMarginPct: null } } as typeof cfg;
    expect(hasNoStopLoss(bare)).toBe(true);
    expect(hasNoStopLoss(cfg)).toBe(false);
    const applied = { appliedToOpen: true, price: 93.33, avgEntry: 100, side: 1, distancePct: 6.67, marginLossPct: 20, marginPct: 20, leverage: 3, cappedByLiquidation: false };
    const apply = vi.fn(async (_id: string) => applied);
    const onApplied = vi.fn(async () => {});
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () => root!.render(<NoStopNotice botId="sb_x" config={bare} apply={apply} onApplied={onApplied} />));
    expect(host.textContent).toContain("No stop-loss set");
    await act(async () => host!.querySelector("button")!.click());
    expect(apply).toHaveBeenCalledWith("sb_x");
    expect(onApplied).toHaveBeenCalledOnce();
    expect(controlMessage("sb_x")?.text).toBe(
      "Stop set at 93.33 (6.67% below the average entry, at most 20% of margin at 3×). Applies to the open cycle now.",
    );
    const t = i18n.t.bind(i18n);
    expect(appliedStopText(t, { ...applied, side: -1, price: 106.67 }, "en-US")).toContain("6.67% above the average entry");
    expect(appliedStopText(t, { ...applied, appliedToOpen: false, price: null }, "en-US")).toBe(
      "Stop set: 6.67% from the average entry, at most 20% of margin at 3×. Applies from the next cycle.",
    );
    await act(async () => root!.render(<NoStopNotice botId="sb_x" config={cfg} apply={apply} onApplied={onApplied} />));
    expect(host.textContent).toBe("");
  });

  it("refuses in words when the price is already past the stop, and closes nothing", async () => {
    const { NoStopNotice } = await import("@/pages/Bots/strategy/NoStopNotice");
    const cfg = await mock.defaults("dca", "binance", "BTCUSDT");
    const bare = { ...cfg, params: { ...cfg.params, slPct: null, stopMarginPct: null } } as typeof cfg;
    const apply = vi.fn(async (_id: string): Promise<never> => Promise.reject("stopPricePast|93.33"));
    const onApplied = vi.fn();
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () => root!.render(<NoStopNotice botId="sb_y" config={bare} apply={apply} onApplied={onApplied} />));
    await act(async () => host!.querySelector("button")!.click());
    expect(onApplied).not.toHaveBeenCalled();
    expect(host.querySelector("[data-testid=no-stop-error]")!.textContent).toContain(
      "Price is already past the stop level (93.33). Use Stop and close position, or wait.",
    );
  });
});
