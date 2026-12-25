// @vitest-environment jsdom
/**
 * 24 Dec 2026 (owner): "Report a problem" shows the whole report before it is
 * sent, and an open DCA deal shows its age with what became of the paper
 * farm's deals of that age.
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import { ReportProblem } from "@/components/ReportProblem/ReportProblem";
import { SAMPLE_DESK_CONTEXT, SAMPLE_STRATEGY_BOTS } from "@/dev/shot/shot.mock";
import i18n from "@/i18n";
import { agePassed, shares, type DealLife, type DealMark } from "@/lib/ipc/strategy/dealLife";
import type { StrategyStats } from "@/lib/ipc/strategy/strategy";
import { DealAgeNote } from "@/pages/Bots/strategy/DealAgeNote";
import { StrategyBotDetail } from "@/pages/Bots/strategy/StrategyBotDetail";

const ipc = vi.hoisted(() => ({ send: vi.fn(), life: vi.fn() }));
vi.mock("@/lib/ipc/app/report", () => ({ sendReport: ipc.send }));
vi.mock("@/lib/ipc/strategy/dealLife", async (orig) => ({ ...(await orig<object>()), dealLife: ipc.life }));
const STATS: StrategyStats = { bots: 1, cycles: 9, winRate: 1, meanCycleReturnPct: 0.1, medianCycleReturnPct: 0.1, returnPerDayOfCapitalPct: 0.1, totalPnlQuote: 9, totalPnlPct: 0.9, maxDrawdownPct: 1, exits: {}, feesPctOfBudget: 0, fundingPctOfBudget: 0, safetyOrdersFilledMean: null, gridClosingFillsPerCycle: null, utilisationInPosition: 1, utilisationCommitted: 1 };
vi.mock("@/lib/ipc/strategy/strategy", async (orig) => ({ ...(await orig<object>()), strategyStats: async () => STATS }));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
  this.open = true;
};
HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
  this.open = false;
  this.dispatchEvent(new Event("close"));
};

const H = 3_600_000;
const mark = (m: Partial<DealMark>): DealMark => ({ side: "long", hours: 72, deals: 148, profit: 98, loss: 7, open: 43, enough: true, ...m });
const table = (marks: DealMark[]): DealLife => ({ dataEnd: "x", firstMonth: "2027-01", marks });

let root: Root;
let host: HTMLDivElement;
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 40))));
async function show(node: React.ReactNode) {
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
  await act(async () => root.render(<DeskContextProvider value={SAMPLE_DESK_CONTEXT as DeskContextValue}>{node}</DeskContextProvider>));
  await settle();
}
const button = (text: string) => [...host.querySelectorAll("button")].find((b) => b.textContent === text)!;
const click = (el: HTMLElement) => act(async () => el.click());
async function type(el: HTMLInputElement | HTMLTextAreaElement, value: string) {
  const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  await act(async () => {
    Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
}
const msg = () => host.querySelector("textarea")!;
const preview = () => host.querySelector("pre")!.textContent!;

beforeAll(() => i18n.changeLanguage("en"));
beforeEach(() => {
  ipc.send.mockReset().mockResolvedValue(undefined);
  ipc.life.mockReset().mockResolvedValue(table([]));
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
});

describe("Report a problem", () => {
  it("shows everything it sends, and sends nothing else", async () => {
    await show(<ReportProblem />);
    await click(button("Report a problem"));
    await type(msg(), "The Summary card stays empty");
    await type(host.querySelector<HTMLInputElement>('input[type="email"]')!, "a@example.test");
    expect(ipc.send).not.toHaveBeenCalled();
    const shown = preview();
    await click(button("Send"));
    const sent = ipc.send.mock.calls[0][0];
    expect(shown).toBe(`${sent.message}\n\n--\nReply to: ${sent.replyTo}\n\n${sent.details}`);
    expect(sent.details).toContain("ribqa bot ");
    expect(sent.details).not.toMatch(/Users|AppData|desk/i);
    expect(host.querySelector('[role="status"]')!.textContent).toBe("Sent. We will answer by email.");
  });

  it("leaves the details out when they are unticked", async () => {
    await show(<ReportProblem />);
    await click(button("Report a problem"));
    await type(msg(), "The Summary card stays empty");
    await click(host.querySelector<HTMLInputElement>('input[type="checkbox"]')!);
    expect(preview()).not.toContain("ribqa bot ");
    await click(button("Send"));
    expect(ipc.send.mock.calls[0][0].details).toBe("");
    await click(button("Close"));
    await click(button("Report a problem"));
    await click(host.querySelector<HTMLInputElement>('input[type="checkbox"]')!);
  });

  it("refuses an API key and a report without words", async () => {
    await show(<ReportProblem />);
    await click(button("Report a problem"));
    await type(msg(), `my key ${"aB3".repeat(21)} fails`);
    await click(button("Send"));
    expect(host.textContent).toContain("This looks like it holds an API key, secret or password.");
    expect(msg().getAttribute("aria-invalid")).toBe("true");
    expect(document.activeElement).toBe(msg());
    await type(msg(), "short");
    await click(button("Send"));
    expect(host.textContent).toContain("Write 10 to 4000 characters.");
    expect(ipc.send).not.toHaveBeenCalled();
  });

  it("shows Rust's refusal of a passphrase at the message, not as a failed send", async () => {
    ipc.send.mockRejectedValueOnce("reportHasKey");
    await show(<ReportProblem />);
    await click(button("Report a problem"));
    await type(msg(), "my passphrase is purplehorsewagon");
    await click(button("Send"));
    await settle();
    expect(host.textContent).toContain("remove the long code, or the word after");
    expect(host.querySelector('[role="alert"]')).toBeNull();
    expect(msg().getAttribute("aria-invalid")).toBe("true");
    expect(document.activeElement).toBe(msg());
  });

  it("keeps the text when sending fails or the dialog closes", async () => {
    ipc.send.mockRejectedValue("reportFailed");
    await show(<ReportProblem />);
    await click(button("Report a problem"));
    await type(msg(), "The Summary card stays empty");
    await click(button("Send"));
    expect(host.querySelector('[role="alert"]')!.textContent).toContain("The report was not sent. Your text is still here.");
    await click(button("Cancel"));
    await click(button("Report a problem"));
    expect(msg().value).toBe("The Summary card stays empty");
    await type(msg(), "");
  });
});

describe("Age of an open deal", () => {
  it("picks the highest age passed and shares that add up to 100", () => {
    expect([23, 25, 73, 200, 900].map((h) => agePassed(h * H))).toEqual([null, 24, 72, 168, 336]);
    expect(shares(mark({}))).toEqual({ profit: 66, loss: 5, open: 29 });
    for (const [profit, loss, open] of [[1, 1, 1], [5, 5, 190], [33, 33, 34], [0, 0, 7]]) {
      const s = shares(mark({ deals: profit + loss + open, profit, loss, open }));
      expect(s.profit + s.loss + s.open).toBe(100);
    }
  });

  it("states the counts of the same side, or that there are too few", async () => {
    ipc.life.mockResolvedValue(table([mark({}), mark({ side: "short", deals: 8, profit: 8, loss: 0, open: 0, enough: false })]));
    await show(
      <>
        <DealAgeNote side="long" ageMs={100 * H} />
        <DealAgeNote side="short" ageMs={100 * H} />
      </>,
    );
    expect(host.textContent).toContain("148 deals were still open after day 3. 66% closed in profit, 5% at a loss, 29% are open now.");
    expect(host.textContent).toContain("8 deals so far were still open after day 3. Too few to show how they ended.");
  });

  it("says nothing in the first day or without the table", async () => {
    await show(<DealAgeNote side="long" ageMs={20 * H} />);
    expect(ipc.life).not.toHaveBeenCalled();
    expect(host.textContent).toBe("");
    await act(async () => root.unmount());
    host.remove();
    ipc.life.mockRejectedValue("liveUnavailable");
    await show(<DealAgeNote side="long" ageMs={100 * H} />);
    expect(host.textContent).toBe("");
  });

  it("puts the result with the open cycle next to the win rate", async () => {
    // 100% wins on closed cycles, and a loss once the open one is counted.
    const bot = { ...SAMPLE_STRATEGY_BOTS.find((b) => b.kind === "dca" && b.openCycle)!, budget: 1000, equity: 900 };
    await show(<StrategyBotDetail view={bot} />);
    await settle();
    const labels = [...host.querySelectorAll("dt")].map((d) => d.textContent);
    expect(labels).toContain("Open cycle running for");
    const at = labels.indexOf(i18n.t("strategy.stats.winRate"));
    expect(at).toBeGreaterThan(-1);
    expect(labels[at + 1]).toContain("Result, open cycle included");
    expect(host.querySelectorAll("dd")[at + 1].textContent).toMatch(/100.*10/);
    expect(host.querySelectorAll("dd")[at + 1].textContent).toMatch(/[-−]/);
  });
});
