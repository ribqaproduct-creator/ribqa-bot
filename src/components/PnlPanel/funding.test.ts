import { describe, expect, it } from "vitest";
import en from "@/i18n/locales/en/en.json";
import { anyFunding, tradeFunding } from "./funding";

describe("trade history funding (TradingView / Pine paper)", () => {
  it("shows paid funding as a cost and received funding as a gain", () => {
    expect(tradeFunding({ fundingPct: 0.04 })).toEqual({ kind: "known", effectPct: -0.04 });
    expect(tradeFunding({ fundingPct: -0.02 })).toEqual({ kind: "known", effectPct: 0.02 });
    expect(tradeFunding({ fundingPct: 0 })).toEqual({ kind: "known", effectPct: 0 });
  });

  it("flags funding that could not be read, never a silent 0", () => {
    expect(tradeFunding({ fundingMissing: true })).toEqual({ kind: "missing" });
    expect(en.pnl.fundingMissing).toMatch(/0 charged/);
  });

  it("older rows and other bots carry no funding, and the column stays hidden for them", () => {
    expect(tradeFunding({})).toEqual({ kind: "none" });
    expect(anyFunding([{}, { fundingMissing: false }])).toBe(false);
    expect(anyFunding([{}, { fundingPct: 0.01 }])).toBe(true);
    expect(anyFunding([{ fundingMissing: true }])).toBe(true);
  });
});
