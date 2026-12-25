// @vitest-environment jsdom
/** UI audit of 25 Dec 2026: the fixes inside the real forms and panels. */
import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import { AccountPanel } from "@/components/Account/AccountPanel/AccountPanel";
import { SAMPLE_DESK, SAMPLE_DESK_CONTEXT, SAMPLE_DESK_STATUS, SAMPLE_RISK } from "@/dev/shot/shot.mock";
import i18n from "@/i18n";
import { clearAllDrafts } from "@/lib/formDraft";
import { strategyDefault, type StrategyConfig } from "@/lib/ipc/strategy/strategy";
import { PineBotPage } from "@/pages/Bots/pine/PineBotPage";
import { StrategyForm } from "@/pages/Bots/strategy/StrategyForm";
import { PortfolioRisk } from "@/pages/Risk/PortfolioRisk";
import { TelegramPanel } from "@/pages/Settings/TelegramPanel";
import { TradingViewTab } from "@/pages/Settings/TradingViewTab";

const ipc = vi.hoisted(() => ({ preview: vi.fn(), tv: vi.fn(), tg: vi.fn(), account: vi.fn(), real: {} as Record<string, (...a: never[]) => Promise<unknown>> }));
vi.mock("@/lib/ipc/strategy/strategy", async (orig) => ({ ...(await orig<object>()), strategyPreview: ipc.preview }));
vi.mock("@/lib/ipc/tvlink/tvlink", async (orig) => {
  const real = await orig<typeof import("@/lib/ipc/tvlink/tvlink")>();
  ipc.real.tv = real.tvStatus;
  return { ...real, tvStatus: ipc.tv };
});
vi.mock("@/lib/ipc/telegram/telegram", async (orig) => {
  const real = await orig<typeof import("@/lib/ipc/telegram/telegram")>();
  ipc.real.tg = real.telegramStatus;
  return { ...real, telegramStatus: ipc.tg };
});
vi.mock("@/lib/ipc/exchange/exchange", async (orig) => ({ ...(await orig<object>()), exchangeAccount: ipc.account }));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((media: string) =>
  ({ matches: false, media, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);
Element.prototype.scrollIntoView ??= () => undefined;

let root: Root | null = null;
let host: HTMLDivElement;
const settle = (ms = 30) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const draw = (node: ReactNode, over: Partial<DeskContextValue> = {}) =>
  act(async () => root!.render(<DeskContextProvider value={{ ...SAMPLE_DESK_CONTEXT, ...over }}>{node}</DeskContextProvider>));
async function show(node: ReactNode, over: Partial<DeskContextValue> = {}) {
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
  await draw(node, over);
  await settle();
}
async function unmount() {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
}
async function type(el: HTMLInputElement | HTMLTextAreaElement, value: string) {
  await act(async () => {
    const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
}
const button = (label: string) => [...host.querySelectorAll("button")].find((b) => b.textContent?.trim() === label)!;
const labelled = (label: string) => {
  const l = [...host.querySelectorAll("label")].find((x) => x.textContent?.trim().startsWith(label))!;
  return (l.querySelector("input") ?? host.querySelector(`#${CSS.escape(l.htmlFor)}`)) as HTMLInputElement;
};

beforeAll(() => i18n.changeLanguage("en"));
beforeEach(() => {
  ipc.preview.mockReset().mockRejectedValue("priceUnavailable");
  ipc.tv.mockReset();
  ipc.tg.mockReset();
  ipc.account.mockReset();
  clearAllDrafts();
});
afterEach(async () => {
  vi.useRealTimers();
  await unmount();
  await i18n.changeLanguage("en");
});

describe("bot form", () => {
  const form = (initial: StrategyConfig) => (
    <StrategyForm kind={initial.params.kind} initial={initial} draftKey="new|test" onSubmit={async () => null} onCancel={() => undefined} onPreview={() => undefined} />
  );

  it("without a current price the settings that start from it are off and say why", async () => {
    await show(form(await strategyDefault("grid", "binance", "BTCUSDT")));
    await settle(400);
    expect(host.textContent).toContain("Needs the current price, which could not be read.");
    const absolute = [...host.querySelectorAll<HTMLButtonElement>('[role="radio"]')].find((b) => b.textContent?.includes(i18n.t("strategy.range.absolute")))!;
    expect(absolute.disabled || absolute.getAttribute("aria-disabled") === "true").toBe(true);
  });

  it("comes back with its edits after the desk was locked", async () => {
    const initial = await strategyDefault("dca", "binance", "BTCUSDT");
    await show(form(initial));
    await type(labelled(i18n.t("strategy.field.name")), "Night shift");
    await unmount();
    await show(form(initial));
    expect(labelled(i18n.t("strategy.field.name")).value).toBe("Night shift");
    expect(host.querySelector('[data-testid="draft-restored"]')).not.toBeNull();
  });

  it("so does an unsaved Pine script", async () => {
    const over = { desk: { ...SAMPLE_DESK, loaded: true, status: { ...SAMPLE_DESK_STATUS, pine: null } } } as Partial<DeskContextValue>;
    await show(<PineBotPage />, over);
    await type(host.querySelector("textarea")!, "indicator('mine')");
    await unmount();
    await show(<PineBotPage />, over);
    expect(host.querySelector("textarea")!.value).toBe("indicator('mine')");
    expect(host.querySelector('[data-testid="draft-restored"]')).not.toBeNull();
  });
});

describe("a background read that failed", () => {
  it.each([
    ["TradingView", "tv", <TradingViewTab key="tv" />],
    ["Telegram", "tg", <TelegramPanel key="tg" />],
  ] as const)("%s: the error goes with the next good read", async (_name, key, panel) => {
    const good = await (ipc.real[key] as () => Promise<object>)();
    const linked = key === "tg" ? { ...good, mode: "own", tokenSet: true } : good;
    ipc[key].mockResolvedValue(linked);
    vi.useFakeTimers();
    host = document.body.appendChild(document.createElement("div"));
    root = createRoot(host);
    await draw(panel);
    await act(async () => void (await vi.advanceTimersByTimeAsync(10)));
    ipc[key].mockRejectedValueOnce("networkDown");
    // Up to the failed read, whatever the panel's poll interval is.
    for (let i = 0; i < 130 && !host.querySelector('[role="alert"]'); i += 1) await act(async () => void (await vi.advanceTimersByTimeAsync(1000)));
    expect(host.querySelector('[role="alert"]')).not.toBeNull();
    for (let i = 0; i < 130 && host.querySelector('[role="alert"]'); i += 1) await act(async () => void (await vi.advanceTimersByTimeAsync(1000)));
    expect(host.querySelector('[role="alert"]')).toBeNull();
  });
});

describe("portfolio risk", () => {
  const view = SAMPLE_DESK_CONTEXT.riskView;

  it("tells a first read, a failed one and old figures apart", async () => {
    await show(<PortfolioRisk />, { riskView: { ...view, snapshot: null, loading: true, error: null } });
    expect(host.textContent).toContain(i18n.t("riskview.loading"));
    await draw(<PortfolioRisk />, { riskView: { ...view, snapshot: null, loading: false, error: "No answer." } });
    expect(host.textContent).not.toContain(i18n.t("riskview.loading"));
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("No answer.");
    await draw(<PortfolioRisk />, { riskView: { ...view, loading: false, error: "No answer." } });
    const old = i18n.t("riskview.oldFigures", { time: "@" }).split("@")[0].trim();
    expect(host.querySelector('[role="alert"]')?.textContent).toContain(old);
  });

  it("an empty alert limit shows the range and cannot be saved", async () => {
    const setViewThresholds = vi.fn(async () => undefined);
    await show(<PortfolioRisk />, { risk: { ...SAMPLE_RISK, setViewThresholds } });
    await type(labelled(i18n.t("riskview.thresholds.singleCoinPct")), "");
    expect(host.textContent).toContain(i18n.t("riskview.thresholds.range", { min: 10, max: 100 }));
    expect(button(i18n.t("riskview.thresholds.save")).disabled).toBe(true);
    await act(async () => button(i18n.t("riskview.thresholds.save")).click());
    expect(setViewThresholds).not.toHaveBeenCalled();
  });
});

describe("account panel", () => {
  it("writes amounts the way the app language does", async () => {
    ipc.account.mockResolvedValue({ totalWalletBalance: 1234.5, availableBalance: 10, totalUnrealizedPnl: 0, positions: [] });
    await i18n.changeLanguage("de");
    await show(<AccountPanel exchangeId="binance" />);
    expect(host.textContent).toContain("1.234,50");
    expect(host.textContent).not.toContain("1,234.50");
  });
});
