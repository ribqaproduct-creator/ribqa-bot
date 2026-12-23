// @vitest-environment jsdom
// First-run review, 22 Dec 2026: what a new user reads before the first bot.
import { act, type ComponentProps, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { Header } from "@/app/AppShell/Header";
import { Sidebar } from "@/app/AppShell/Sidebar";
import type { DeskContextValue } from "@/app/DeskProvider";
import { FirstRunChecklist } from "@/components/Shell/FirstRunChecklist/FirstRunChecklist";
import { VaultLock } from "@/components/Vault/VaultLock/VaultLock";
import { SAMPLE_DESK_CONTEXT, SAMPLE_FIRST_LAUNCH_CONTEXT } from "@/dev/shot/shot.mock";
import { ThemeProvider } from "@/theme/ThemeProvider";
import { StrategyCreatePage } from "@/pages/Bots/StrategyCreatePage";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((query: string) =>
  ({ matches: false, media: query, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);

const ctx = vi.hoisted(() => ({ value: null as unknown as DeskContextValue }));
vi.mock("@/app/DeskProvider", () => ({ useDeskContext: () => ctx.value }));

let root: Root;
let host: HTMLDivElement;
beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(() => {
  ctx.value = SAMPLE_FIRST_LAUNCH_CONTEXT;
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
});
const settle = () => act(async () => new Promise((r) => setTimeout(r, 60)));
const show = (node: ReactNode) => act(async () => root.render(node));

describe("the exchange pill", () => {
  const vault = (state: "locked" | "unlocked") => ({ ...SAMPLE_FIRST_LAUNCH_CONTEXT.vault, status: { ...SAMPLE_FIRST_LAUNCH_CONTEXT.vault.status, state } });
  const header = <Header {...({} as ComponentProps<typeof Header>)} />;
  it("says locked while the vault is locked, no key only when it is open and empty", async () => {
    ctx.value = { ...SAMPLE_FIRST_LAUNCH_CONTEXT, vault: vault("locked") };
    await show(header);
    expect(host.querySelector(".ae-cockpit")!.textContent).toContain("locked");
    expect(host.querySelector(".ae-cockpit")!.textContent).not.toContain("no key");
    ctx.value = { ...SAMPLE_FIRST_LAUNCH_CONTEXT, vault: vault("unlocked") };
    await show(<Header key="open" {...({} as ComponentProps<typeof Header>)} />);
    expect(host.querySelector(".ae-cockpit")!.textContent).toContain("no key");
  });
});

describe("sidebar dots", () => {
  const status = (over: Partial<DeskContextValue["desk"]["status"]>): DeskContextValue => ({
    ...SAMPLE_FIRST_LAUNCH_CONTEXT,
    desk: { ...SAMPLE_FIRST_LAUNCH_CONTEXT.desk, status: { ...SAMPLE_FIRST_LAUNCH_CONTEXT.desk.status, killSwitchTripped: false, ...over } },
  });
  const sidebar = (key: string) => (
    <ThemeProvider key={key}>
      <Sidebar {...({ mode: "full" } as unknown as ComponentProps<typeof Sidebar>)} />
    </ThemeProvider>
  );
  const HOLD = "Long hold on or not read";
  it("an unread long hold is marked only while a bot it stops runs; a hold that is on always is", async () => {
    ctx.value = status({ btcRegime: "unknown", liveTradingEnabled: true });
    await show(sidebar("a"));
    expect(host.innerHTML).not.toContain(HOLD);
    // No Live bot: a missing key is no problem either.
    expect(host.innerHTML).not.toContain(i18n.t("nav.badge.noKey"));
    ctx.value = status({ btcRegime: "unknown", tradingviewRunning: true });
    await show(sidebar("b"));
    expect(host.innerHTML).toContain(HOLD);
    ctx.value = status({ btcRegime: "break" });
    await show(sidebar("c"));
    expect(host.innerHTML).toContain(HOLD);
  });
});

it("the checklist links the test results and leaves Start the bot as text until there is a bot", async () => {
  await show(<FirstRunChecklist desk={SAMPLE_DESK_CONTEXT.desk} strategyBots={[]} />);
  const links = [...host.querySelectorAll("a")].map((a) => [a.textContent, a.getAttribute("href")]);
  expect(links).toEqual([
    ["Create a paper bot", "#/bots/dca/new?preset=dca_long_classic"],
    ["Test results", "#/presets/dca_long_classic"],
  ]);
  expect(host.textContent).toContain("Start the bot");
});

it("creating the vault starts in the password field and announces a mismatch", async () => {
  await show(<VaultLock mode="create" busy={false} error={null} onSubmit={async () => undefined} />);
  const [first, second] = [...host.querySelectorAll("input")];
  expect(document.activeElement).toBe(first);
  const type = (el: HTMLInputElement, v: string) =>
    act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(el, v);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    });
  await type(first, "one-password");
  await type(second, "other");
  expect(host.querySelector('[role="alert"]')!.textContent).toBe(i18n.t("vault.passwordMismatch"));
});

it("the form explains Under review, says the budget's share and repeats the worst case", async () => {
  ctx.value = SAMPLE_DESK_CONTEXT;
  window.location.hash = "#/bots/dca/new?preset=dca_long_classic";
  await show(<StrategyCreatePage kind="dca" />);
  for (let i = 0; i < 12; i += 1) await settle();
  expect(host.querySelector(".ae-sform__evidence")!.textContent).toContain("Tested with the previous stop rule Has not passed a test with the current stop rule.");
  expect(host.textContent).toMatch(/Uses [\d.]+% of the free strategy budget\./);
  expect(host.querySelector('[data-testid="form-worst-case"]')!.textContent).toContain("Worst case");
});
