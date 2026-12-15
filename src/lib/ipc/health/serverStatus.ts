/**
 * One reading of the ribqa.com server for every surface (header pill, status
 * bar, Account page, alerts), from the health snapshot's `/health` probe
 * (Rust `server_health`, asked at most every 15 s). Replaced the signal
 * stream reading in 0.3.24, when the signals were retired.
 */

import type { HealthSnapshot } from "./health";

export type ServerTone = "success" | "danger" | "muted";

/** Dot tone: unknown until the first snapshot answers. */
export function serverTone(h: HealthSnapshot | null): ServerTone {
  if (!h) return "muted";
  return h.server.level === "ok" ? "success" : h.server.level === "unknown" ? "muted" : "danger";
}

/** i18n key of the short state label. */
export function serverLabelKey(h: HealthSnapshot | null): string {
  const tone = serverTone(h);
  return tone === "success" ? "statusbar.server.ok" : tone === "danger" ? "statusbar.server.down" : "statusbar.connecting";
}

/** The server's round trip, when the last probe answered. */
export function serverLatencyMs(h: HealthSnapshot | null): number | null {
  return h && h.server.level === "ok" ? h.server.latencyMs : null;
}
