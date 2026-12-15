import { isActive, type StrategyBotView } from "@/lib/ipc/strategy/strategy";

/** The template a new user starts from (strategy_presets); its test record is on ribqa.com/edge/tested. */
export const FIRST_PRESET_ID = "dca_long_classic";
export const FIRST_PRESET_PATH = `/bots/dca/new?preset=${FIRST_PRESET_ID}`;

export type ChecklistStepKey = "signedIn" | "botConfigured" | "botRunning";

export interface ChecklistStep {
  key: ChecklistStepKey;
  done: boolean;
  /** The page that completes this step. */
  to?: string;
  /** Which hint the step shows while open. */
  hint?: "firstPreset" | "botRunning";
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
 * step is gone.
 */
export function checklistState(strategyBots: StrategyBotView[] | null): ChecklistState {
  const bots = strategyBots ?? [];
  const botRunning = bots.some((b) => isActive(b) || b.openCycle !== null);
  const botConfigured = bots.length > 0;

  const kinds = new Set(bots.map((b) => b.kind));
  const runPage = kinds.size === 1 ? `/bots/${[...kinds][0]}` : bots.length > 0 ? "/bots" : FIRST_PRESET_PATH;

  const steps: ChecklistStep[] = [
    { key: "signedIn", done: true },
    { key: "botConfigured", done: botConfigured, to: FIRST_PRESET_PATH, hint: "firstPreset" },
    { key: "botRunning", done: botRunning, to: runPage, hint: botConfigured ? "botRunning" : undefined },
  ];
  const doneCount = steps.filter((s) => s.done).length;
  return { steps, doneCount, allDone: doneCount === steps.length, botConfigured };
}
