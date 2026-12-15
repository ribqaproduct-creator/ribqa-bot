import { describe, expect, it } from "vitest";
import i18n from "@/i18n";
import { sourceLabel } from "./PortfolioRisk";

describe("exposure source label", () => {
  const t = i18n.getFixedT("en");

  it("names a bot's own position by its real kind, never as a signal bot", () => {
    expect(sourceLabel(t, "signal", "tradingview")).toBe("TradingView bot");
    expect(sourceLabel(t, "signal", "pine")).toBe("Pine bot");
    expect(sourceLabel(t, "signal", "futures")).toBe("Futures bot");
  });

  it("keeps the DCA / Grid and New trade labels", () => {
    expect(sourceLabel(t, "dca", "BTC long")).toBe("DCA · BTC long");
    expect(sourceLabel(t, "manual", "futures")).toBe("Manual · Futures");
  });
});
