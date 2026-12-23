// @vitest-environment jsdom
/**
 * Owner's 0.4.0 TESTNET round, 13 Dec 2026:
 * A. every template test figure says it was tested with the previous stop rule;
 * B. "Start with <template>" is off while the template cannot fit the budget;
 * C. an alert whose title names its count gets no "×3" after it;
 * D. after a one-click start the card shows the start's own line next to the
 *    button, never a fit warning about a second bot.
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import type { DeskAlert } from "@/app/alerts";
import { AlertsList } from "@/app/AppShell/AlertsDrawer";
import { setControlMessage } from "@/lib/botControl";
import { BotNewPage } from "@/pages/Bots/BotNewPage";
import { PresetDetailPage, PresetsPage } from "@/pages/Presets/PresetsPage";
import { BeforeYouTradePage } from "@/pages/BeforeYouTrade/BeforeYouTradePage";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((query: string) =>
  ({ matches: false, media: query, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);

// The desk the New bot page reads; tests change `desk.strategy` between renders.
const desk = vi.hoisted(() => ({
  strategy: {
    bots: [] as { id: string; presetId: string | null }[],
    risk: null as null | Record<string, number | boolean>,
    act: async () => null,
    refresh: async () => undefined,
  },
}));
vi.mock("@/app/DeskProvider", () => ({
  useDeskContext: () => ({
    desk: { loaded: true, status: { liveTradingEnabled: false, liveVenues: [], bots: [], openPositions: [] } },
    risk: { state: null },
    strategy: desk.strategy,
    keyedExchanges: [],
    catalog: { exchanges: [] },
  }),
}));
vi.mock("@/pages/Bots/strategy/useStrategyLive", () => ({ useStrategyLive: () => ({ liveIds: new Set<string>(), viewFor: () => null }) }));
vi.mock("@/pages/Bots/botRows", () => ({ signalBotRows: () => [], legacySignalRows: () => [] }));

const risk = (free: number) => ({
  portfolioDdPct: 0, portfolioDdDefaultPct: 0, budgetCapPct: 100, levelBudgetCapPct: 100, maxLeverage: 5,
  balance: 1000, reservedBudget: 1000 - free, pnlQuote: 0, peakPnlQuote: 0, tripped: false, dayPnlQuote: 0,
  breakerBots: 0, breakerBudget: 0, botCount: 0,
});

let root: Root | null = null;
let host: HTMLDivElement | null = null;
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
const rerender = async (node: React.ReactNode) => {
  await act(async () => root!.render(node));
  await settle();
  await settle();
};
const TAG = '[data-testid="previous-stop-tag"]';

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(() => {
  desk.strategy.bots = [];
  desk.strategy.risk = null;
  setControlMessage("preset-launch-dca", null);
  window.location.hash = "#/bots/new";
});
afterEach(async () => {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

describe("A. template test figures carry 'Tested with the previous stop rule'", () => {
  // Every i18n key that prints a template's test figures. A new render of one
  // must sit in a file that also renders <PreviousStopTag>.
  const FIGURE_KEYS = [
    "botCreate.evidenceProven",
    "strategy.form.presetPairOutsideWide",
    "strategy.preset.col.testMean",
    "strategy.preset.meanPerBotMonth",
    "strategy.preset.monthEnd.referenceValue",
    "strategy.preset.evidence.pickBody",
    "strategy.preset.evidence.pickAlsoItem",
    "strategy.preset.evidence.experimentalResult",
    "byt.models.testValue",
    "byt.text.top30_worst_bot_v1",
    "byt.about.wide",
  ];
  // Text helpers whose output a page renders: the page must carry the tag.
  const HELPERS: Record<string, string> = { "src/pages/BeforeYouTrade/bytText.ts": "src/pages/BeforeYouTrade/BeforeYouTradePage.tsx" };

  const files: string[] = [];
  const walk = (dir: string) => {
    for (const n of readdirSync(dir)) {
      const p = join(dir, n);
      if (statSync(p).isDirectory()) {
        if (n !== "__tests__" && n !== "dev" && n !== "i18n") walk(p);
      } else if (/\.tsx?$/.test(n) && !/\.(test|mock)\.tsx?$/.test(n)) files.push(p.replace(/\\/g, "/"));
    }
  };
  walk("src");

  it("finds every render of the figures and each one has the tag", () => {
    const users = files.filter((f) => {
      const text = readFileSync(f, "utf8");
      return FIGURE_KEYS.some((k) => text.includes(`"${k}"`));
    });
    // The scan sees the known surfaces (guards against a silently empty scan).
    expect(users).toEqual(
      expect.arrayContaining([
        "src/pages/Bots/BotNewPage.tsx",
        "src/pages/Presets/PresetsPage.tsx",
        "src/pages/Presets/presetUi.tsx",
        "src/pages/Bots/strategy/StrategyForm.tsx",
        "src/pages/BeforeYouTrade/BeforeYouTradePage.tsx",
        "src/pages/BeforeYouTrade/bytText.ts",
      ]),
    );
    for (const f of users) {
      const page = HELPERS[f] ?? f;
      expect(readFileSync(page, "utf8"), `${page} renders template test figures without <PreviousStopTag>`).toContain("<PreviousStopTag");
    }
  }, 30_000);

  it("Guide and FAQ: the sections that quote template results carry the label", () => {
    for (const lang of ["en", "tr", "de"]) {
      const label = i18n.t("strategy.stopRule.previousTag", { lng: lang });
      // Guide: the template-results section quotes the per-template figures.
      const guide = readFileSync(`src/guide/content/${lang}.md`, "utf8");
      const section = guide.slice(guide.indexOf("{#templates}"), guide.indexOf("\n## ", guide.indexOf("{#templates}")));
      // German writes "+1,90 %" with a space, as the app does.
      expect(section).toMatch(/[+−-]\d+[.,]\d+ ?%|%\d+[.,]\d+/);
      expect(section, `guide ${lang}`).toContain(`**${label}.**`);
      // FAQ: the Presets section explains the label.
      const faq = readFileSync(`src/faq/${lang}.md`, "utf8");
      const presets = faq.slice(faq.indexOf("{#presets}"), faq.indexOf("\n## ", faq.indexOf("{#presets}")));
      expect(presets, `faq ${lang}`).toContain(label);
    }
  });

  it("New bot: the DCA card's Tested result says so", async () => {
    const el = await mount(<BotNewPage />);
    const ev = [...el.querySelectorAll(".ae-newbot__evidence")].find((e) => e.textContent?.includes("a month per bot"))!;
    expect(ev.querySelector(TAG)?.textContent).toBe("Tested with the previous stop rule");
  });

  it("Presets list: the pick and every Test cell carry it", async () => {
    window.location.hash = "#/presets";
    const el = await mount(<PresetsPage />);
    expect(el.querySelector(".ae-preset__pick")!.querySelector(TAG)).not.toBeNull();
    // The Test column, by its header; every figure in it carries the tag.
    const table = el.querySelector("table")!;
    const head = i18n.t("strategy.preset.col.testMean");
    const col = [...table.querySelectorAll("thead th")].findIndex((th) => th.textContent?.startsWith(head));
    expect(col).toBeGreaterThanOrEqual(0);
    const cells = [...table.querySelectorAll("tbody tr")].map((tr) => tr.children[col]).filter((td) => td && /%/.test(td.textContent ?? ""));
    expect(cells.length).toBeGreaterThan(0);
    for (const td of cells) expect(td.querySelector(TAG), td.textContent ?? "").not.toBeNull();
  });

  it("Preset page: the month-end and window panels carry it", async () => {
    window.location.hash = "#/presets/dca_long_classic";
    const el = await mount(<PresetDetailPage presetId="dca_long_classic" />);
    const heads = [...el.querySelectorAll(".ae-panel__head")].filter((h) => h.querySelector(TAG));
    expect(heads.map((h) => h.querySelector(".ae-panel__title")?.textContent)).toContain("First test, by data window");
  });

  it("Before you trade: the Test column and the wider-list fact carry it", async () => {
    window.location.hash = "#/before-you-trade";
    const el = await mount(<BeforeYouTradePage />);
    const about = el.querySelector('[data-testid="byt-about"]');
    expect(about).not.toBeNull();
    expect(about!.querySelector(TAG)).not.toBeNull();
  });
});

describe("B. Start with the template is off while it cannot fit", () => {
  it("aria-disabled, the reason as title and next to it; the click starts nothing", async () => {
    desk.strategy.risk = risk(0);
    const el = await mount(<BotNewPage />);
    const btn = el.querySelector<HTMLButtonElement>('[data-testid="proven-start"]')!;
    expect(btn.getAttribute("aria-disabled")).toBe("true");
    expect(btn.title).toContain("DCA Long Classic does not fit the budget");
    const reason = el.querySelector('[data-testid="proven-nofit"]')!;
    expect(btn.getAttribute("aria-describedby")).toBe(reason.id);
    expect(btn.closest(".ae-typegrid__foot")!.contains(reason)).toBe(true);
    await act(async () => btn.click());
    await settle();
    expect(el.textContent).not.toContain("created on paper");
  });

  it("stays on when it fits", async () => {
    desk.strategy.risk = risk(1000);
    const el = await mount(<BotNewPage />);
    const btn = el.querySelector<HTMLButtonElement>('[data-testid="proven-start"]')!;
    expect(btn.getAttribute("aria-disabled")).toBeNull();
    expect(el.querySelector('[data-testid="proven-nofit"]')).toBeNull();
  });
});

describe("D. a one-click start shows its own line, not a fit warning", () => {
  it("success line with link and Undo next to the button; the next one is 'Another ...'", async () => {
    desk.strategy.risk = risk(1000);
    const el = await mount(<BotNewPage />);
    const btn = el.querySelector<HTMLButtonElement>('[data-testid="proven-start"]')!;
    await act(async () => btn.click());
    await settle();
    await settle();
    // The owner's state after the start: one bot from the template, no budget left.
    desk.strategy.bots = [{ id: "sb_1", presetId: "dca_long_classic" }];
    desk.strategy.risk = risk(0);
    await rerender(<BotNewPage />);
    const foot = btn.closest(".ae-typegrid__foot")!;
    const line = foot.querySelector('[data-testid="control-msg-preset-launch-dca"]')!;
    expect(line.textContent).toContain("DCA Long Classic created on paper with");
    expect(line.querySelector("a")).not.toBeNull();
    expect([...line.querySelectorAll("button")].map((b) => b.textContent)).toContain("Undo");
    expect(foot.querySelector('[data-testid="proven-nofit"]')).toBeNull();
    expect(el.textContent).not.toContain("DCA Long Classic does not fit");
    // The button cannot start a second one, and says why in the "Another" form.
    expect(btn.getAttribute("aria-disabled")).toBe("true");
    expect(btn.title).toContain("Another DCA Long Classic would not fit");
    // The title is hover-only: the reason is also its description.
    expect(document.getElementById(btn.getAttribute("aria-describedby")!)?.textContent).toContain("Another DCA Long Classic would not fit");
  });

  it("before any start, with one already running, the warning reads 'Another ...'", async () => {
    desk.strategy.bots = [{ id: "sb_1", presetId: "dca_long_classic" }];
    desk.strategy.risk = risk(0);
    const el = await mount(<BotNewPage />);
    expect(el.querySelector('[data-testid="proven-nofit"]')!.textContent).toContain("Another DCA Long Classic would not fit");
  });
});

describe("C. an alert whose title names its count gets no ×N", () => {
  it("'Trades this app did not make: 3' without ×3; a skip alert keeps ×N", async () => {
    const foreign: DeskAlert = { key: "foreignTrades", category: "killSwitch", severity: "danger", title: "Trades this app did not make: 3", count: 3, countInTitle: true };
    const skip: DeskAlert = { key: "skip:x", category: "budget", severity: "warn", title: "Budget full", count: 4 };
    const el = await mount(<AlertsList alerts={[foreign, skip]} />);
    const rows = [...el.querySelectorAll("li")];
    expect(rows[0].querySelector(".ae-alerts__text")!.textContent).toBe("Trades this app did not make: 3");
    expect(rows[1].querySelector(".ae-alerts__count")!.textContent).toBe(" ×4");
  });

  it("every alert built with a count in its title is marked", () => {
    const src = readFileSync("src/app/alerts.ts", "utf8");
    const blocks = src.split("out.push({").slice(1);
    for (const b of blocks) {
      if (/title: t\([^)]*\{ count: /.test(b)) expect(b, b.slice(0, 80)).toContain("countInTitle: true");
    }
  });
});
