import { isActive, type StrategyBotView } from "@/lib/ipc/strategy/strategy";

/** The template a new user starts from (strategy_presets); its page holds the test record. */
export const FIRST_PRESET_ID = "dca_long_classic";
export const FIRST_PRESET_PATH = `/bots/dca/new?preset=${FIRST_PRESET_ID}`;
export const FIRST_PRESET_RECORD_PATH = `/presets/${FIRST_PRESET_ID}`;

export type ChecklistStepKey = "botConfigured" | "botRunning";

export interface ChecklistStep {
  key: ChecklistStepKey;
  done: boolean;
  /** The page that completes this step; none while there is no bot to start. */
  to?: string;
  /** Which hint the step shows while open. */
  hint?: "firstPreset";
}

export interface ChecklistState {
  steps: ChecklistStep[];
  doneCount: number;
  allDone: boolean;
  /** Any DCA / Grid bot exists. */
  botConfigured: boolean;
}

/**
 * The checklist from real state, shared by the checklist and the Dashboard's
 * hide rule so the two cannot disagree. A user who runs only DCA Long
 * Classic is done. The signal bots were retired on 3 Nov 2026 and never run
 * again, so a saved one no longer completes a step, and the signal stream
 * step is gone. Signing in is no step: paper bots need no account.
 */
export function checklistState(strategyBots: StrategyBotView[] | null): ChecklistState {
  const bots = strategyBots ?? [];
  const botRunning = bots.some((b) => isActive(b) || b.openCycle !== null);
  const botConfigured = bots.length > 0;

  const kinds = new Set(bots.map((b) => b.kind));
  const runPage = kinds.size === 1 ? `/bots/${[...kinds][0]}` : "/bots";

  const steps: ChecklistStep[] = [
    { key: "botConfigured", done: botConfigured, to: FIRST_PRESET_PATH, hint: "firstPreset" },
    { key: "botRunning", done: botRunning, to: botConfigured ? runPage : undefined },
  ];
  const doneCount = steps.filter((s) => s.done).length;
  return { steps, doneCount, allDone: doneCount === steps.length, botConfigured };
}
