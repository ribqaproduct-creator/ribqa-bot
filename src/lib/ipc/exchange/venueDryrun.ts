/**
 * Venue dry run IPC (mirrors src-tauri/src/bot/venue_dryrun). The run exists
 * only in the TESTNET build; everywhere else `status` answers
 * `available: false` and the Venues table shows no button. The browser
 * preview has no exchange behind it, so it answers the same.
 */

import { inTauri, invoke } from "../bridge";

export interface DryRunCheck {
  name: string;
  passed: boolean;
  detail: string;
}

export interface DryRunStep {
  /** 1 to 9; 0 is the cleanup after a failure. */
  n: number;
  id: string;
  passed: boolean;
  startedMs: number;
  finishedMs: number;
  orderIds: string[];
  /** [name, value] pairs, in the order they were read. */
  readBack: [string, string][];
  checks: DryRunCheck[];
  error: string | null;
}

export interface DryRunReport {
  venue: string;
  symbol: string;
  appVersion: string;
  startedMs: number;
  finishedMs: number;
  endpoint: { hosts: string[]; simulatedHeader: boolean; sandboxOption: boolean } | null;
  qty: number;
  priceAtStart: number;
  passed: boolean;
  steps: DryRunStep[];
  cleanup: DryRunStep | null;
}

export interface DryRunStatus {
  available: boolean;
  running: boolean;
  reports: DryRunReport[];
}

export function venueDryrunStatus(): Promise<DryRunStatus> {
  if (!inTauri()) return Promise.resolve({ available: false, running: false, reports: [] });
  return invoke<DryRunStatus>("venue_dryrun_status");
}

/** Runs the ten steps on `venue`'s test network; resolves with the saved report. */
export function venueDryrunRun(venue: string): Promise<DryRunReport> {
  return invoke<DryRunReport>("venue_dryrun_run", { venue });
}

/** The plain text summary of the latest report (for copying into release notes). */
export function venueDryrunSummary(venue: string): Promise<string> {
  return invoke<string>("venue_dryrun_summary", { venue });
}

/** The first failed step, if any. */
export function firstFailure(r: DryRunReport): DryRunStep | undefined {
  return r.steps.find((s) => !s.passed);
}

/** Steps in a full run (`bot::venue_dryrun::STEPS`). */
export const DRY_RUN_STEPS = 10;

/** How many of the run's steps passed. */
export function passedSteps(r: DryRunReport): number {
  return r.steps.filter((s) => s.passed).length;
}
