import { describe, expect, it } from "vitest";
import i18n from "@/i18n";
import { tradeRefusalText } from "./tradeRefusal";

const text = (raw: string) => tradeRefusalText(i18n.t.bind(i18n), (k) => i18n.exists(k), raw);

describe("tradeRefusalText", () => {
  // Codes an alert's entry can end with (bot/engine/user_trade.rs, tv_trade.rs, tvlink/).
  it.each([
    "manualTakePaperOnly",
    "botNotConfigured",
    "marketHeld",
    "stopPassed",
    "targetPassedBeforeEntry",
    "tradeBotKind",
    "tradeBotIsPaper",
    "tradeSymbolInvalid",
    "tradeSymbolNotListed",
    "tradeStopWrongSide",
    "tradeStopInsideFees|0.12%",
    "signalsRetired",
  ])("%s reads as a sentence", (raw) => {
    const s = text(raw);
    expect(s).not.toContain(raw.split("|")[0]);
    expect(s).not.toContain("{{");
  });
});
