// @vitest-environment jsdom
// Paper without an account (owner, 22 Dec 2026): what a signed-out desk shows.
import { act, type ComponentProps, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { Header } from "@/app/AppShell/Header";
import { StatusBar } from "@/app/AppShell/StatusBar";
import type { DeskContextValue } from "@/app/DeskProvider";
import { MarketDataSignIn } from "@/components/Membership/SignInLine/SignInLine";
import { ControlMessageBody } from "@/components/BotControls/BotControls";
import { SAMPLE_DESK_CONTEXT, SAMPLE_SIGNED_OUT_CONTEXT } from "@/dev/shot/shot.mock";
import { refusalMessage } from "@/lib/botControl";
import { needsSignIn } from "@/lib/signIn";
import { BacktestPage } from "@/pages/Backtest/BacktestPage";
import { CrashReplay } from "@/pages/Risk/CrashReplay";
import { PortfolioRisk } from "@/pages/Risk/PortfolioRisk";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((query: string) =>
  ({ matches: false, media: query, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);

const ctx = vi.hoisted(() => ({ value: null as unknown as DeskContextValue }));
vi.mock("@/app/DeskProvider", () => ({ useDeskContext: () => ctx.value }));
const sign = vi.hoisted(() => vi.fn());
vi.mock("@/lib/signIn", async (orig) => ({ ...(await orig<object>()), openSignIn: sign }));

const HEADER = { title: "Dashboard" } as unknown as ComponentProps<typeof Header>;

let root: Root;
let host: HTMLDivElement;
beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(() => {
  ctx.value = SAMPLE_SIGNED_OUT_CONTEXT;
  sign.mockClear();
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
});
const show = (node: ReactNode) => act(async () => root.render(node));
const signInButtons = () => [...host.querySelectorAll("button")].filter((b) => b.textContent === "Sign in");
const pressSignIn = async () => {
  await act(async () => signInButtons()[0].click());
  expect(sign).toHaveBeenCalledTimes(1);
};

describe("a signed-out desk", () => {
  it("the header offers Sign in, and the account once signed in", async () => {
    await show(<Header {...HEADER} />);
    await pressSignIn();
    ctx.value = SAMPLE_DESK_CONTEXT;
    await show(<Header key="in" {...HEADER} />);
    expect(signInButtons()).toHaveLength(0);
    expect(host.querySelector(".ae-header__account")).not.toBeNull();
  });

  it("the status bar says Not signed in, without an alarm", async () => {
    await show(<StatusBar />);
    expect(host.textContent).toContain("Not signed in");
    expect(host.textContent).not.toContain("Unknown");
  });

  it("Backtest says what it needs and swaps Run for Sign in", async () => {
    await show(<BacktestPage />);
    expect(host.textContent).toContain("Backtests use candle history from ribqa.com.");
    await pressSignIn();
  });

  it("the crash replay offers Sign in and no run button", async () => {
    await show(<CrashReplay />);
    expect(host.querySelector('[data-testid="sign-in-line"]')).not.toBeNull();
    expect([...host.querySelectorAll("button")].map((b) => b.textContent)).toEqual(["Sign in"]);
  });

  it("portfolio stress asks for a sign-in only when beta could not be read", async () => {
    const snapshot = SAMPLE_DESK_CONTEXT.riskView.snapshot!;
    const at = (betaError: string | null) =>
      ({
        ...SAMPLE_SIGNED_OUT_CONTEXT,
        riskView: { ...SAMPLE_DESK_CONTEXT.riskView, snapshot: { ...snapshot, exposures: snapshot.exposures.map((r) => ({ ...r, betaError })) } },
      }) as DeskContextValue;
    ctx.value = at("historySignIn");
    await show(<PortfolioRisk />);
    expect(signInButtons()).toHaveLength(1);
    ctx.value = at(null);
    await show(<PortfolioRisk key="b" />);
    expect(signInButtons()).toHaveLength(0);
  });

  it("market data: said only at the levels that refuse an entry without it", async () => {
    const risk = SAMPLE_SIGNED_OUT_CONTEXT.risk;
    const at = (frThresholdPct: number, level: "cautious" | "balanced") =>
      ({ ...SAMPLE_SIGNED_OUT_CONTEXT, risk: { ...risk, state: { ...risk.state!, limits: { ...risk.state!.limits, frThresholdPct, level } } } }) as DeskContextValue;
    ctx.value = at(0.05, "cautious");
    await show(<MarketDataSignIn />);
    expect(host.textContent).toContain("At the Cautious risk level");
    ctx.value = at(0.1, "balanced");
    await show(<MarketDataSignIn key="b" />);
    expect(host.textContent).toBe("");
    ctx.value = { ...at(0.05, "cautious"), membership: SAMPLE_DESK_CONTEXT.membership };
    await show(<MarketDataSignIn key="c" />);
    expect(host.textContent).toBe("");
  });

  it("a Live start refused for the account says so with Sign in beside it", async () => {
    await show(<ControlMessageBody m={refusalMessage(i18n.t.bind(i18n), "membershipInactive", null)} />);
    expect(host.textContent).toContain("Live needs a signed-in, active ribqa.com account.");
    await pressSignIn();
  });

  it("only session refusals ask for a sign-in", () => {
    expect(needsSignIn("historySignIn")).toBe(true);
    expect(needsSignIn("linkSignInFirst|x")).toBe(true);
    for (const c of ["historyEmpty", "rateLimited", "", null, undefined]) expect(needsSignIn(c)).toBe(false);
  });
});
