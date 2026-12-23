import type { TFunction } from "i18next";
import type { BotRow } from "./botRows";
import { isActive, type StrategyBotView, type StrategyLiveView } from "@/lib/ipc/strategy/strategy";

/**
 * The one state of a bot that its row chip, its control group and the All
 * bots State filter all read (13 Dec 2026: the filter counted a bot with an
 * open cycle as Running while its row said "Paused: no new entries").
 */
export type BotStateKey =
  | "running"
  | "pausedOpen"
  | "pausedAfterStop"
  | "needsArm"
  | "stopped"
  | "stoppedByKillSwitch"
  | "paused"
  | "halted"
  | "ended"
  | "notConfigured"
  | "retired";

/** Filter order. The first five always show; the rest only while a bot is in them. */
export const STATE_KEYS: readonly BotStateKey[] = [
  "running",
  "pausedOpen",
  "pausedAfterStop",
  "stopped",
  "stoppedByKillSwitch",
  "needsArm",
  "paused",
  "halted",
  "ended",
  "notConfigured",
  "retired",
];
export const ALWAYS_SHOWN_STATES: ReadonlySet<BotStateKey> = new Set([
  "running",
  "pausedOpen",
  "pausedAfterStop",
  "stopped",
  "stoppedByKillSwitch",
]);

/** A DCA / Grid bot's state, in the order its control group decides it. */
export function strategyStateKey(v: StrategyBotView, live: StrategyLiveView | null): BotStateKey {
  if (v.runState === "dead") return "ended";
  if (live?.halted) return "halted";
  if (v.runState === "paused") return "paused";
  if (isActive(v)) return "running";
  if (v.runState === "stopped" && v.stopPause && !v.openCycle) return "pausedAfterStop";
  if (live?.enabled && live.armed !== true) return "needsArm";
  if (v.openCycle) return "pausedOpen";
  return "stopped";
}

/**
 * States the "Needs attention" panel lists: the bot stopped by itself and
 * waits for the user. Reads the same key as the row, so a halted Live bot is
 * never "Nothing needs attention" (owner's TESTNET, 22 Dec 2026).
 */
export const needsAttention = (k: BotStateKey): boolean =>
  k === "halted" || k === "paused" || k === "ended" || k === "stoppedByKillSwitch";

/** A TradingView, Pine or (retired) signal bot's state. */
export function deskStateKey(row: BotRow): BotStateKey {
  if (row.running) return "running";
  if (row.retired) return "retired";
  if (row.state === "stoppedByKillSwitch") return "stoppedByKillSwitch";
  if (!row.config) return "notConfigured";
  if (row.live && !row.armed) return "needsArm";
  if (row.openPositions > 0) return "pausedOpen";
  return "stopped";
}

/** The filter label of a state: the same words the rows show. */
export function stateKeyLabel(t: TFunction, k: BotStateKey): string {
  switch (k) {
    case "running":
      return t("botControl.state.running");
    case "pausedOpen":
      return t("botControl.state.pausedOpen");
    case "pausedAfterStop":
      return t("strategy.state.stoppedAfterStop");
    case "needsArm":
      return t("botControl.state.needsArm");
    case "stopped":
      return t("botControl.state.stopped");
    case "stoppedByKillSwitch":
      return t("botState.stoppedByKillSwitch");
    case "paused":
      return t("strategy.state.paused");
    case "halted":
      return t("botControl.state.halted");
    case "ended":
      return t("strategy.state.dead");
    case "notConfigured":
      return t("botState.notConfigured");
    case "retired":
      return t("botState.retired");
  }
}
