import { describe, expect, it } from "vitest";
import data from "./marketFit.data.json";
import { FIT_PERIOD, templateFit } from "./marketFit";

/** [rising mean, rising months positive, falling mean, falling months positive]. */
const PINNED: Record<string, [number, number, number, number]> = {
  dca_long_classic: [3.4225, 10, -5.7203, 1],
  dca_long_safe: [2.8694, 10, -5.3648, 1],
  dca_long_quick: [2.2105, 8, -8.1666, 3],
  dca_long_btc: [1.5081, 11, -0.4502, 4],
  dca_long_alts: [1.6591, 7, -5.3901, 4],
  dca_long_stop: [3.4225, 10, -5.7203, 1],
  dca_short_classic: [-4.2011, 3, 4.0558, 11],
  dca_short_safe: [-5.4032, 2, 4.9429, 11],
  grid_neutral: [-1.2422, 5, -1.7464, 5],
  grid_neutral_tight: [-3.0948, 3, -3.7598, 2],
  grid_long_trail: [5.1346, 10, -8.5179, 1],
  grid_short: [-7.0948, 2, 6.362, 10],
  dca_long_steady: [2.0843, 10, -3.7521, 5],
};

describe("template averages in rising and falling BTC months (lab run of 0.4.0, pinned)", () => {
  it("holds the values of the lab file, for exactly these templates", () => {
    expect(Object.keys(data.templates).sort()).toEqual(Object.keys(PINNED).sort());
    for (const [id, [rise, risePos, fall, fallPos]] of Object.entries(PINNED)) {
      const f = templateFit(id)!;
      expect([f.rising.meanPct, f.rising.monthsPositive, f.falling.meanPct, f.falling.monthsPositive], id).toEqual([rise, risePos, fall, fallPos]);
      expect([f.rising.months, f.falling.months], id).toEqual([11, 12]);
    }
  });

  it("names its period, weighting and source", () => {
    expect(FIT_PERIOD).toEqual({ first: "2024-12", last: "2026-10" });
    expect([data.form, data.convention, data.weighting, data.months]).toEqual(["0.4.0", "month_end", "equalPerMonth", 23]);
    expect(data.sourceSha256).toBe("bc89dba9fe45e6a04564a93259e73774e15872b15e36dd311009a9fe01e547b3");
  });

  it("has nothing for an unknown id", () => {
    expect(templateFit("nope")).toBeNull();
    expect(templateFit("constructor")).toBeNull();
  });
});
