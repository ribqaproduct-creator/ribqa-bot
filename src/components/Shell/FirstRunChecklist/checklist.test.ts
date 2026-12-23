import { describe, expect, it } from "vitest";
import type { StrategyBotView } from "@/lib/ipc/strategy/strategy";
import { checklistState, FIRST_PRESET_PATH } from "./checklist";

const bot = (over: Partial<StrategyBotView> = {}): StrategyBotView =>
  ({
    id: "sb_1",
    kind: "dca",
    runState: "armed",
    acceptingNewCycles: true,
    openCycle: null,
    cyclesDone: 0,
    ...over,
  }) as StrategyBotView;

const keys = (s: ReturnType<typeof checklistState>) => s.steps.map((st) => st.key);

describe("first-run checklist", () => {
  it("a DCA-only desk with a running bot is done and can be hidden", () => {
    // A strategy bot alone completes the bot steps; no signal bot is required.
    const s = checklistState([bot()]);
    expect(s.allDone).toBe(true);
    expect(s.botConfigured).toBe(true);
    expect(keys(s)).toEqual(["botConfigured", "botRunning"]);
  });

  it("a bot holding an open cycle counts as running after Pause", () => {
    const s = checklistState([bot({ acceptingNewCycles: false, runState: "stopped", openCycle: {} as StrategyBotView["openCycle"] })]);
    expect(s.steps.find((st) => st.key === "botRunning")?.done).toBe(true);
  });

  it("an empty desk points at the recommended template", () => {
    const s = checklistState([]);
    expect(s.allDone).toBe(false);
    expect(s.botConfigured).toBe(false);
    const configure = s.steps.find((st) => st.key === "botConfigured");
    expect(configure?.to).toBe(FIRST_PRESET_PATH);
    expect(configure?.to).toContain("preset=dca_long_classic");
    expect(configure?.hint).toBe("firstPreset");
    // No bot to start yet: the second step is plain text, not a second link to the form.
    expect(s.steps.find((st) => st.key === "botRunning")?.to).toBeUndefined();
  });

  it("a stopped DCA bot links its run step to the DCA list", () => {
    const s = checklistState([bot({ acceptingNewCycles: false, runState: "stopped" })]);
    const run = s.steps.find((st) => st.key === "botRunning");
    expect(run?.done).toBe(false);
    expect(run?.to).toBe("/bots/dca");
    expect(s.doneCount).toBe(1);
  });

  it("has no stream step: the signal bots were retired", () => {
    expect(keys(checklistState([]))).toEqual(["botConfigured", "botRunning"]);
  });

  it("nothing is counted before the strategy list loads", () => {
    expect(checklistState(null).botConfigured).toBe(false);
  });
});
