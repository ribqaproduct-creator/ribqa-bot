// @vitest-environment jsdom
// Owner, 12 Dec 2026: creating, starting, pausing, resuming, stopping and
// deleting a bot each take one click. No confirmation dialog, except the
// typed LIVE that arms a Live bot for the session; every outcome is said in
// words next to the controls. One click -> the backend command -> the state.
import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import { ControlMessageLine } from "@/components/BotControls/BotControls";
import {
  SAMPLE_DESK,
  SAMPLE_DESK_CONTEXT,
  SAMPLE_DESK_STATUS,
  SAMPLE_FUTURES_CONFIG,
  SAMPLE_STRATEGY,
  SAMPLE_STRATEGY_BOTS,
  SAMPLE_VAULT,
} from "@/dev/shot/shot.mock";
import i18n from "@/i18n";
import type { BotConfig, BotDeskStatus, BotKind, OpenPosition } from "@/lib/ipc/bot/bot";
import type { StrategyBotView, StrategyLiveView } from "@/lib/ipc/strategy/strategy";
import { clearControlMessages } from "@/lib/botControl";
import { flushDelete, pendingDeletes, resetPendingDeletes, undoDelete } from "@/lib/softDelete";
import { allBotRows } from "@/pages/Bots/botRows";
import { DeskBotControls } from "@/pages/Bots/signal/DeskBotControls";
import { StrategyControls, useStrategyControls } from "@/pages/Bots/strategy/StrategyControls";
import { refreshStrategyLive } from "@/pages/Bots/strategy/useStrategyLive";
import { PRESET_LAUNCH_ID, useTemplateLauncher } from "@/pages/Presets/presetUi";
import { strategyPresets, type Preset } from "@/lib/ipc/strategy/strategy";

const ipc = vi.hoisted(() => ({
  liveViews: [] as unknown[],
  arm: vi.fn(),
  setLive: vi.fn(),
  start: vi.fn(),
  botTerms: vi.fn(),
  create: vi.fn(),
  /** What strategy_detail reads back (delete re-checks it after the Undo window). */
  detailView: null as Record<string, unknown> | null,
}));

vi.mock("@/lib/ipc/strategy/strategy", async (orig) => {
  const real = await orig<typeof import("@/lib/ipc/strategy/strategy")>();
  return {
    ...real,
    strategyLiveStatus: async () => ipc.liveViews,
    strategyDetail: async (id: string) => ({
      config: { ...SAMPLE_STRATEGY_BOTS[1], id, budget: 900, leverage: 1 },
      view: ipc.detailView ?? { ...SAMPLE_STRATEGY_BOTS[1], id, acceptingNewCycles: false, runState: "stopped", openCycle: null },
    }),
    strategyLiveTerms: async () => ({ venue: "binance", marginAtRiskUsdt: 900, maxNotionalUsdt: 900, leverage: 1, positions: 1, pilotCount: 3, pilotNotionalUsdt: 100 }),
    strategyArmLive: ipc.arm,
    strategySetLive: ipc.setLive,
    strategyStart: ipc.start,
    strategyCycles: async () => [],
    strategyCreate: ipc.create,
  };
});
vi.mock("@/lib/ipc/bot/bot", async (orig) => {
  const real = await orig<typeof import("@/lib/ipc/bot/bot")>();
  return { ...real, botLiveTerms: ipc.botTerms };
});

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
let host: HTMLDivElement | null = null;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(async () => {
  window.location.hash = "#/bots";
  ipc.liveViews = [];
  ipc.detailView = null;
  ipc.arm.mockReset().mockImplementation(async (id: string) => [liveView(id, true)]);
  ipc.setLive.mockReset().mockResolvedValue([]);
  ipc.start.mockReset().mockResolvedValue(undefined);
  ipc.create.mockReset().mockImplementation(async (cfg: { name: string }) => ({ ...SAMPLE_STRATEGY_BOTS[1], id: "sb_newpreset0001", name: cfg.name }));
  ipc.botTerms.mockReset().mockResolvedValue({ venue: "binance", marginAtRiskUsdt: 50, maxNotionalUsdt: 250, leverage: 5, positions: 1, pilotCount: 3, pilotNotionalUsdt: 20 });
  await refreshStrategyLive();
});
afterEach(async () => {
  resetPendingDeletes();
  clearControlMessages();
  await act(async () => root?.unmount());
  document.body.innerHTML = "";
  root = null;
  host = null;
});

const liveView = (botId: string, armed: boolean): StrategyLiveView =>
  ({ botId, enabled: true, armed, halted: null, realQty: 0, entryPrice: 0, unrealizedUsdt: 0, stopPrice: null, lastSyncMs: 0, realizedGrossUsdt: 0, feesEstUsdt: 0, fills: 0, pilotCyclesLeft: 0, cycleFactor: 1, venue: "binance" }) as StrategyLiveView;

const mount = async (ctx: DeskContextValue, node: ReactNode) => {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(<DeskContextProvider value={ctx}>{node}</DeskContextProvider>));
};
const control = (id: string) => host!.querySelector<HTMLButtonElement>(`[data-control="${id}"]`);
const labels = () => [...host!.querySelectorAll("[data-control]")].map((b) => b.textContent);
const click = async (el: HTMLElement | null) => {
  expect(el, "control").not.toBeNull();
  await act(async () => el!.click());
  await act(async () => new Promise((r) => setTimeout(r, 0)));
};
const line = (id: string) => host!.querySelector(`[data-testid="control-msg-${id}"]`)?.textContent ?? "";
const dialog = () => document.querySelector('[aria-modal="true"]');
const typeLive = async () => {
  const input = dialog()!.querySelector("input")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "LIVE");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
};
const confirmDialog = async (label: string) => {
  const b = [...dialog()!.querySelectorAll("button")].find((x) => x.textContent === label)!;
  await click(b);
};

// ---- DCA / Grid ----------------------------------------------------------

function StrategyHarness({ view }: { view: StrategyBotView }) {
  const api = useStrategyControls();
  return (
    <>
      <StrategyControls view={view} api={api} size="sm" />
      <ControlMessageLine botId={view.id} />
      {api.dialog}
    </>
  );
}

const dca = SAMPLE_STRATEGY_BOTS[1];
const grid = SAMPLE_STRATEGY_BOTS[3];
const stoppedFresh = (b: StrategyBotView): StrategyBotView => ({ ...b, acceptingNewCycles: false, runState: "stopped", openCycle: null, cyclesDone: 0 });
const pausedFlat = (b: StrategyBotView): StrategyBotView => ({ ...stoppedFresh(b), cyclesDone: 4 });
const running = (b: StrategyBotView): StrategyBotView => ({ ...b, acceptingNewCycles: true, runState: "armed", openCycle: null });
const withCycle = (b: StrategyBotView): StrategyBotView => ({ ...b, acceptingNewCycles: false, runState: "stopped", openCycle: dca.openCycle });

const strategyCtx = (actFn = vi.fn(async () => null as string | null), vaultLocked = false): DeskContextValue => ({
  ...SAMPLE_DESK_CONTEXT,
  strategy: { ...SAMPLE_STRATEGY, act: actFn },
  vault: vaultLocked ? { ...SAMPLE_VAULT, status: { ...SAMPLE_VAULT.status, state: "locked" } } : SAMPLE_VAULT,
});

describe.each([
  ["DCA", dca],
  ["Grid", grid],
])("%s bot: one click each", (_name, bot) => {
  it("Start: one click calls strategy_start and says Running", async () => {
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <StrategyHarness view={stoppedFresh(bot)} />);
    expect(labels()).toEqual(["Start", "Delete"]);
    expect(host!.textContent).toContain("Stopped");
    await click(control("start"));
    expect(actFn).toHaveBeenCalledExactlyOnceWith(bot.id, "start");
    expect(dialog()).toBeNull();
    expect(line(bot.id)).toContain("Running.");
  });

  it("Stop: a running bot with no cycle yet stops with one click, no dialog", async () => {
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <StrategyHarness view={running(bot)} />);
    expect(labels()).toEqual(["Stop", "Delete"]);
    expect(control("pause")!.title).toContain("until you start it again");
    await click(control("pause"));
    expect(actFn).toHaveBeenCalledExactlyOnceWith(bot.id, "stop");
    expect(dialog()).toBeNull();
    expect(line(bot.id)).toContain("Stopped.");
  });

  it("Pause new entries: with a cycle open the bot keeps it, and the line says so", async () => {
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <StrategyHarness view={{ ...running(bot), runState: "inCycle", openCycle: dca.openCycle }} />);
    expect(labels()).toEqual(["Pause new entries", "Stop and close position"]);
    expect(control("pause")!.title).toContain("No new cycles");
    await click(control("pause"));
    expect(actFn).toHaveBeenCalledExactlyOnceWith(bot.id, "stop");
    expect(line(bot.id)).toContain("open cycle");
  });

  it("Stop: a cycle that opened since the last poll is named, not called stopped", async () => {
    ipc.detailView = { ...running(bot), openCycle: dca.openCycle };
    await mount(strategyCtx(), <StrategyHarness view={running(bot)} />);
    await click(control("pause"));
    expect(line(bot.id)).toContain("open cycle");
  });

  it("Resume: a bot that ran says Resume and starts with one click", async () => {
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <StrategyHarness view={pausedFlat(bot)} />);
    expect(labels()[0]).toBe("Resume");
    await click(control("start"));
    expect(actFn).toHaveBeenCalledExactlyOnceWith(bot.id, "start");
  });

  it("Stop and close position: one click, no typed CLOSE, an inline result", async () => {
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <StrategyHarness view={withCycle(bot)} />);
    expect(labels()).toEqual(["Resume", "Stop and close position"]);
    expect(host!.textContent).toContain("Paused: no new entries");
    await click(control("stopClose"));
    expect(actFn).toHaveBeenCalledExactlyOnceWith(bot.id, "close");
    expect(dialog()).toBeNull();
    expect(line(bot.id)).toMatch(/^Cycle \d+ closed at about .+; the bot is stopped\./);
  });

  it("Delete: one click hides it with Undo; strategy_archive only after the window", async () => {
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <StrategyHarness view={stoppedFresh(bot)} />);
    await click(control("delete"));
    expect(dialog()).toBeNull();
    expect(pendingDeletes().map((p) => p.id)).toEqual([bot.id]);
    expect(actFn).not.toHaveBeenCalled();
    await act(async () => flushDelete(bot.id));
    expect(actFn).toHaveBeenCalledExactlyOnceWith(bot.id, "archive");
  });

  it("Delete of a running bot pauses it at the click and Undo starts it again", async () => {
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <StrategyHarness view={running(bot)} />);
    await click(control("delete"));
    expect(actFn).toHaveBeenCalledExactlyOnceWith(bot.id, "stop");
    await act(async () => undoDelete(bot.id));
    expect(ipc.start).toHaveBeenCalledExactlyOnceWith(bot.id);
    expect(actFn).not.toHaveBeenCalledWith(bot.id, "archive");
  });

  it("a refusal is said next to the controls, with its fix", async () => {
    const actFn = vi.fn(async () => "budgetCapReached|budget|120|200");
    await mount(strategyCtx(actFn), <StrategyHarness view={stoppedFresh(bot)} />);
    await click(control("start"));
    const msg = host!.querySelector(`[data-testid="control-msg-${bot.id}"]`)!;
    expect(msg.getAttribute("data-tone")).toBe("error");
    expect(msg.textContent).not.toContain("budgetCapReached");
    expect(msg.querySelector("a")?.getAttribute("href")).toContain("/risk");
  });
});

describe("Live DCA / Grid bot not armed this session", () => {
  it("Resume says Arm and resume, opens the typed LIVE, arms, then resumes", async () => {
    ipc.liveViews = [liveView(dca.id, false)];
    await refreshStrategyLive();
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <StrategyHarness view={pausedFlat(dca)} />);
    expect(host!.textContent).toContain("Live: not armed, needs arming");
    expect(labels()).toEqual(["Arm and resume", "Back to paper and delete"]);
    await click(control("start"));
    expect(dialog()).not.toBeNull();
    expect(actFn).not.toHaveBeenCalled();
    await typeLive();
    await confirmDialog("Arm and resume");
    expect(ipc.arm).toHaveBeenCalledExactlyOnceWith(dca.id, "LIVE", 900);
    expect(actFn).toHaveBeenCalledExactlyOnceWith(dca.id, "start");
    expect(line(dca.id)).toContain("Armed for this session and running.");
  });

  it("with the vault locked it lists what blocks arming instead of failing", async () => {
    ipc.liveViews = [liveView(dca.id, false)];
    await refreshStrategyLive();
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn, true), <StrategyHarness view={pausedFlat(dca)} />);
    await click(control("start"));
    expect(dialog()).toBeNull();
    expect(actFn).not.toHaveBeenCalled();
    expect(line(dca.id)).toContain("This Live bot cannot be armed yet");
    expect(line(dca.id)).toContain("Vault unlocked");
    expect(host!.querySelector(`[data-testid="control-msg-${dca.id}"] a`)).not.toBeNull();
  });

  it("an armed Live bot starts with one click", async () => {
    ipc.liveViews = [liveView(dca.id, true)];
    await refreshStrategyLive();
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <StrategyHarness view={pausedFlat(dca)} />);
    expect(labels()[0]).toBe("Resume");
    await click(control("start"));
    expect(dialog()).toBeNull();
    expect(actFn).toHaveBeenCalledExactlyOnceWith(dca.id, "start");
  });
});

// ---- TradingView / Pine --------------------------------------------------

const deskCfg = (kind: "tradingview" | "pine", mode: "paper" | "live", armed = false): BotConfig =>
  ({
    ...SAMPLE_FUTURES_CONFIG,
    kind,
    mode,
    live: armed,
    exchangeId: "binance",
    [kind === "tradingview" ? "tv" : "pine"]: { name: kind === "tradingview" ? "tv1" : "pine1", budgetUsdt: 100, maxSizeUsdt: 50 },
  }) as unknown as BotConfig;

const deskStatus = (kind: "tradingview" | "pine", patch: Partial<BotDeskStatus> = {}, mode: "paper" | "live" = "paper"): BotDeskStatus => ({
  ...SAMPLE_DESK_STATUS,
  futures: null,
  spot: null,
  pump: null,
  tradingview: null,
  pine: null,
  [kind]: deskCfg(kind, mode),
  tradingviewRunning: false,
  pineRunning: false,
  openPositions: [],
  ...patch,
});

const deskMocks = () => ({
  start: vi.fn(async () => null as string | null),
  stop: vi.fn(async () => null as string | null),
  closePosition: vi.fn(async () => null as string | null),
  remove: vi.fn(async () => [] as { kind: BotKind; text: string }[]),
  setLive: vi.fn(async () => null as string | null),
});

const mountDesk = async (kind: "tradingview" | "pine", status: BotDeskStatus, m: ReturnType<typeof deskMocks>) => {
  const ctx: DeskContextValue = { ...SAMPLE_DESK_CONTEXT, desk: { ...SAMPLE_DESK, status, ...m } };
  const row = allBotRows(status).find((r) => r.kind === kind)!;
  await mount(
    ctx,
    <>
      <DeskBotControls row={row} size="sm" />
      <ControlMessageLine botId={row.id} />
    </>,
  );
};

describe("Delete after the Undo window re-checks the bot (review 12 Dec)", () => {
  it("#6: a bot running again or with an open cycle is kept, not archived", async () => {
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <StrategyHarness view={stoppedFresh(dca)} />);
    await click(control("delete"));
    ipc.detailView = { ...dca, acceptingNewCycles: true, runState: "armed", openCycle: null };
    await act(async () => flushDelete(dca.id));
    expect(actFn).not.toHaveBeenCalledWith(dca.id, "archive");
    expect(pendingDeletes()[0].failed).toContain("running again or has an open cycle");
  });

  it("#2: Back to paper and delete refused after the switch says so and never restarts on paper", async () => {
    ipc.liveViews = [liveView(dca.id, true)];
    await refreshStrategyLive();
    const actFn = vi.fn(async (...args: unknown[]): Promise<string | null> => (args[1] === "archive" ? "deleteCheckFailed" : null)) as unknown as ReturnType<typeof vi.fn<() => Promise<string | null>>>;
    await mount(strategyCtx(actFn), <StrategyHarness view={running(dca)} />);
    await click(control("delete"));
    expect(actFn).toHaveBeenCalledWith(dca.id, "stop");
    await act(async () => flushDelete(dca.id));
    expect(ipc.setLive).toHaveBeenCalledWith(dca.id, false, "");
    expect(pendingDeletes()[0].failed).toContain("on paper now and stays stopped");
    expect(ipc.start).not.toHaveBeenCalled();
  });
});

describe.each(["tradingview", "pine"] as const)("%s bot: one click each", (kind) => {
  it("Start calls bot_start once and says Running", async () => {
    const m = deskMocks();
    await mountDesk(kind, deskStatus(kind), m);
    expect(labels()).toEqual(["Start", "Delete"]);
    await click(control("start"));
    expect(m.start).toHaveBeenCalledExactlyOnceWith(kind);
    expect(dialog()).toBeNull();
    expect(line(kind)).toContain("Running.");
  });

  it("Stop calls bot_stop once", async () => {
    const m = deskMocks();
    await mountDesk(kind, deskStatus(kind, { [`${kind}Running`]: true }), m);
    expect(labels()).toEqual(["Stop", "Delete"]);
    await click(control("pause"));
    expect(m.stop).toHaveBeenCalledExactlyOnceWith(kind);
    expect(dialog()).toBeNull();
  });

  it("Stop and close positions stops, closes each own position and says how many", async () => {
    const m = deskMocks();
    const pos = [
      { botKind: kind, signalId: "s1", symbol: "BTCUSDT", live: false, capital: 10 },
      { botKind: kind, signalId: "s2", symbol: "ETHUSDT", live: false, capital: 10 },
      { botKind: "futures", signalId: "s3", symbol: "SOLUSDT", live: false, capital: 10 },
    ] as OpenPosition[];
    await mountDesk(kind, deskStatus(kind, { [`${kind}Running`]: true, openPositions: pos }), m);
    expect(labels()).toEqual(["Pause new entries", "Stop and close positions (2)"]);
    await click(control("stopClose"));
    expect(m.stop).toHaveBeenCalledExactlyOnceWith(kind);
    expect(m.closePosition.mock.calls).toEqual([
      ["s1", kind],
      ["s2", kind],
    ]);
    expect(dialog()).toBeNull();
    expect(line(kind)).toContain("Bot stopped. 2 of 2 positions closed.");
  });

  it("Delete: one click with Undo; bot_delete after the window", async () => {
    const m = deskMocks();
    await mountDesk(kind, deskStatus(kind), m);
    await click(control("delete"));
    expect(dialog()).toBeNull();
    expect(m.remove).not.toHaveBeenCalled();
    await act(async () => flushDelete(kind));
    expect(m.remove).toHaveBeenCalledExactlyOnceWith([kind]);
  });

  it("Live, not armed: Arm and start opens the typed LIVE, arms, then starts", async () => {
    const m = deskMocks();
    await mountDesk(kind, deskStatus(kind, {}, "live"), m);
    expect(labels()).toEqual(["Arm and start", "Back to paper and delete"]);
    await click(control("start"));
    expect(dialog()).not.toBeNull();
    expect(m.start).not.toHaveBeenCalled();
    await typeLive();
    const confirm = [...dialog()!.querySelectorAll("button")].find((b) => !b.disabled && /LIVE|Arm|Start/i.test(b.textContent ?? "") && b.textContent !== "Cancel")!;
    await click(confirm);
    expect(m.setLive).toHaveBeenCalledExactlyOnceWith(kind, true, "LIVE", 50);
    expect(m.start).toHaveBeenCalledExactlyOnceWith(kind);
    expect(line(kind)).toContain("Armed for this session and running.");
  });

  it("Back to paper and delete switches the Live bot off, then deletes", async () => {
    const m = deskMocks();
    await mountDesk(kind, deskStatus(kind, {}, "live"), m);
    await click(control("delete"));
    await act(async () => flushDelete(kind));
    expect(m.setLive).toHaveBeenCalledExactlyOnceWith(kind, false, "");
    expect(m.remove).toHaveBeenCalledExactlyOnceWith([kind]);
  });

  // Review 12 Dec #3: the whole stop + close sequence holds the bot busy.
  it("Stop and close positions cannot run twice: a second click while it runs does nothing", async () => {
    const m = deskMocks();
    let release!: () => void;
    m.stop.mockImplementation(() => new Promise<string | null>((r) => (release = () => r(null))));
    const pos = [{ botKind: kind, signalId: "s1", symbol: "BTCUSDT", live: false, capital: 10 }] as OpenPosition[];
    await mountDesk(kind, deskStatus(kind, { [`${kind}Running`]: true, openPositions: pos }), m);
    await click(control("stopClose"));
    expect((control("stopClose") as HTMLButtonElement).disabled).toBe(true);
    await click(control("stopClose"));
    await act(async () => release());
    expect(m.stop).toHaveBeenCalledTimes(1);
    expect(m.closePosition).toHaveBeenCalledTimes(1);
    expect(line(kind)).toContain("Bot stopped. 1 of 1 positions closed.");
  });

  // Review 12 Dec #2: a refusal after the switch says so and never restarts it on paper.
  it("Back to paper and delete refused after the switch: says it is on paper now, no restart", async () => {
    const m = deskMocks();
    m.remove.mockResolvedValue([{ kind, text: "Delete refused." }]);
    await mountDesk(kind, deskStatus(kind, { [`${kind}Running`]: true }, "live"), m);
    await click(control("delete"));
    expect(m.stop).toHaveBeenCalledTimes(1);
    await act(async () => flushDelete(kind));
    expect(m.setLive).toHaveBeenCalledExactlyOnceWith(kind, false, "");
    expect(pendingDeletes()[0].failed).toContain("on paper now and stays stopped");
    expect(m.start).not.toHaveBeenCalled();
  });

  it("a refused start is said next to the controls", async () => {
    const m = deskMocks();
    m.start.mockResolvedValue("botDailyLossTripped");
    await mountDesk(kind, deskStatus(kind), m);
    await click(control("start"));
    expect(line(kind)).not.toBe("");
    expect(line(kind)).not.toContain("botDailyLossTripped");
  });
});

// ---- Templates -------------------------------------------------------------

function LaunchHarness({ p, undoMs }: { p: Preset; undoMs?: number }) {
  const { launch, customize, dialog } = useTemplateLauncher({ undoMs });
  return (
    <>
      <button data-control="use" onClick={() => launch(p)}>
        Use preset
      </button>
      <button data-control="customize" onClick={() => customize(p)}>
        Customize
      </button>
      {dialog}
    </>
  );
}

describe("Use preset: one click creates and starts a Paper bot", () => {

  // Review 12 Dec #4: the template Undo lasts like every other Undo and never closes a cycle.
  it("Undo expires with the Undo window", async () => {
    const p = (await strategyPresets()).find((x) => x.id === "dca_long_classic")!;
    // 400 ms: long enough that a loaded machine still sees the Undo before it expires
    // (30 ms raced the 20 ms poll while a cargo build ran, 14 Dec).
    await mount(strategyCtx(vi.fn(async () => null)), <LaunchHarness p={p} undoMs={400} />);
    await click(control("use"));
    for (let i = 0; i < 100 && !line(PRESET_LAUNCH_ID); i += 1) await act(async () => new Promise((r) => setTimeout(r, 20)));
    const undoBtn = () => host!.querySelector(`[data-testid="control-msg-${PRESET_LAUNCH_ID}"] [data-control="undo"]`);
    expect(undoBtn()).not.toBeNull();
    for (let i = 0; i < 100 && undoBtn(); i += 1) await act(async () => new Promise((r) => setTimeout(r, 20)));
    expect(undoBtn()).toBeNull();
    expect(line(PRESET_LAUNCH_ID)).toContain("created on paper");
  });

  it("Undo after the bot opened a cycle pauses it and does not archive (no market close)", async () => {
    const p = (await strategyPresets()).find((x) => x.id === "dca_long_classic")!;
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <LaunchHarness p={p} />);
    await click(control("use"));
    for (let i = 0; i < 100 && !line(PRESET_LAUNCH_ID); i += 1) await act(async () => new Promise((r) => setTimeout(r, 20)));
    ipc.detailView = { ...dca, id: "sb_newpreset0001", acceptingNewCycles: false, runState: "stopped", openCycle: dca.openCycle };
    await click(host!.querySelector(`[data-testid="control-msg-${PRESET_LAUNCH_ID}"] [data-control="undo"]`) as HTMLButtonElement);
    expect(actFn.mock.calls.slice(1)).toEqual([["sb_newpreset0001", "stop"]]);
    expect(line(PRESET_LAUNCH_ID)).toContain("already opened a cycle");
  });
  it("creates with a budget inside the cap, starts it, and offers Undo", async () => {
    const p = (await strategyPresets()).find((x) => x.id === "dca_long_classic")!;
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <LaunchHarness p={p} />);
    await click(control("use"));
    for (let i = 0; i < 100 && !line(PRESET_LAUNCH_ID); i += 1) await act(async () => new Promise((r) => setTimeout(r, 20)));
    expect(ipc.create).toHaveBeenCalledTimes(1);
    const cfg = ipc.create.mock.calls[0][0] as { budget: number; symbol: string };
    expect(cfg.symbol).toBe("BTCUSDT");
    expect(cfg.budget).toBeGreaterThan(0);
    expect(actFn).toHaveBeenCalledExactlyOnceWith("sb_newpreset0001", "start");
    expect(dialog()).toBeNull();
    expect(line(PRESET_LAUNCH_ID)).toContain("created on paper");
    expect(host!.querySelector(`[data-testid="control-msg-${PRESET_LAUNCH_ID}"] a`)?.getAttribute("href")).toContain("sb_newpreset0001");
    const undo = [...host!.querySelectorAll(`[data-testid="control-msg-${PRESET_LAUNCH_ID}"] button`)].find((b) => b.textContent === "Undo") as HTMLButtonElement;
    await click(undo);
    expect(actFn.mock.calls.slice(1)).toEqual([
      ["sb_newpreset0001", "stop"],
      ["sb_newpreset0001", "archive"],
    ]);
  });

  it("a template that failed its checks also starts on paper with one click, and the line says it failed", async () => {
    const p = (await strategyPresets()).find((x) => x.id === "grid_neutral_tight")!;
    expect(p.verdict).toBe("failed");
    const actFn = vi.fn(async () => null);
    await mount(strategyCtx(actFn), <LaunchHarness p={p} />);
    await click(control("use"));
    for (let i = 0; i < 100 && !line(PRESET_LAUNCH_ID); i += 1) await act(async () => new Promise((r) => setTimeout(r, 20)));
    expect(dialog()).toBeNull();
    expect(ipc.create).toHaveBeenCalledTimes(1);
    expect(line(PRESET_LAUNCH_ID)).toContain("did not pass its historical checks");
  });

  it("Customize opens the form", async () => {
    const p = (await strategyPresets())[0];
    await mount(strategyCtx(), <LaunchHarness p={p} />);
    await click(control("customize"));
    expect(window.location.hash).toContain(`/bots/dca/new?preset=${p.id}`);
  });

});
