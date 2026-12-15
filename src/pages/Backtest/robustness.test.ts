import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import i18n from "@/i18n";
import { heldAsideBars, INTERVAL_MS, type MultiStartDto } from "@/lib/ipc/strategy/backtest";
import { resetRunStore, runStore } from "./backtestRunStore";
import { stripPositions, stripStepMs, triedText } from "./Robustness";

const t = i18n.t.bind(i18n);
const DAY = 86_400_000;

beforeAll(async () => {
  await i18n.changeLanguage("en");
});

describe("held-aside split", () => {
  it("holds the last 25% aside and mirrors Rust's 24-bar floor", () => {
    // 90 days of 1h = 2160 bars: 540 held aside
    expect(heldAsideBars(90 * DAY, INTERVAL_MS["1h"], 25)).toBe(540);
    expect(heldAsideBars(90 * DAY, INTERVAL_MS["1h"], 10)).toBe(216);
    expect(heldAsideBars(90 * DAY, INTERVAL_MS["1h"], 50)).toBe(1080);
    // 30 daily candles: 8 held aside is below 24, so the run is not split
    expect(heldAsideBars(30 * DAY, INTERVAL_MS["1d"], 25)).toBeNull();
    // 96 bars split 72 / 24, the smallest split at 25%
    expect(heldAsideBars(96 * 3_600_000, INTERVAL_MS["1h"], 25)).toBe(24);
    expect(heldAsideBars(90 * DAY, INTERVAL_MS["1h"], 5)).toBeNull();
    expect(heldAsideBars(90 * DAY, INTERVAL_MS["1h"], 60)).toBeNull();
  });
});

describe("ledger count", () => {
  it("says how many settings were tried on the pair", () => {
    expect(triedText(t, 1)).toBe("Tried 1 setting on this pair");
    expect(triedText(t, 7)).toBe("Tried 7 settings on this pair");
    expect(triedText(t, 0)).toBeNull();
    expect(triedText(t, null)).toBeNull();
  });
});

describe("multi-start strip", () => {
  it("always shows 0 and keeps every dot inside the strip", () => {
    const s = stripPositions([-12, 3, 8]);
    expect(s.lo).toBe(-12);
    expect(s.hi).toBe(8);
    expect(s.xs[0]).toBe(4);
    expect(s.xs[2]).toBe(96);
    expect(s.zero).toBeCloseTo(4 + (12 / 20) * 92);
    // all positive: 0 is the left edge
    const up = stripPositions([2, 5]);
    expect(up.zero).toBe(4);
    expect(up.lo).toBe(0);
    // a single flat value does not divide by zero
    expect(stripPositions([0]).xs[0]).toBe(4);
  });
});

describe("multi-start result in the run store", () => {
  beforeEach(resetRunStore);
  it("keeps the last multi-start result until a new run or Hide", () => {
    const dto = { symbol: "BTCUSDT" } as MultiStartDto;
    expect(runStore.begin("rt-m")).toBe(true);
    runStore.end("rt-m", null, dto);
    expect(runStore.get().multi).toBe(dto);
    // a failed run keeps it; a finished single run clears it
    expect(runStore.begin("rt-x")).toBe(true);
    runStore.end("rt-x", "historyNetwork");
    expect(runStore.get().multi).toBe(dto);
    expect(runStore.begin("rt-y")).toBe(true);
    runStore.end("rt-y", null);
    expect(runStore.get().multi).toBeNull();
    runStore.end("rt-y", null, dto); // not in flight: ignored
    expect(runStore.get().multi).toBeNull();
  });
});

describe("strip reveal timing", () => {
  it("steps 40 ms per dot and keeps the whole reveal under 700 ms", () => {
    expect(stripStepMs(1)).toBe(0);
    expect(stripStepMs(5)).toBe(40);
    expect(stripStepMs(60) * 60).toBeLessThanOrEqual(700);
  });
});
