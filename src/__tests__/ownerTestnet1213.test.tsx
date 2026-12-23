// @vitest-environment jsdom
/**
 * Owner's 0.4.0 TESTNET findings, 13 Dec 2026: the destructive control sits
 * apart from the primary, the State filter counts what the rows show, the
 * pair stays, and one paused state has one wording.
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import i18n from "@/i18n";
import { SAMPLE_DESK, SAMPLE_DESK_CONTEXT, SAMPLE_DESK_STATUS, SAMPLE_STRATEGY, SAMPLE_STRATEGY_BOTS } from "@/dev/shot/shot.mock";
import { BotControlGroup } from "@/components/BotControls/BotControls";
import { readFileSync } from "node:fs";
import type { StrategyBotView } from "@/lib/ipc/strategy/strategy";
import { runStateText } from "@/lib/strategyText";
import { BotsPage } from "@/pages/Bots/BotsPage";
import { strategyStateKey } from "@/pages/Bots/botStateKey";
import { strategyControlState } from "@/pages/Bots/strategy/StrategyControls";
import { resetPendingDeletes } from "@/lib/softDelete";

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

const mount = async (node: React.ReactNode) => {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(node));
};

/** Two paper DCA bots, both paused with their cycle open (the owner's screen). */
const pausedOpen = (b: StrategyBotView, id: string): StrategyBotView => ({
  ...b,
  id,
  acceptingNewCycles: false,
  runState: "stopped",
  stopPause: null,
});
const afterStop = (b: StrategyBotView): StrategyBotView => ({
  ...b,
  id: "sb_afterstop",
  acceptingNewCycles: false,
  runState: "stopped",
  openCycle: null,
  stopPause: { atMs: 1, exit: "sl", seq: 3, price: 90, pnlQuote: -12 },
});

describe("1. the destructive control never sits under or over the primary", () => {
  it("renders the primary first and the destructive action last, on one non-wrapping line", async () => {
    const noop = vi.fn();
    await mount(
      <BotControlGroup
        state={{ kind: "running", label: "Running" }}
        size="xs"
        buttons={[
          { id: "stopClose", label: "Stop and close position", tip: "", variant: "danger", onClick: noop },
          { id: "pause", label: "Pause new entries", tip: "", variant: "secondary", onClick: noop },
        ]}
      />,
    );
    const btns = host!.querySelector(".ae-botctl__btns")!;
    expect([...btns.querySelectorAll("button")].map((b) => b.dataset.control)).toEqual(["pause", "stopClose"]);
    expect(btns.querySelector("[data-control=stopClose]")!.hasAttribute("data-destructive")).toBe(true);
    expect(btns.querySelector("[data-control=pause]")!.hasAttribute("data-destructive")).toBe(false);
    // The red outline: the danger variant, not a filled button.
    expect(btns.querySelector("[data-control=stopClose]")!.className).toContain("ae-btn--danger");
  });

  it("keeps 12px between targets, never wraps them, and makes each at least 32px tall", () => {
    const botControlsCss = readFileSync("src/components/BotControls/BotControls.css", "utf8").replace(/\r\n/g, "\n");
    const rule = (sel: string) => {
      const at = botControlsCss.indexOf(`${sel} {`);
      expect(at, sel).toBeGreaterThanOrEqual(0);
      return botControlsCss.slice(at, botControlsCss.indexOf("}", at));
    };
    const btns = rule(".ae-botctl__btns");
    expect(btns).toContain("flex-wrap: nowrap");
    expect(btns).toContain("gap: var(--space-3)"); // 12px
    expect(rule('.ae-botctl[data-size="xs"] .ae-botctl__btns > .ae-btn')).toContain("min-height: 32px");
    expect(rule('.ae-botctl[data-size="sm"] .ae-botctl__btns > .ae-btn')).toContain("min-height: 36px");
  });
});

describe("2. the State filter counts what the rows show", () => {
  const stateOptions = () => {
    const group = [...host!.querySelectorAll(".ae-filter")].find((el) => el.querySelector(".ae-filter__label")?.textContent === "State")!;
    return Object.fromEntries(
      [...group.querySelectorAll(".ae-filter__opt")].map((el) => [el.querySelector(".ae-filter__text")!.textContent, Number(el.querySelector(".ae-filter__count")?.textContent ?? "NaN")]),
    );
  };
  const render = async (bots: StrategyBotView[]) => {
    const ctx: DeskContextValue = {
      ...SAMPLE_DESK_CONTEXT,
      desk: { ...SAMPLE_DESK, status: { ...SAMPLE_DESK_STATUS, tradingview: null, pine: null, futures: null, spot: null, pump: null } },
      strategy: { ...SAMPLE_STRATEGY, bots },
    };
    await mount(
      <DeskContextProvider value={ctx}>
        <BotsPage />
      </DeskContextProvider>,
    );
  };

  it("two paused bots with an open cycle are not counted as Running", async () => {
    await render([pausedOpen(SAMPLE_STRATEGY_BOTS[0], "sb_p1"), pausedOpen(SAMPLE_STRATEGY_BOTS[1], "sb_p2")]);
    const opts = stateOptions();
    expect(opts["Running"]).toBe(0);
    expect(opts["Paused: no new entries"]).toBe(2);
    // The rows say the same.
    expect(host!.textContent!.split("Paused: no new entries").length - 1).toBeGreaterThanOrEqual(2);
  });

  it("lists Stopped, Stopped: daily stop and Paused after stop-loss, each with its own count", async () => {
    await render([afterStop(SAMPLE_STRATEGY_BOTS[0]), { ...SAMPLE_STRATEGY_BOTS[1], id: "sb_stopped", acceptingNewCycles: false, runState: "stopped", openCycle: null, stopPause: null }]);
    const opts = stateOptions();
    expect(opts["Paused after stop-loss"]).toBe(1);
    expect(opts["Stopped"]).toBe(1);
    expect(opts["Stopped: daily stop"]).toBe(0);
    expect(opts["Running"]).toBe(0);
  });

  it("the same key decides the chip and the filter", () => {
    const t = i18n.t.bind(i18n);
    for (const v of [pausedOpen(SAMPLE_STRATEGY_BOTS[0], "a"), afterStop(SAMPLE_STRATEGY_BOTS[0]), SAMPLE_STRATEGY_BOTS[0]]) {
      const key = strategyStateKey(v, null);
      const label = strategyControlState(t, v, null).label;
      if (key === "pausedOpen") expect(label).toBe("Paused: no new entries");
      if (key === "pausedAfterStop") expect(label).toBe("Paused after stop-loss");
      if (key === "running") expect(label.startsWith("Running")).toBe(true);
    }
  });
});

describe("3. the pair always shows, under the name (22 Dec 2026); a long name truncates with its full text in a title", () => {
  it("DCA and Grid rows keep the pair and the result, and title the name", async () => {
    const long = { ...SAMPLE_STRATEGY_BOTS[0], name: "A very long DCA bot name that would push the symbol out of the table" };
    const ctx: DeskContextValue = {
      ...SAMPLE_DESK_CONTEXT,
      strategy: { ...SAMPLE_STRATEGY, bots: [long] },
    };
    await mount(
      <DeskContextProvider value={ctx}>
        <BotsPage />
      </DeskContextProvider>,
    );
    const heads = [...host!.querySelectorAll("th")].map((th) => th.textContent);
    expect(heads).toContain("Total (closed + open)");
    const link = host!.querySelector(`a.ae-namecell__name[title="${long.name}"]`);
    expect(link).not.toBeNull();
    expect(host!.querySelector("[data-testid=bot-pair]")!.textContent).toContain(long.symbol);
  });
});

describe("5. one paused state, one wording", () => {
  it("the state text everywhere is the control chip's words", () => {
    const t = i18n.t.bind(i18n);
    const v = pausedOpen(SAMPLE_STRATEGY_BOTS[0], "sb_p1");
    expect(runStateText(t, v)).toBe("Paused: no new entries");
    expect(strategyControlState(t, v, null).label).toBe("Paused: no new entries");
    expect(i18n.exists("strategy.state.closingOnly")).toBe(false);
  });
});
