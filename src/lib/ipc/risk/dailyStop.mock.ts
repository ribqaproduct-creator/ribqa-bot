/** DEV-ONLY browser preview of the daily stop: the mock risk settings, no trades. */

import type { DailyStopView } from "./dailyStop";
import { mock } from "./risk.mock";

export async function dailyStop(): Promise<DailyStopView> {
  const s = await mock.state();
  const limit = (s.balance * s.effectiveDailyLossPct) / 100;
  return { scope: "simulated", todayPnl: 0, limitPct: s.effectiveDailyLossPct, balance: s.balance, limit, room: limit };
}
