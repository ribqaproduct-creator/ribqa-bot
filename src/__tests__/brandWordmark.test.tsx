// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { Sidebar, type NavMode } from "@/app/AppShell/Sidebar";
import { FactList, isTextFact } from "@/components/ui/Panel/Panel";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

vi.mock("@/app/DeskProvider", () => ({
  useDeskContext: () => ({
    desk: { loaded: false },
    vault: { credentials: [] },
    strategy: { bots: null },
    membership: { view: { email: null } },
  }),
}));
vi.mock("@/pages/Bots/strategy/useStrategyLive", () => ({
  useStrategyLive: () => ({ views: [], anyLive: false }),
}));
vi.mock("@/theme/ThemeProvider", () => ({
  useTheme: () => ({ mode: "light", cycle: () => undefined }),
}));

let root: Root | null = null;
let host: HTMLDivElement | null = null;

async function mount(node: React.ReactNode) {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(node));
  return host;
}

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
afterEach(async () => {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

const sidebar = (mode: NavMode) => <Sidebar mode={mode} onToggle={() => undefined} />;

describe("in-app wordmark (owner, 8 Dec 2026)", () => {
  it("the sidebar brand reads ribqa, not ribqa bot, and keeps the Beta badge", async () => {
    const el = await mount(sidebar("expanded"));
    const brand = el.querySelector(".ae-sidebar__brand")!;
    const word = brand.querySelector('svg[role="img"]')!;
    expect(word.getAttribute("aria-label")).toBe("ribqa");
    expect(brand.querySelector(".lens-mark")).not.toBeNull();
    expect(brand.textContent).not.toContain("ribqa bot");
    expect(brand.querySelector(".ae-sidebar__beta")?.textContent).toBe("Beta");
  });

  it("the collapsed rail shows the mark only", async () => {
    const el = await mount(sidebar("rail"));
    const brand = el.querySelector(".ae-sidebar__brand")!;
    expect(brand.querySelector(".lens-mark")).not.toBeNull();
    expect(brand.querySelector(".ae-wordmark")).toBeNull();
  });

  it("the gate bar and About page use the wordmark, not the app.name text", () => {
    for (const f of ["src/components/Shell/TopBar.tsx", "src/pages/Settings/AboutTab.tsx", "src/app/AppShell/Sidebar.tsx"]) {
      const src = readFileSync(resolve(process.cwd(), f), "utf8");
      expect(src, f).toContain("<Wordmark");
      expect(src, f).not.toContain('{t("app.name")}');
    }
  });

  it("the product and window names stay ribqa bot / ribqa bot TESTNET", () => {
    const read = (f: string) => JSON.parse(readFileSync(resolve(process.cwd(), "src-tauri", f), "utf8"));
    const prod = read("tauri.conf.json");
    expect(prod.productName).toBe("ribqa bot");
    expect(prod.identifier).toBe("com.sentinelaleph.edge");
    expect(prod.app.windows[0].title).toBe("ribqa bot");
    const test = read("tauri.testnet.conf.json");
    expect(test.productName).toBe("ribqa bot TESTNET");
    expect(test.identifier).toBe("com.sentinelaleph.edge.testnet");
    expect(test.app.windows[0].title).toBe("ribqa bot TESTNET");
    expect(i18n.t("app.name")).toBe("ribqa bot");
  });
});

describe("fact rows: prose below the label, figures beside it", () => {
  const LINE = "Paper by default; Live is chosen per bot, Futures only, with LIVE typed";

  it("tells prose from figures", () => {
    expect(isTextFact(LINE)).toBe(true);
    expect(isTextFact("1,234,567.89 USDT")).toBe(false);
    expect(isTextFact("8 Dec 2026, 14:05")).toBe(false);
    expect(isTextFact(12)).toBe(false);
    expect(isTextFact("x".repeat(40))).toBe(false);
  });

  it("a prose row gets the text layout without tabular figures; numbers keep them", async () => {
    const el = await mount(
      <FactList
        rows={[
          { label: "Bots", value: 3 },
          { label: "Live orders", value: LINE },
        ]}
      />,
    );
    const [num, text] = [...el.querySelectorAll(".ae-facts__row")];
    expect(num.getAttribute("data-layout")).toBeNull();
    expect(num.querySelector("dd")!.className).toBe("tabular");
    expect(text.getAttribute("data-layout")).toBe("text");
    expect(text.querySelector("dd")!.className).toBe("");
    expect(text.querySelector("dd")!.textContent).toBe(LINE);
  });
});
