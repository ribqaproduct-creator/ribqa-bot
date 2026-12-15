// @vitest-environment jsdom
// Owner's TESTNET 0.4.0 report, 8 Dec 2026: the New DCA bot banner said
// "Minimum budget 176.98 USDT (every order at least 5.00 USDT)" beside a
// Summary of 302.42, and "Create and start" stayed off with only a grey line
// to say the DCA/Grid budget cap was full.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import i18n from "@/i18n";
import type { BudgetFloor, StrategyBotView, StrategyRiskView } from "@/lib/ipc/strategy/strategy";
import type { FloorState } from "@/pages/Bots/strategy/budgetFloor";
import { capBlock, capBlockLines } from "@/pages/Bots/strategy/capBlock";
import { CapBlockNotice } from "@/pages/Bots/strategy/CapBlockNotice";
import { startBlockedReason } from "@/pages/Bots/strategy/StrategyForm";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const t = i18n.t.bind(i18n);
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
const localeText = (l: string) => readFileSync(resolve(process.cwd(), `src/i18n/locales/${l}/${l}.json`), "utf8");

// Declared balance 5,000, cap 40% (2,000), two running bots of 1,000 each.
const risk = { balance: 5000, budgetCapPct: 40, reservedBudget: 2000 } as StrategyRiskView;
const bot = (name: string, budget: number, running: boolean): StrategyBotView =>
  ({ id: name, name, budget, acceptingNewCycles: running, openCycle: null }) as unknown as StrategyBotView;
const bots = [bot("Grid Long Trailing", 1000, true), bot("Stopped one", 700, false), bot("DCA Short Wide", 1000, true)];
// BTCUSDT futures, 3x, 6 safety orders: 7 orders, smallest 52.37 USDT at 47,604.
const btcFloor: FloorState = {
  status: "ready",
  floor: {
    minBudget: 176.98,
    orders: 7,
    minOrder: 5,
    symbolRules: "ok",
    symbolMinOrder: 52.37,
    symbolMinPrice: 47604,
    liveMinBudget: 302.42,
    paperMinOrder: 52.37,
    paperMinBudget: 302.42,
  } as BudgetFloor,
};

describe("bug 1: the create page's minimum is the Budget field's own", () => {
  it("no locale keeps the old banner that took the flat 5 USDT order", () => {
    for (const l of LOCALES) {
      const text = localeText(l);
      expect(text, l).not.toContain('"budgetShort"');
      expect(text, l).not.toContain("every order at least");
    }
    expect(t("strategy.errors.budgetBelowMinNotionalMin", { min: "302.42" })).not.toContain("5 USDT");
  });

  it("the block's minimum line is the field hint's line, symbol minimum included", async () => {
    const cap = capBlock(risk, bots, 400, 302.42)!;
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () => root!.render(<CapBlockNotice cap={cap} floor={btcFloor} rulesSymbol="BTCUSDT" />));
    const min = host.querySelector('[data-testid="cap-block-minimum"]')?.textContent ?? "";
    expect(min).toBe("Minimum 302.42 USDT · orders: 7, smallest 52.37 USDT (BTCUSDT minimum at 47,604)");
    expect(host.textContent).not.toContain("176.98");
    expect(host.textContent).not.toContain("5.00 USDT");
  });

  it("the page reads the form's live floor, not the figure it opened with", () => {
    const page = readFileSync(resolve(process.cwd(), "src/pages/Bots/StrategyCreatePage.tsx"), "utf8");
    expect(page).not.toContain("budgetShort");
    expect(page).toContain("summary.floor");
  });
});

describe("bug 2: the budget cap is named, with its numbers and what to do", () => {
  it("owner's case: cap reached by two running bots, named with their budgets", () => {
    const cap = capBlock(risk, bots, 400, 302.42)!;
    expect(cap).not.toBeNull();
    expect(cap.free).toBe(0);
    expect(cap.minAboveFree).toBe(true);
    expect(cap.saveAllowed).toBe(true);
    const lines = capBlockLines(t, cap, "en-US");
    expect(lines.headline).toBe("Budget cap reached: 2,000 of 2,000 USDT reserved by 2 running bots (DCA Short Wide 1,000, Grid Long Trailing 1,000)");
    expect(lines.facts).toBe("Free under the cap: 0 USDT · This bot's budget: 400 USDT");
  });

  it("one running bot, part of the cap free", () => {
    const r = { ...risk, reservedBudget: 1700 };
    const cap = capBlock(r, [bot("DCA Long", 1700, true)], 400, 120)!;
    expect(capBlockLines(t, cap, "en-US").headline).toBe("Budget cap: 1,700 of 2,000 USDT reserved by 1 running bot (DCA Long 1,700)");
    expect(cap.minAboveFree).toBe(false);
  });

  it("no block when the budget is free, or while risk or bots are unread", () => {
    const r = { ...risk, reservedBudget: 0 };
    expect(capBlock(r, [], 400, 302.42)).toBeNull();
    expect(capBlock(null, bots, 400, 302.42)).toBeNull();
    expect(capBlock(risk, null, 400, 302.42)).toBeNull();
  });

  it("renders both actions and says Create bot saves it stopped; the minimum stays its own line", async () => {
    const cap = capBlock(risk, bots, 400, 302.42)!;
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () => root!.render(<CapBlockNotice cap={cap} floor={btcFloor} rulesSymbol="BTCUSDT" />));
    const links = [...host.querySelectorAll("a")].map((a) => [a.textContent, a.getAttribute("href")]);
    expect(links).toEqual([
      ["Change the risk level in Risk & safety: the cap follows it", "#/risk?s=level"],
      ["Stop a bot to free its budget", "#/bots"],
    ]);
    expect(host.textContent).toContain("Create bot saves it stopped.");
    const lines = [...host.querySelectorAll("p")].map((p) => p.textContent ?? "");
    expect(lines.filter((l) => l.includes("Minimum 302.42"))).toHaveLength(1);
    expect(lines.filter((l) => l.includes("Minimum") && l.includes("cap"))).toHaveLength(0);
  });

  it("a budget above the cap itself: Create bot is refused too and says so", () => {
    const cap = capBlock({ ...risk, reservedBudget: 0 }, [], 2500, 302.42)!;
    expect(cap.saveAllowed).toBe(false);
    expect(capBlockLines(t, cap, "en-US").headline).toBe("Budget cap: 2,000 USDT, nothing reserved");
  });

  it("the reason next to Create and start names the cap", () => {
    const reason = startBlockedReason(t, { saving: false, invalidCount: 0, verdictText: null, budgetCapText: null, available: 0, budget: 400 }, "en-US");
    expect(t("strategy.form.startBlocked", { reason })).toBe(
      "Create and start is off. The budget, 400 USDT, is above the 0 USDT free under the budget cap. Create bot saves it stopped.",
    );
  });
});
