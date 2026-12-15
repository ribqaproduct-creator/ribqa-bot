/**
 * BTC against its 50-day average (mirrors src-tauri/src/app/market_trend.rs):
 * daily close, average, distance and the 30-day change. `state` is the
 * confirmed side of the average ("up" = close above it, 2 closes to switch);
 * the long-grid gate (`pauseInBtcDowntrend`) and the form note read it, and
 * no screen shows it as a word.
 */

import { devMock, inTauri, invoke } from "../bridge";

export type TrendState = "up" | "down";

export interface MarketTrend {
  state: TrendState;
  sinceMs: number;
  days: number;
  close: number;
  sma50: number;
  gapPct: number;
  /** Last close vs the close 30 days before, in percent; null with fewer closes. */
  change30dPct: number | null;
  checkedAtMs: number;
}

export function marketTrend(): Promise<MarketTrend> {
  if (inTauri()) return invoke<MarketTrend>("market_trend");
  return devMock(
    () => import("./trend.mock"),
    async (m) => m.trend(),
  );
}
