// @vitest-environment jsdom
// The lead's TESTNET 0.4.0 review, 8 Dec 2026: one minimum budget on every
// surface, the backtest minimum at the window's prices, the demo account label.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import i18n from "@/i18n";
import type { AppInfo } from "@/lib/ipc/app/about";
import * as mock from "@/lib/ipc/strategy/strategy.mock";
import { floorDays } from "@/pages/Backtest/BacktestPage";
import { StrategyPreviewPanel } from "@/pages/Bots/strategy/StrategyPreviewPanel";
import { exchangeAccountTitleKey } from "@/pages/Dashboard/DashboardPage";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
let host: HTMLDivElement | null = null;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
afterEach(async () => {
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
});

const LOCALES = ["en", "es", "hi", "id", "pt-BR", "ru", "tr", "vi", "de"];
const locale = (l: string) => JSON.parse(readFileSync(resolve(process.cwd(), `src/i18n/locales/${l}/${l}.json`), "utf8"));

describe("one minimum budget on every surface", () => {
  it("the Summary panel shows the form's symbol minimum, not the flat 5 USDT preview figure", async () => {
    const cfg = await mock.defaults("dca", "binance", "BTCUSDT");
    const preview = { ...(await mock.preview(cfg)), minBudget: 176.98 };
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () => root!.render(<StrategyPreviewPanel preview={preview} error={null} cfg={{ ...cfg, budget: 1000 }} available={null} minBudget={1806.91} />));
    const text = host.textContent ?? "";
    expect(text).toContain("1,806.91 USDT");
    expect(text).not.toContain("176.98");
    // Still being read: a dash, never the 5 USDT figure.
    await act(async () => root!.render(<StrategyPreviewPanel preview={preview} error={null} cfg={cfg} available={null} minBudget={null} />));
    expect(host.textContent).not.toContain("176.98");
  });

  it("the create page takes the floor from the form (the banner moved into the cap block, budgetCap1208)", () => {
    const page = readFileSync(resolve(process.cwd(), "src/pages/Bots/StrategyCreatePage.tsx"), "utf8");
    expect(page).toContain("strategyBudgetFloor(r.cfg)");
    expect(page).not.toContain("strategyValidate");
    for (const l of LOCALES) expect(locale(l).strategy.form.budgetShort, l).toBeUndefined();
  });

  it("the backtest window is widened to whole UTC days, so the floor is asked once per window", () => {
    const DAY = 86_400_000;
    const start = Date.UTC(2026, 8, 9, 13, 5);
    const end = Date.UTC(2026, 11, 8, 17, 30);
    expect(floorDays(start, end)).toEqual({ startMs: Date.UTC(2026, 8, 9), endMs: Date.UTC(2026, 11, 9) });
    expect(floorDays(start + 60_000, end + 60_000)).toEqual(floorDays(start, end));
    expect(floorDays(Date.UTC(2026, 0, 1), Date.UTC(2026, 0, 2)).endMs - floorDays(Date.UTC(2026, 0, 1), Date.UTC(2026, 0, 2)).startMs).toBe(DAY);
  });
});

describe("demo account label in the TESTNET build", () => {
  const info = (identifier: string) => ({ identifier }) as AppInfo;

  it("TESTNET says demo, production stays real", () => {
    expect(exchangeAccountTitleKey(info("com.sentinelaleph.edge.testnet"))).toBe("dashboard.exchangeAccountDemo");
    expect(exchangeAccountTitleKey(info("com.sentinelaleph.edge"))).toBe("dashboard.exchangeAccount");
    expect(exchangeAccountTitleKey(null)).toBe("dashboard.exchangeAccount");
    expect(i18n.t("dashboard.exchangeAccountDemo")).toBe("Exchange account (demo)");
    expect(i18n.t("dashboard.exchangeAccount")).toBe("Exchange account (real)");
  });

  it("every locale has the demo label", () => {
    for (const l of LOCALES) expect(locale(l).dashboard.exchangeAccountDemo, l).toMatch(/demo|डेमो|демо/i);
  });
});
