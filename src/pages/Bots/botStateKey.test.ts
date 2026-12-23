import { describe, expect, it } from "vitest";
import type { StrategyBotView, StrategyLiveView } from "@/lib/ipc/strategy/strategy";
import { needsAttention, strategyStateKey } from "./botStateKey";

const bot = (runState: string) => ({ runState, openCycle: null, stopPause: null }) as unknown as StrategyBotView;
const live = (halted: string | null) => ({ enabled: true, armed: false, halted }) as unknown as StrategyLiveView;

describe("Needs attention on All bots", () => {
  it("lists a Live bot whose real side halted, whatever its own run state", () => {
    for (const run of ["running", "stopped"]) {
      expect(needsAttention(strategyStateKey(bot(run), live("anyHaltCode"))), run).toBe(true);
    }
  });

  it("still lists paused and ended bots, and no bot the user stopped or that runs", () => {
    expect(needsAttention(strategyStateKey(bot("paused"), null))).toBe(true);
    expect(needsAttention(strategyStateKey(bot("dead"), null))).toBe(true);
    expect(needsAttention(strategyStateKey(bot("running"), null))).toBe(false);
    expect(needsAttention(strategyStateKey(bot("stopped"), null))).toBe(false);
    expect(needsAttention(strategyStateKey(bot("stopped"), live(null)))).toBe(false);
  });
});
