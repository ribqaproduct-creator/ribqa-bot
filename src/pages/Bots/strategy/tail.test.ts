import { beforeAll, describe, expect, it } from "vitest";
import i18n from "@/i18n";
import type { BotTail } from "@/lib/ipc/strategy/strategy";
import { formatSignedPercent } from "@/lib/format";
import { dealDuration, tailLine } from "./tail";

const t = i18n.t.bind(i18n);
const H = 3_600_000;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});

describe("loss tail next to the win rate", () => {
  const tail: BotTail = {
    botId: "sb_x",
    worstAdversePct: -18.4,
    liquidations: 1,
    openSince: 1_000_000,
    longestCycleMs: 50 * H,
    liveCostGapQuote: 1.2,
    totalAtLiveCostsQuote: 10.3,
  };

  it("states the worst adverse move, liquidations, the longest deal and the open deal", () => {
    const line = tailLine(t, tail, "en-US", 1_000_000 + 5 * H);
    expect(line).toBe(`Worst ${formatSignedPercent(-18.4, "en-US")} · Liquidations 1 · Longest ${dealDuration(t, 50 * H)} · Open ${dealDuration(t, 5 * H)}`);
    expect(line).not.toMatch(/\{\{/);
  });

  it("leaves out the open deal when there is none", () => {
    expect(tailLine(t, { ...tail, openSince: null }, "en-US", 0)).not.toContain("Open");
  });
});
