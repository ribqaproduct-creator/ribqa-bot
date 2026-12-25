/**
 * What the daily stop judges right now (Rust risk/daily_stop.rs): the
 * engine's own scope, balance and limit. Independent of the History page's
 * statistics scope, which only chooses what that page lists.
 */

import { devMock, inTauri, invoke } from "../bridge";

export interface DailyStopView {
  /** Real trades while a Live bot runs or a real position is open, else simulated ones. */
  scope: "real" | "simulated";
  /** Today's realized net result of that scope, USDT. */
  todayPnl: number;
  /** The stop in force, % of `balance`. */
  limitPct: number;
  /** Balance at the start of the day; null = no wallet was read yet. */
  balance: number | null;
  /** The loss that trips the stop, USDT. */
  limit: number | null;
  /** What can still be lost before it trips, USDT. */
  room: number | null;
}

export function riskDailyStop(): Promise<DailyStopView> {
  return inTauri() ? invoke<DailyStopView>("risk_daily_stop") : devMock(() => import("./dailyStop.mock"), (m) => m.dailyStop());
}
