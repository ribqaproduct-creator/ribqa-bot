// @vitest-environment jsdom
// Rule L (12 Dec 2026): the Summary panel of New bot and the bot page says
// where the stop sits and how many orders it leaves; a grid on rule L does
// not show the "no stop" band.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import i18n from "@/i18n";
import * as mock from "@/lib/ipc/strategy/strategy.mock";
import type { StopPlan } from "@/lib/ipc/strategy/strategy";
import { StrategyPreviewPanel } from "@/pages/Bots/strategy/StrategyPreviewPanel";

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

const plan: StopPlan = { source: "leverage", marginPct: 20, leverage: 3, stop: { distancePct: 6.67, marginLossPct: 20, cappedByLiquidation: false }, ordersBefore: 8, ordersAfter: 2 };

async function render(kind: "dca" | "grid", stopPlan: StopPlan | null) {
  const cfg = await mock.defaults(kind, "binance", "BTCUSDT");
  const preview = { ...(await mock.preview(cfg)), stopPlan };
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(<StrategyPreviewPanel preview={preview} error={null} cfg={cfg} available={null} minBudget={null} />));
  return host.textContent ?? "";
}

describe("the stop line in the Summary panel", () => {
  it("DCA: the stop and the dropped safety orders", async () => {
    const text = await render("dca", plan);
    expect(text).toContain("Stop: 6.67% below the average entry · at most 20% of margin at 3× leverage");
    expect(text).toContain("8 safety orders → 2 (the stop at −6.67% leaves room for 2)");
  });

  it("Grid on rule L: the stop line, no 'no stop' band row", async () => {
    const text = await render("grid", { ...plan, ordersBefore: 10, ordersAfter: 10 });
    expect(text).toContain("Stop: 6.67% below the average entry");
    expect(text).not.toContain(i18n.t("strategy.preview.noStop"));
  });

  it("no plan, no line", async () => {
    expect(await render("dca", null)).not.toContain("average entry · at most");
  });
});
