/**
 * Risk & safety readouts: what the open positions would book if every stop
 * filled, how much room the DCA / Grid limits have left. The daily
 * stop's own room comes from Rust (risk/daily_stop.rs).
 * Pure; the page renders these. The per-position figures come from Rust
 * (BotDeskStatus.atStop, the trade record's own formula).
 */

import type { OpenPosition, PositionAtStop } from "@/lib/ipc/bot/bot";
import type { DailyStopView } from "@/lib/ipc/risk/dailyStop";
import type { StrategyRiskView } from "@/lib/ipc/strategy/strategy";
import { markKey } from "./positionMarks";

export interface StopRisk {
  positions: number;
  /** Sum of every position's result at its current stop (a loss is negative). */
  atStops: number;
  capital: number;
}

export function stopRisk(positions: OpenPosition[], atStop: PositionAtStop[] | undefined): StopRisk {
  const by = new Map((atStop ?? []).map((a) => [markKey(a.botKind, a.signalId), a.pnlUsdt]));
  let atStops = 0;
  for (const p of positions) atStops += by.get(markKey(p.botKind, p.signalId)) ?? 0;
  return { positions: positions.length, atStops, capital: positions.reduce((n, p) => n + p.capital, 0) };
}

/** Share of the daily limit today's realized loss has used (0 while it is not known; a gain uses none). */
export function dailyLossUsed(v: Pick<DailyStopView, "todayPnl" | "limit"> | null): number {
  return v?.limit && v.todayPnl < 0 ? -v.todayPnl / v.limit : 0;
}

/** The positions the daily stop's scope counts: real ones or simulated ones, never both. */
export function judgedPositions(positions: OpenPosition[], scope: DailyStopView["scope"]): OpenPosition[] {
  return positions.filter((p) => (p.live === true) === (scope === "real"));
}

/** True when every stop filling would use up `room`, what is left before the daily stop. */
export function stopsWouldTrip(atStops: number, room: number): boolean {
  return atStops < 0 && -atStops >= room;
}

export interface StrategyRoom {
  cap: number;
  reserved: number;
  free: number;
  /** Drawdown from the P&L peak of the bots inside the breaker. */
  ddUsed: number;
  ddLimit: number;
  ddLeft: number;
}

export function strategyRoom(r: StrategyRiskView): StrategyRoom {
  const cap = (r.balance * r.budgetCapPct) / 100;
  const ddUsed = Math.max(0, r.peakPnlQuote - r.pnlQuote);
  const ddLimit = (r.breakerBudget * r.portfolioDdPct) / 100;
  return { cap, reserved: r.reservedBudget, free: Math.max(0, cap - r.reservedBudget), ddUsed, ddLimit, ddLeft: Math.max(0, ddLimit - ddUsed) };
}
