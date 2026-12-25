// @vitest-environment jsdom
/**
 * UI audit of 25 Dec 2026, the rest: failures that said nothing, forms lost
 * to the auto-lock, and small display faults.
 */
import { readFileSync } from "node:fs";
import { act, useEffect, useState, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import { StatusBar } from "@/app/AppShell/StatusBar";
import { RiskSelector } from "@/components/RiskSelector/RiskSelector";
import { AddKeyForm } from "@/components/Vault/AddKeyForm/AddKeyForm";
import { SAMPLE_DESK_CONTEXT, SAMPLE_RISK, SAMPLE_STRATEGY_BOTS } from "@/dev/shot/shot.mock";
import i18n from "@/i18n";
import { clearAllDrafts, readDraft, useFormDraft } from "@/lib/formDraft";
import { useAction } from "@/lib/useAction";
import { BeforeYouTradePage } from "@/pages/BeforeYouTrade/BeforeYouTradePage";
import { BacktestPage } from "@/pages/Backtest/BacktestPage";
import { StrategyLivePanel } from "@/pages/Bots/strategy/StrategyLivePanel";
import { StrategyLiveReport } from "@/pages/Bots/strategy/StrategyLiveReport";
import { FaqPage } from "@/pages/Faq/FaqPage";

const ipc = vi.hoisted(() => ({ openSource: vi.fn(), report: vi.fn(), terms: vi.fn(), makeDefault: vi.fn(), discard: vi.fn(), patchView: (v: unknown) => v }));
vi.mock("@/lib/ipc/beforeYouTrade/beforeYouTrade", async (orig) => {
  const real = await orig<typeof import("@/lib/ipc/beforeYouTrade/beforeYouTrade")>();
  return {
    ...real,
    openSourceLink: ipc.openSource,
    beforeYouTrade: async () => ipc.patchView(await real.beforeYouTrade()),
  };
});
vi.mock("@/lib/ipc/strategy/strategy", async (orig) => {
  const real = await orig<typeof import("@/lib/ipc/strategy/strategy")>();
  ipc.makeDefault.mockImplementation(real.strategyDefault);
  return { ...real, strategyLiveReport: ipc.report, strategyLiveTerms: ipc.terms, strategyDefault: ipc.makeDefault };
});
vi.mock("@/lib/ipc/vault/vault", async (orig) => ({
  ...(await orig<typeof import("@/lib/ipc/vault/vault")>()),
  vaultEd25519Pending: async () => "PUBLIC KEY",
  discardPendingKeyPair: ipc.discard,
}));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((media: string) =>
  ({ matches: false, media, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);
Element.prototype.scrollIntoView ??= () => undefined;
// jsdom has no modal dialogs.
HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
  this.setAttribute("open", "");
};
HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
  this.removeAttribute("open");
  this.dispatchEvent(new Event("close"));
};

let root: Root | null = null;
let host: HTMLDivElement;
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 60))));
async function show(node: ReactNode, over: Partial<DeskContextValue> = {}) {
  host = document.body.appendChild(document.createElement("div"));
  root = createRoot(host);
  await act(async () => root!.render(<DeskContextProvider value={{ ...SAMPLE_DESK_CONTEXT, ...over }}>{node}</DeskContextProvider>));
  await settle();
}
async function unmount() {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
}
const button = (label: string, within: ParentNode = host) => [...within.querySelectorAll("button")].find((b) => b.textContent?.trim() === label);
const click = (el: HTMLElement) => act(async () => el.click());
async function type(input: HTMLInputElement, value: string) {
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

beforeAll(() => i18n.changeLanguage("en"));
beforeEach(() => {
  ipc.openSource.mockReset().mockResolvedValue(undefined);
  ipc.report.mockReset();
  ipc.terms.mockReset();
  ipc.discard.mockReset();
  ipc.patchView = (v) => v;
  clearAllDrafts();
  window.location.hash = "";
});
afterEach(unmount);

describe("Before you trade", () => {
  it("opens a source in the reader's language and says when it could not", async () => {
    ipc.openSource.mockRejectedValue("linkOpenFailed");
    await show(<BeforeYouTradePage />);
    // jsdom has no width: the source column sits in the row's details.
    await click(host.querySelector<HTMLButtonElement>('#byt-news button[aria-expanded="false"]')!);
    await click(host.querySelector<HTMLButtonElement>("#byt-news .ae-byt__linkbtn:not(.ae-byt__tname)")!);
    expect(ipc.openSource).toHaveBeenCalledWith(expect.stringMatching(/^https:/), "en");
    expect(host.querySelector('.ae-byt [role="alert"]')?.textContent).toContain("The link could not be opened");
  });

  it("past the minimum it says how long the simulation has run, not X of 30", async () => {
    ipc.patchView = (v) => {
      const view = structuredClone(v) as { payload: { presets?: unknown } };
      const walk = (n: unknown): void => {
        if (!n || typeof n !== "object") return;
        const o = n as Record<string, unknown>;
        if (typeof o.days_running === "number") o.days_running = 45.4;
        Object.values(o).forEach(walk);
      };
      walk(view);
      return view;
    };
    await show(<BeforeYouTradePage />);
    for (const id of ["byt-ghost", "byt-farm"]) {
      const text = host.querySelector(`[data-testid="${id}"]`)!.textContent!;
      expect(text, id).toContain("Running for 45 days");
      expect(text, id).not.toContain("45.4 of 30");
    }
  });
});

describe("a step that failed says so", () => {
  it("useAction shows the failure and clears it on the next press", async () => {
    const call = vi.fn().mockRejectedValueOnce("x").mockResolvedValue(undefined);
    function Probe() {
      const a = useAction();
      return (
        <>
          <button onClick={() => a.run(call, "It did not open.")}>Open</button>
          {a.error}
        </>
      );
    }
    await show(<Probe />);
    await click(button("Open")!);
    expect(host.querySelector('[role="alert"]')?.textContent).toBe("It did not open.");
    await click(button("Open")!);
    expect(host.querySelector('[role="alert"]')).toBeNull();
  });

  it("the live report shows the error with a retry instead of an endless Loading", async () => {
    ipc.report.mockRejectedValueOnce("storeReadFailed").mockResolvedValue({ rows: [], summary: null });
    await show(<StrategyLiveReport botId="b1" />);
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("The fills could not be loaded:");
    ipc.report.mockReturnValue(new Promise(() => undefined));
    await click(button(i18n.t("common.retry"))!);
    expect(ipc.report).toHaveBeenCalledTimes(2);
    expect(host.querySelector('[role="alert"]')).toBeNull();
  });

  it("a missing key on Go live leads to the keys page", async () => {
    ipc.terms.mockRejectedValue("liveNeedsVerifiedKey");
    const dca = SAMPLE_STRATEGY_BOTS.find((b) => b.kind === "dca" && !b.openCycle) ?? SAMPLE_STRATEGY_BOTS[1];
    const { strategyDefault } = await import("@/lib/ipc/strategy/strategy");
    const config = { ...(await strategyDefault("dca", "binance", "BTCUSDT")), market: "futures" as const };
    const key = { exchangeId: "binance", label: "main", permission: "tradeOnly" as const, hasPassphrase: false, addedAt: 1, updatedAt: null };
    await show(<StrategyLivePanel view={{ ...dca, openCycle: null } as typeof dca} config={config} />, { vault: { ...SAMPLE_DESK_CONTEXT.vault, credentials: [key] } });
    const go = [...host.querySelectorAll<HTMLButtonElement>("button")].filter((b) => !b.disabled);
    for (const b of go) if (!ipc.terms.mock.calls.length) await click(b);
    expect(ipc.terms).toHaveBeenCalled();
    const link = [...host.querySelectorAll("a, button")].find((a) => a.textContent?.includes(i18n.t("strategy.live.goKeys")));
    expect(link).toBeTruthy();
  });

  it("Backtest: a failed load is gone once another bot type loads", async () => {
    ipc.makeDefault.mockRejectedValueOnce("botUnknown");
    await show(<BacktestPage />);
    const kinds = () => [...host.querySelectorAll<HTMLButtonElement>('[role="radio"]')];
    const errors = () => [...host.querySelectorAll('.ae-error, [role="alert"]')].map((e) => e.textContent);
    expect(errors().length).toBeGreaterThan(0);
    const before = errors()[0];
    await click(kinds().find((b) => b.getAttribute("aria-checked") !== "true" && /DCA|Grid/.test(b.textContent ?? ""))!);
    await settle();
    expect(errors()).not.toContain(before);
  });
});

describe("numbers that cannot be used", () => {
  it.each(["", "abc", "0", "-5"])("balance %j: an inline error, nothing sent", async (typed) => {
    const setBalance = vi.fn(async () => undefined);
    await show(<RiskSelector risk={{ ...SAMPLE_RISK, setBalance }} />);
    const input = host.querySelector<HTMLInputElement>('.ae-risk__controls input[inputmode="decimal"]')!;
    await type(input, typed);
    await act(async () => {
      input.focus();
      input.blur();
    });
    expect(setBalance).not.toHaveBeenCalled();
    expect(host.textContent).toContain("Enter a number above 0.");
  });
});

describe("unsaved forms survive the auto-lock", () => {
  const SAVED = { name: "Bot", secret: "" };
  function Form() {
    const [form, setForm] = useState(SAVED);
    const d = useFormDraft({ key: "test", form, setForm, saved: SAVED, strip: (f) => ({ ...f, secret: "" }) });
    // eslint-disable-next-line react-hooks/exhaustive-deps
    useEffect(() => d.seed(), []);
    return (
      <>
        <input
          value={form.name}
          onChange={(e) => {
            d.touch();
            setForm({ name: e.target.value, secret: "hunter2" });
          }}
        />
        {d.restored ? <button onClick={d.discard}>Discard</button> : null}
      </>
    );
  }
  const name = () => host.querySelector("input")!;

  it("come back after a remount, without the secret, and Discard drops them", async () => {
    await show(<Form />);
    await type(name(), "Edited");
    await unmount();
    expect(JSON.stringify(readDraft("test", JSON.stringify(SAVED)))).not.toContain("hunter2");
    expect(JSON.stringify({ ...localStorage })).not.toContain("Edited");
    await show(<Form />);
    expect(name().value).toBe("Edited");
    await click(button("Discard")!);
    expect(name().value).toBe("Bot");
    await unmount();
    await show(<Form />);
    expect(name().value).toBe("Bot");
  });

  it("are gone after sign-out, and when the stored bot changed meanwhile", async () => {
    await show(<Form />);
    await type(name(), "Edited");
    await unmount();
    expect(readDraft("test", "another version")).toBeNull();
    await show(<Form />);
    await type(name(), "Again");
    await unmount();
    clearAllDrafts();
    await show(<Form />);
    expect(name().value).toBe("Bot");
  });
});

describe("dialogs, labels and colours", () => {
  it("the FAQ image opens in a native dialog with a close button", async () => {
    await show(<FaqPage />);
    await click(host.querySelector<HTMLElement>(".ae-guide__zoom")!);
    const dialog = host.querySelector<HTMLDialogElement>("dialog.ae-guide__lightbox")!;
    expect(dialog.open).toBe(true);
    expect(dialog.getAttribute("aria-label")).toBeTruthy();
    await click(button("Close", dialog)!);
    expect(host.querySelector("dialog.ae-guide__lightbox")).toBeNull();
  });

  it("Cancel in the key form drops the waiting key pair", async () => {
    const cancel = vi.fn();
    await show(<AddKeyForm onAdd={async () => undefined} busy={false} error={null} onCancel={cancel} />);
    await click(button("Cancel")!);
    expect(ipc.discard).not.toHaveBeenCalled();
    const ed = [...host.querySelectorAll<HTMLButtonElement>('[role="radio"]')].find((b) => b.textContent === i18n.t("vault.keyTypeEd25519"))!;
    await click(ed);
    await settle();
    await click(button("Cancel")!);
    expect(ipc.discard).toHaveBeenCalledTimes(1);
    expect(cancel).toHaveBeenCalledTimes(2);
  });

  it("the status bar says its count is price sources", async () => {
    await show(<StatusBar />);
    expect(host.textContent).toContain("Price sources 1");
  });

  it("the changed rules use readable text colours, a defined surface and safe centring", () => {
    const css = (f: string) => readFileSync(`src/${f}`, "utf8");
    expect(css("pages/Bots/strategy/StrategyForm.css")).toMatch(/\.ae-sfield__fill \{[^}]*color: var\(--accent-text\)/);
    expect(css("pages/Account/AccountPage.css")).toMatch(/\.ae-acct__avatar \{[^}]*color: var\(--accent-text\)/);
    expect(css("components/Account/AccountPanel/AccountPanel.css")).not.toMatch(/var\(--(up|down)\)/);
    expect(css("components/Desk/MarketTrend.css")).not.toContain("var(--surface)");
    expect(css("App.css")).toContain("place-items: safe center center;");
  });

  it("no language names an internal template code, a template count or the internal test names", () => {
    const langs = ["en", "tr", "es", "hi", "id", "pt-BR", "ru", "vi", "de"];
    for (const l of langs) {
      const raw = readFileSync(`src/i18n/locales/${l}/${l}.json`, "utf8");
      const values = [...raw.matchAll(/: "((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]).join("\n");
      expect(values, l).not.toMatch(/T01|bot-month|bot-ay|bot-mes|bot-mês|бот-месяц|bot-bulan|bot-tháng|Bot-Monat|बॉट-माह|ghost[ -]track|gölge kayıt|fantasma|घोस्ट|bayangan|теневой трек|Schattenverlauf/i);
    }
  });
});
