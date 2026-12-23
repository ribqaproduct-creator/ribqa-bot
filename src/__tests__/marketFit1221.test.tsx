// @vitest-environment jsdom
// Dec 2026: the BTC note stands beside every DCA / Grid Start and never gets
// in its way; DCA Long Stop is no longer offered, but its bots keep a name.
import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DeskContextProvider } from "@/app/DeskProvider";
import { SAMPLE_DESK_CONTEXT, SAMPLE_STRATEGY_BOTS } from "@/dev/shot/shot.mock";
import i18n from "@/i18n";
import type { MarketTrend } from "@/lib/ipc/market/trend";
import type { StrategyBotView } from "@/lib/ipc/strategy/strategy";
import { clearControlMessages } from "@/lib/botControl";
import { StrategyCreatePage } from "@/pages/Bots/StrategyCreatePage";
import { StrategyBotDetail } from "@/pages/Bots/strategy/StrategyBotDetail";
import { StrategyBotsTable } from "@/pages/Bots/strategy/StrategyBotsTable";
import { useStrategyControls } from "@/pages/Bots/strategy/StrategyControls";
import { PresetDetailPage, PresetsPage } from "@/pages/Presets/PresetsPage";

const BELOW: MarketTrend = { state: "down", sinceMs: 0, days: 22, close: 61250, sma50: 64480, gapPct: -5.01, change30dPct: -7.4, checkedAtMs: Date.now() };
const m = vi.hoisted(() => ({
  reading: { trend: null, error: "trendUnavailable" } as { trend: unknown; error: string | null },
  create: vi.fn(),
  start: vi.fn(),
}));
vi.mock("@/lib/ipc/market/useMarketTrend", () => ({ useMarketTrend: () => m.reading }));
vi.mock("@/lib/ipc/strategy/strategy", async (orig) => ({
  ...(await orig<typeof import("@/lib/ipc/strategy/strategy")>()),
  strategyCreate: m.create,
  strategyStart: m.start,
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((query: string) =>
  ({ matches: false, media: query, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);

let root: Root | null = null;
let host: HTMLDivElement | null = null;
const act_ = vi.fn(async () => null);

const settle = async (n = 4) => {
  for (let i = 0; i < n; i += 1) await act(async () => new Promise((r) => setTimeout(r, 60)));
};
async function mount(node: ReactNode, hash: string) {
  window.location.hash = hash;
  window.dispatchEvent(new HashChangeEvent("hashchange"));
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  const ctx = { ...SAMPLE_DESK_CONTEXT, strategy: {
      ...SAMPLE_DESK_CONTEXT.strategy,
      // Room for the template's own budget, so the form opens it unchanged.
      risk: { ...SAMPLE_DESK_CONTEXT.strategy.risk!, balance: 1_000_000, reservedBudget: 0 },
      act: act_,
      refresh: async () => undefined,
    },
  };
  await act(async () => root!.render(<DeskContextProvider value={ctx as typeof SAMPLE_DESK_CONTEXT}>{node}</DeskContextProvider>));
  await settle();
  return host;
}
const button = (text: string) => [...host!.querySelectorAll("button")].find((b) => b.textContent === text) ?? null;
const fieldInput = (label: string) => {
  const l = [...host!.querySelectorAll("label")].find((x) => x.textContent?.startsWith(label))!;
  return document.getElementById(l.htmlFor) as HTMLInputElement;
};
const notes = () => [...host!.querySelectorAll<HTMLElement>('[data-testid="market-fit"]')];

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(() => {
  m.reading = { trend: null, error: "trendUnavailable" };
  m.create.mockReset().mockImplementation(async (cfg: { name: string }) => ({ ...SAMPLE_STRATEGY_BOTS[1], id: "sb_newpreset0001", name: cfg.name }));
  m.start.mockReset().mockResolvedValue(undefined);
  act_.mockClear();
});
afterEach(async () => {
  clearControlMessages();
  await act(async () => root?.unmount());
  document.body.innerHTML = "";
  root = null;
  host = null;
});

describe("templates", () => {
  it("every offered template carries its line; one click still starts with BTC data down", async () => {
    await mount(<PresetsPage />, "#/presets");
    // 12 rows and the recommendation above them.
    expect(notes()).toHaveLength(13);
    // What the rows share is said once, above them.
    const shared = document.querySelector("[data-testid=market-fit-table]")!.textContent!;
    expect(shared).toContain("BTC data is not available right now");
    expect(shared).toContain("BTC rose in 11 of those months and fell in 12");
    for (const n of notes()) {
      expect(n.textContent).toMatch(/months BTC rose.*months BTC fell/);
      expect(n.getAttribute("data-tone"), "no warning without BTC data").toBe("info");
    }
    const use = button("Start on paper")!;
    expect(use.disabled).toBe(false);
    await act(async () => use.click());
    await settle();
    expect(m.create).toHaveBeenCalledTimes(1);
    expect(act_).toHaveBeenCalledWith(expect.any(String), "start");
  });

  it("a replaced template's page names the one to use and offers no start", async () => {
    await mount(<PresetDetailPage presetId="dca_long_stop" />, "#/presets/dca_long_stop");
    expect(host!.textContent).toContain("DCA Long with Stop is no longer offered for new bots. With the current stop rule it runs exactly like DCA Long Classic.");
    expect(button("Start on paper")).toBeNull();
    expect(button("Customize")).toBeNull();
    expect(host!.textContent).not.toContain("dca_long_stop");
  });
});

describe("the create form", () => {
  it("shows the template's averages until a setting changes, then only the side and BTC", async () => {
    m.reading = { trend: BELOW, error: null };
    await mount(<StrategyCreatePage kind="dca" />, "#/bots/dca/new?preset=dca_long_classic");
    expect(notes()).toHaveLength(1);
    expect(notes()[0].dataset.tone).toBe("warn");
    expect(notes()[0].textContent).toContain("averaged +3.4%");
    expect(host!.textContent).not.toContain("dca_long_classic");
    const tp = fieldInput(i18n.t("strategy.field.tp"));
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(tp, "3");
      tp.dispatchEvent(new Event("input", { bubbles: true }));
      tp.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
    });
    await settle(2);
    expect(host!.textContent).toContain("Changed from template DCA Long Classic");
    expect(notes()[0].textContent).toContain("This bot gains when the market rises. BTC is now below");
    expect(notes()[0].textContent).not.toContain("averaged");
  });

  it("a server link to the replaced template opens Classic instead, with no raw id", async () => {
    await mount(<StrategyCreatePage kind="dca" />, "#/bots/dca/new?preset=dca_long_stop&symbol=ETHUSDT");
    expect(host!.textContent).toContain("DCA Long with Stop is no longer offered for new bots.");
    expect(host!.textContent).not.toContain("dca_long_stop");
    await act(async () => button("Open DCA Long Classic")!.click());
    await settle();
    expect(window.location.hash).toBe("#/bots/dca/new?preset=dca_long_classic&symbol=ETHUSDT");
    expect(host!.textContent).toContain("DCA Long Classic");
  });
});

function Table({ rows }: { rows: StrategyBotView[] }) {
  const controls = useStrategyControls();
  return <StrategyBotsTable rows={rows} controls={controls} />;
}

describe("the bot list", () => {
  const long = SAMPLE_STRATEGY_BOTS[1];
  const stopped: StrategyBotView = { ...long, id: "sb_stopped", acceptingNewCycles: false, runState: "stopped", openCycle: null, cyclesDone: 0 };

  it("Start works in one click with BTC data down", async () => {
    await mount(<Table rows={[stopped]} />, "#/bots");
    expect(notes()).toHaveLength(1);
    const start = host!.querySelector<HTMLButtonElement>('[data-control="start"]')!;
    expect(start.disabled).toBe(false);
    await act(async () => start.click());
    await settle(1);
    expect(act_).toHaveBeenCalledTimes(1);
    expect(act_).toHaveBeenCalledWith("sb_stopped", "start");
  });

  it("a running long gets the line once BTC is below, and still pauses in one click", async () => {
    m.reading = { trend: BELOW, error: null };
    await mount(<Table rows={[{ ...long, id: "sb_run" }]} />, "#/bots");
    expect(notes()).toHaveLength(1);
    expect(notes()[0].dataset.tone).toBe("warn");
    await act(async () => host!.querySelector<HTMLButtonElement>('[data-control="pause"]')!.click());
    await settle(1);
    expect(act_).toHaveBeenCalledWith("sb_run", "stop");
  });
});

it("a bot made from the replaced template shows its template by name", async () => {
  const v: StrategyBotView = { ...SAMPLE_STRATEGY_BOTS[1], presetId: "dca_long_stop", presetUnchanged: true };
  await mount(<StrategyBotDetail view={v} />, `#/bots/${v.id}`);
  expect(host!.textContent).toContain("DCA Long with Stop");
  expect(host!.textContent).not.toContain("dca_long_stop");
});
