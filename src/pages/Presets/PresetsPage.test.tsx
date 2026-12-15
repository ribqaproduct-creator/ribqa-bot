// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { BotNewPage } from "@/pages/Bots/BotNewPage";
import { PresetDetailPage, PresetsPage } from "./PresetsPage";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((query: string) =>
  ({ matches: false, media: query, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);

// The New bot page reads the desk; only the fields it touches.
vi.mock("@/app/DeskProvider", () => ({
  useDeskContext: () => ({
    desk: { loaded: true, status: { liveTradingEnabled: false, liveVenues: [], bots: [], openPositions: [] } },
    risk: { state: null },
    strategy: { bots: [], risk: null, act: async () => null, refresh: async () => undefined },
    keyedExchanges: [],
    catalog: { exchanges: [] },
  }),
}));
vi.mock("@/pages/Bots/strategy/useStrategyLive", () => ({ useStrategyLive: () => ({ liveIds: new Set<string>() }) }));
vi.mock("@/pages/Bots/botRows", () => ({ signalBotRows: () => [], legacySignalRows: () => [] }));

let root: Root | null = null;
let host: HTMLDivElement | null = null;

/** The dev mocks (strategy_presets, presets-live) answer on a timer; let them settle. */
const settle = () => act(async () => new Promise((r) => setTimeout(r, 50)));

async function mount(node: React.ReactNode) {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(node));
  await settle();
  await settle();
  return host;
}

const buttons = (el: ParentNode, text: string) => [...el.querySelectorAll("button")].filter((b) => b.textContent === text);
const click = async (el: HTMLElement) => act(async () => el.click());

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(() => {
  window.location.hash = "#/presets";
});
afterEach(async () => {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

describe("Presets page: DCA Long Classic recommended, DCA Long Wide also under review", () => {
  it("lists Classic then Safe under review with no Proven badge; every other one is Experimental", async () => {
    const el = await mount(<PresetsPage />);
    const rows = [...el.querySelectorAll<HTMLElement>("tbody tr")];
    // The dev mock serves all thirteen templates of presets.rs: Classic, Safe, ten failed ones and Steady.
    expect(rows.length).toBe(13);
    expect(rows[0].textContent).toContain("DCA Long Classic");
    expect(rows[1].textContent).toContain("DCA Long Wide");
    for (const r of rows.slice(0, 2)) {
      expect(r.textContent).toContain("Under review");
      expect(r.querySelector("[data-evidence]")).toBeNull();
    }
    expect(el.textContent).not.toMatch(/proven/i);
    const badges = [...el.querySelectorAll<HTMLElement>("tbody [data-evidence]")];
    expect(badges.length).toBe(11);
    for (const b of badges) expect(b.dataset.evidence).toBe("experimental");
    // The chip's own label; the stop-rule tag beside it is checked in templateResults1213.
    const texts = badges.map((b) => (b.textContent ?? "").replace(b.querySelector('[data-testid="previous-stop-tag"]')?.textContent ?? "", ""));
    expect(texts).toContain("Experimental · TEST -2.43% per bot-month");
    expect(texts).toContain("Experimental · TEST -8.61% per bot-month");
    // Steady was not in the first test: no TEST number beside its badge.
    expect(texts.filter((t) => t === "Experimental")).toHaveLength(1);
    expect(texts.filter((t) => t.startsWith("Experimental · TEST "))).toHaveLength(10);
  });

  it("recommends Classic on its majors list, names Safe as also under review with its numbers from the data, and opens Classic's form", async () => {
    const el = await mount(<PresetsPage />);
    const pick = el.querySelector<HTMLElement>(".ae-preset__pick")!;
    expect(pick.textContent).toContain("Recommended: DCA Long Classic");
    expect(pick.textContent).toContain("TEST +1.90% per bot-month, worst bot -20.7%.");
    expect(pick.textContent).not.toContain("months positive");
    expect(pick.textContent).toContain("on the top 30 pairs the worst bot fell -97.7%");
    expect(pick.textContent).toContain("Also under review: DCA Long Wide, TEST +1.45% per bot-month. Every other template is experimental.");
    expect(buttons(pick, "Use DCA Long Wide")).toHaveLength(0);
    // One click: the Paper bot is created and started, and the line says so (12 Dec 2026).
    await click(buttons(pick, "Use DCA Long Classic")[0]);
    await settle();
    await settle();
    expect(el.textContent).toContain("DCA Long Classic created on paper with");
    expect(window.location.hash).not.toContain("/new?preset=");
  });

  it("lists DCA Long Steady last, under review, with its market, note and month-end drawdown", async () => {
    const el = await mount(<PresetsPage />);
    const rows = [...el.querySelectorAll<HTMLElement>("tbody tr")];
    const steady = rows.find((r) => r.textContent?.includes("DCA Long Steady"))!;
    expect(rows.indexOf(steady)).toBe(rows.length - 1);
    expect(steady.textContent).toContain("Rising market, top 5 coins");
    expect(steady.textContent).toContain("Made for steady averaging on large coins, not for chasing a trend. A fall can last longer than the bot's budget.");
    expect(steady.textContent).toContain("Under review");
    expect(steady.textContent).toContain("-14.9%");
    // Classic and Safe show the plain status too, never a past re-read date.
    const classic = rows.find((r) => r.textContent?.includes("DCA Long Classic"))!;
    expect(classic.textContent).toContain("Under review");
    expect(el.textContent).not.toContain("re-read");
    expect(el.textContent).not.toContain("8/8");
  });

  it("the Grid list names no proven template", async () => {
    window.location.hash = "#/presets?type=grid";
    const el = await mount(<PresetsPage />);
    expect(el.querySelector(".ae-preset__pick")).toBeNull();
    expect(el.textContent).toContain("No template of this type passed the first test. Every one here is experimental.");
    expect(el.querySelector('tbody [data-evidence="proven"]')).toBeNull();
  });
});

describe("First-run checklist line", () => {
  it("points at the published test record and claims no pass", () => {
    expect(i18n.t("checklist.steps.firstPreset", { name: "DCA Long Classic" })).toBe("Recommended first bot: DCA Long Classic · test record at ribqa.com/edge/tested");
  });
});

describe("Preset detail: DCA Long Steady", () => {
  it("shows the note, the under-review banner and the month-end run instead of first-test splits", async () => {
    window.location.hash = "#/presets/dca_long_steady";
    const el = await mount(<PresetDetailPage presetId="dca_long_steady" />);
    const text = el.textContent ?? "";
    expect(text).toContain("A fall can last longer than the bot's budget.");
    expect(text).toContain("Under review. Not part of the first test: one pre-registered run from December 2024 to October 2026 (23 months)");
    expect(text).toContain("23-month run, valued at each month's end");
    expect(text).toContain("20/23");
    expect(text).toContain("-2.88% (January 2026)");
    expect(text).toContain("DCA Long Classic, same months");
    expect(text).toContain("+0.53% per bot-month; this one ahead in 11 of 23 months");
    expect(text).not.toContain("First test, by data window");
    expect(text).not.toContain("Sign test");
  });

  it("Classic's page shows Under review, never Proven", async () => {
    window.location.hash = "#/presets/dca_long_classic";
    const el = await mount(<PresetDetailPage presetId="dca_long_classic" />);
    const badge = el.querySelector<HTMLElement>('[data-evidence="proven"]')!;
    expect(badge.textContent).toBe("Under review");
    expect(el.textContent).not.toMatch(/proven/i);
  });

  it("Classic's test months come with the negative partial month, never a bare 8/8", async () => {
    window.location.hash = "#/presets/dca_long_classic";
    const el = await mount(<PresetDetailPage presetId="dca_long_classic" />);
    const test = [...el.querySelectorAll<HTMLElement>("tbody tr")].find((r) => r.textContent?.startsWith("Test"))!;
    expect(test.textContent).toMatch(/8\/8 to .*Oct.*8\.5 d.*-0\.44%/);
    expect(el.textContent).not.toMatch(/8\/8(?! to)/);
    // The honest data stays: failed checks and the worst drawdown.
    expect(el.textContent).toContain("Under review");
  });
});

describe("New bot page: the proven template is the first choice", () => {
  it("the DCA card starts from DCA Long Classic; the Grid card has no proven template", async () => {
    window.location.hash = "#/bots/new";
    const el = await mount(<BotNewPage />);
    const start = buttons(el, "Start with DCA Long Classic");
    expect(start).toHaveLength(1);
    expect(start[0].className).toContain("ae-btn--primary");
    expect(el.textContent).toContain("Presets2 under review · 7 experimental");
    expect(buttons(el, "Start with DCA Long Wide")).toHaveLength(0);
    expect(el.textContent).toContain("Presets4 experimental");
    expect(el.textContent).not.toContain("0 under review");
    expect(el.textContent).not.toMatch(/proven/i);
    expect(el.textContent).toContain("DCA Long Classic, under review. First test: +1.90% per bot-month");
    expect(el.textContent).toContain("No template of this type passed the first test. Every one is experimental.");
    await click(start[0]);
    await settle();
    await settle();
    expect(el.textContent).toContain("DCA Long Classic created on paper with");
  });
});
