// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import type { DeskContextValue } from "@/app/DeskProvider";
import { SAMPLE_DESK_CONTEXT, SAMPLE_MEMBERSHIP } from "@/dev/shot/shot.mock";
import type { MembershipView } from "@/lib/ipc/membership/membership";
import { AccountPage, tierName } from "./AccountPage";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
window.matchMedia ??= ((query: string) =>
  ({ matches: false, media: query, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }) as MediaQueryList);

const ctx = vi.hoisted(() => ({ value: null as unknown as DeskContextValue }));
vi.mock("@/app/DeskProvider", () => ({ useDeskContext: () => ctx.value }));
const open = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@/lib/ipc/app/about", async (orig) => ({ ...(await orig<object>()), openHelpLink: open }));
// The build's preset list, as strategy_presets returns it (13 in 0.4.0).
vi.mock("@/lib/ipc/strategy/strategy", async (orig) => ({
  ...(await orig<object>()),
  strategyPresets: () => Promise.resolve(Array.from({ length: 13 }, (_, i) => ({ id: `T${i + 1}` }))),
}));

const signOut = vi.fn(() => Promise.resolve());

function withView(patch: Partial<MembershipView>) {
  ctx.value = {
    ...SAMPLE_DESK_CONTEXT,
    membership: { ...SAMPLE_MEMBERSHIP, signOut, view: { ...SAMPLE_MEMBERSHIP.view, ...patch } },
  };
}

let root: Root | null = null;
let host: HTMLDivElement | null = null;

async function mount() {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(<AccountPage />));
  return host;
}

const click = async (el: Element) => act(async () => (el as HTMLElement).click());
const buttons = (text: string) => [...document.querySelectorAll<HTMLButtonElement>("button")].filter((b) => b.textContent === text);
const fact = (el: ParentNode, label: string) =>
  [...el.querySelectorAll(".ae-facts__row")].find((r) => r.querySelector("dt")?.textContent === label)?.querySelector("dd")?.textContent;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
beforeEach(() => {
  signOut.mockClear();
  open.mockClear();
  withView({});
});
afterEach(async () => {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

describe("Account", () => {
  it("shows the membership the app read, and when it read it", async () => {
    withView({ checkedAtMs: Date.UTC(2026, 9, 10, 12, 0), currentPeriodEnd: undefined, billingStatus: "active" });
    const el = await mount();
    expect(fact(el, "Plan")).toBe("Free");
    expect(fact(el, "Subscription")).toBe("Active");
    expect(fact(el, "Valid until")).toBe("No end date");
    expect(fact(el, "Last checked")).toContain("2026");
    expect(fact(el, "Bots may trade")).toBe("Yes");
  });

  it("says when the membership was never read, and marks an admin account", async () => {
    withView({ checkedAtMs: undefined, billingStatus: "none", admin: true });
    const el = await mount();
    expect(fact(el, "Last checked")).toBe("Not read yet");
    expect(fact(el, "Subscription")).toBe("Not applicable");
    expect(fact(el, "Valid until")).toBe("Not applicable");
    expect(el.textContent).toContain("Admin accounts have full access");
  });

  it("an inactive membership says the bots may not trade", async () => {
    withView({ active: false, state: "inactive" });
    const el = await mount();
    expect(fact(el, "Bots may trade")).toBe("No");
  });

  it("asks before signing out and says what stops", async () => {
    await mount();
    const [signOutButton] = buttons("Sign out");
    await click(signOutButton);
    expect(signOut).not.toHaveBeenCalled();
    const dialog = document.querySelector('[role="dialog"], [role="alertdialog"]');
    expect(dialog?.textContent).toContain("stay on this computer");
    const confirm = [...dialog!.querySelectorAll("button")].find((b) => b.textContent === "Sign out")!;
    await click(confirm);
    expect(signOut).toHaveBeenCalledTimes(1);
  });

  it("opens the website's account pages through the fixed link list", async () => {
    await mount();
    await click(buttons("Profile and password")[0]);
    await click(buttons("Billing")[0]);
    expect(open.mock.calls.map((c) => (c as unknown as [string])[0])).toEqual(["webAccount", "webBilling"]);
  });

  it("names known plans and shows an unknown one as sent", () => {
    const t = i18n.getFixedT("en");
    expect(tierName(t, "pro")).toBe("Pro");
    expect(tierName(t, "enterprise")).toBe("enterprise");
  });

  it("shows a stored old aleph tier as Free, with the free_beta label in every language", () => {
    for (const lang of ["en", "es", "hi", "id", "pt-BR", "ru", "tr", "vi", "de"]) {
      const t = i18n.getFixedT(lang);
      expect(tierName(t, "aleph"), lang).toBe(tierName(t, "free_beta"));
      expect(tierName(t, "aleph"), lang).not.toBe("aleph");
    }
    expect(tierName(i18n.getFixedT("en"), "aleph")).toBe("Free");
    expect(tierName(i18n.getFixedT("tr"), "aleph")).toBe("Ücretsiz");
  });

  it("counts the templates from the preset list, not a fixed number", async () => {
    const el = await mount();
    await act(async () => {});
    const covers = [...el.querySelectorAll(".ae-setlist li")].map((li) => li.textContent);
    expect(covers).toContain("DCA and Grid bots, with 13 templates");
    expect(el.textContent).not.toContain("tested templates");
  });

  it("shows the server's free-period tier free_beta as Free", () => {
    expect(tierName(i18n.getFixedT("en"), "free_beta")).toBe("Free");
    expect(tierName(i18n.getFixedT("tr"), "free_beta")).toBe("Ücretsiz");
  });
});
