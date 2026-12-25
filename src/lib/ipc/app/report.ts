/** "Report a problem" (app/report.rs): one report, mailed to support by ribqa.com. */

import { inTauri, invoke } from "../bridge";

export interface ProblemReport {
  message: string;
  replyTo: string;
  /** The app and system lines, or "" when the user left them out. */
  details: string;
}

export async function sendReport(r: ProblemReport): Promise<void> {
  if (!inTauri()) throw "reportFailed";
  return invoke<void>("send_report", { ...r });
}
