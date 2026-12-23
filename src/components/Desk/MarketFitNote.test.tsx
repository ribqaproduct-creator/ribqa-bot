// @vitest-environment jsdom
// What a DCA / Grid bot's side means now (owner, Dec 2026): which way it
// gains, where BTC sits against its 50-day average, and an unchanged
// template's test averages in months BTC rose and fell. Facts, no verdict.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import type { MarketTrend } from "@/lib/ipc/market/trend";
import type { StrategyBotView } from "@/lib/ipc/strategy/strategy";

const BELOW: MarketTrend = {
  state: "down",
  sinceMs: 0,
  days: 22,
  close: 64150,
  sma50: 80225,
  gapPct: -20,
  change30dPct: -12.5,
  checkedAtMs: Date.now(),
};
const ABOVE: MarketTrend = { ...BELOW, state: "up", close: 90000, gapPct: 12.18 };
const m = vi.hoisted(() => ({ reading: { trend: null, error: null } as { trend: unknown; error: string | null } }));
vi.mock("@/lib/ipc/market/useMarketTrend", () => ({ useMarketTrend: () => m.reading }));

import { BotFitNote, joinNotes, MarketFitNote, useBotFitLine } from "./MarketTrend";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
let host: HTMLDivElement | null = null;

async function mount(node: React.ReactNode) {
  if (!host) {
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
  }
  await act(async () => root!.render(<>{node}</>));
  return host;
}
const note = () => host!.querySelector<HTMLElement>('[data-testid="market-fit"]');

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(() => {
  m.reading = { trend: BELOW, error: null };
});
afterEach(async () => {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
  await i18n.changeLanguage("en");
});

describe("the note's facts", () => {
  it("a long template with BTC below: warns, with the approved sentences and its own averages", async () => {
    await mount(<MarketFitNote side="long" templateId="dca_long_classic" />);
    expect(note()!.dataset.tone).toBe("warn");
    // The result is the visible line; the full reading waits closed under Details.
    expect(note()!.textContent).toMatch(/^Warning: BTC is now below/);
    expect(note()!.querySelector("[data-testid=market-fit-summary]")!.textContent).toBe(
      "BTC is now below its 50-day average. Test average: +3.4% in months BTC rose, -5.7% in months BTC fell.",
    );
    expect(note()!.querySelector("details")!.open).toBe(false);
    expect(note()!.querySelector("details")!.textContent).toContain(
      "This bot gains when the market rises. BTC is now below its 50-day average (-20.00% at the last daily close). " +
        "In our test (Dec 2024 to Oct 2026) this template averaged +3.4% in the 11 months BTC rose and -5.7% in the 12 months BTC fell. " +
        "This test used the current stop rule and counts every month equally. Whether a month rose or fell is known only after it ends.",
    );
    // The mark is a shape with a spoken word, so the warning does not rest on colour.
    expect(note()!.querySelector("svg[aria-hidden]")).toBeTruthy();
  });

  it("the same template with BTC above is information, not a warning", async () => {
    m.reading = { trend: ABOVE, error: null };
    await mount(<MarketFitNote side="long" templateId="dca_long_classic" />);
    expect(note()!.dataset.tone).toBe("info");
    expect(note()!.textContent).toContain("BTC is now above its 50-day average (+12.18% at the last daily close).");
    expect(note()!.textContent).not.toContain("Warning");
  });

  it("a short warns above the average and not below it", async () => {
    await mount(<MarketFitNote side="short" templateId="grid_short" />);
    expect(note()!.dataset.tone).toBe("info");
    expect(note()!.textContent).toContain("This bot gains when the market falls.");
    expect(note()!.textContent).toContain("averaged -7.1% in the 11 months BTC rose and +6.4% in the 12 months BTC fell");
    m.reading = { trend: ABOVE, error: null };
    await mount(<MarketFitNote side="short" />);
    expect(note()!.dataset.tone).toBe("warn");
  });

  it("a custom or edited bot gets the side and BTC, no figures", async () => {
    await mount(<MarketFitNote side="long" />);
    expect(note()!.textContent).toContain("This bot gains when the market rises. BTC is now below");
    expect(note()!.textContent).not.toMatch(/our test|averaged|month/);
  });

  it("a neutral grid claims no side, never warns, and its average was negative either way", async () => {
    for (const trend of [BELOW, ABOVE]) {
      m.reading = { trend, error: null };
      await mount(<MarketFitNote side="neutral" templateId="grid_neutral" />);
      expect(note()!.dataset.tone).toBe("info");
      expect(note()!.textContent).not.toContain("gains when");
      expect(note()!.textContent).toContain("lost on average either way: -1.2% in the 11 months BTC rose and -1.7% in the 12 months BTC fell");
    }
  });

  it("without BTC data it says so, claims no state, never warns, and keeps the rest", async () => {
    m.reading = { trend: null, error: "trendUnavailable" };
    await mount(<MarketFitNote side="long" templateId="dca_long_classic" />);
    expect(note()!.dataset.tone).toBe("info");
    expect(note()!.textContent).toContain("BTC data is not available right now");
    expect(note()!.textContent).not.toMatch(/BTC is now/);
    expect(note()!.textContent).toContain("+3.4%");
    // Still loading: no state and no failure either.
    m.reading = { trend: null, error: null };
    await mount(<MarketFitNote side="long" />);
    expect(note()).toBeNull();
    await mount(<MarketFitNote side="long" templateId="dca_long_classic" />);
    expect(note()!.querySelector("[data-testid=market-fit-summary]")!.textContent).toBe("Test average: +3.4% in months BTC rose, -5.7% in months BTC fell.");
  });

  it("gives no verdict, forecast or live announcement, in every language", async () => {
    for (const lang of ["en", "tr", "de", "es", "hi", "id", "pt-BR", "ru", "vi"]) {
      await i18n.changeLanguage(lang);
      for (const compact of [false, true]) {
        await mount(<MarketFitNote compact={compact} side="long" templateId="dca_long_classic" />);
        const text = note()!.textContent ?? "";
        expect(text, lang).not.toMatch(/trend\.fit|\{\{/);
        expect(text, lang).toMatch(/3[.,]4/);
        expect(text, lang).toMatch(/5[.,]7/);
        expect(note()!.closest("[aria-live], [role=alert], [role=status]")).toBeNull();
      }
    }
    const en = JSON.stringify(i18n.getResource("en", "translation", "trend.fit"));
    expect(en).not.toMatch(/suitable|wrong|safe|smart|optimal|optimi[sz]ed|\bAI\b|will /i);
  });
});

describe("the long-grid gate (15 Nov 2026)", () => {
  it("is offered in the warning and switches on from it", async () => {
    const set = vi.fn();
    const el = await mount(<MarketFitNote side="long" gate={{ on: false, set }} />);
    const button = [...el.querySelectorAll("button")].find((b) => b.textContent === "Hold new cycles while the close is below the average");
    expect(button).toBeTruthy();
    await act(async () => button!.click());
    expect(set).toHaveBeenCalledWith(true);
  });

  it("says the cycles wait once the gate is on", async () => {
    const el = await mount(<MarketFitNote side="long" gate={{ on: true, set: vi.fn() }} />);
    expect(el.textContent).toContain("New cycles wait while the close is below the average.");
    expect(el.querySelector("button")).toBeNull();
  });

  it("is not offered without a gate, nor before the gate itself would hold", async () => {
    const el = await mount(<MarketFitNote side="long" />);
    expect(el.querySelector("button")).toBeNull();
    // Below on the first close only: the note warns, the gate's confirmed state is still "up".
    m.reading = { trend: { ...BELOW, state: "up", gapPct: -0.4 }, error: null };
    await mount(<MarketFitNote side="long" gate={{ on: false, set: vi.fn() }} />);
    expect(note()!.dataset.tone).toBe("warn");
    expect(el.querySelector("button")).toBeNull();
  });
});

type FitBot = Pick<StrategyBotView, "side" | "runState" | "acceptingNewCycles" | "presetId" | "presetUnchanged">;
const running: FitBot = { side: "long", runState: "inCycle", acceptingNewCycles: true, presetId: "dca_long_classic", presetUnchanged: true };
const stopped: FitBot = { ...running, runState: "stopped", acceptingNewCycles: false };

function Row({ v }: { v: FitBot }) {
  const line = useBotFitLine();
  return <div>{line(v)}</div>;
}

describe("on bots", () => {
  it("a running bot shows the line only once BTC moves to the other side, and drops it after", async () => {
    m.reading = { trend: ABOVE, error: null };
    for (const node of [<Row v={running} />, <BotFitNote view={running as StrategyBotView} />]) {
      m.reading = { trend: ABOVE, error: null };
      await mount(node);
      expect(note()).toBeNull();
      m.reading = { trend: BELOW, error: null };
      await mount(<div key="x">{node}</div>);
      expect(note()!.dataset.tone).toBe("warn");
      m.reading = { trend: ABOVE, error: null };
      await mount(node);
      expect(note()).toBeNull();
    }
  });

  it("a bot that can be started always shows it; an ended one never", async () => {
    m.reading = { trend: ABOVE, error: null };
    await mount(<Row v={stopped} />);
    expect(note()!.dataset.tone).toBe("info");
    expect(note()!.textContent).toContain("+3.4%");
    m.reading = { trend: BELOW, error: null };
    await mount(<Row v={{ ...running, runState: "dead" }} />);
    expect(note()).toBeNull();
  });

  it("an edited or pre-0.4.0 template bot gets no figures", async () => {
    await mount(<Row v={{ ...stopped, presetUnchanged: false }} />);
    expect(note()!.textContent).toBe("Warning: BTC is now below its 50-day average.");
    // A custom neutral grid has nothing to say, and leaves no empty note row.
    await mount(<Row v={{ ...stopped, side: "neutral", presetUnchanged: false }} />);
    expect(note()).toBeNull();
  });

  it("with BTC data down the list stays quiet on running bots, the bot page says so", async () => {
    m.reading = { trend: null, error: "trendUnavailable" };
    await mount(<Row v={running} />);
    expect(note()).toBeNull();
    await mount(<BotFitNote view={running as StrategyBotView} />);
    expect(note()!.textContent).toContain("BTC data is not available right now");
    await mount(<BotFitNote view={{ ...running, side: "neutral" } as StrategyBotView} />);
    expect(note()).toBeNull();
  });

  it("a row keeps its control message and adds the BTC line", () => {
    expect(joinNotes(null, null)).toBeNull();
    expect(joinNotes("said", null)).toBe("said");
    expect(joinNotes(undefined, "line")).toBe("line");
  });
});
