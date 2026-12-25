import { useEffect, useMemo, useState } from "react";
import { riskDailyStop, type DailyStopView } from "./dailyStop";

const POLL_MS = 5_000;

export interface DailyStopReading {
  /** Null until the first answer, and after a failed read: an old room is never shown as the room now. */
  view: DailyStopView | null;
  failed: boolean;
}

/** Polls what the daily stop judges; mount once (DeskProvider). */
export function useDailyStopPolling(): DailyStopReading {
  const [view, setView] = useState<DailyStopView | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let alive = true;
    let timer: number | undefined;
    const tick = async () => {
      try {
        const v = await riskDailyStop();
        if (!alive) return;
        setView(v);
        setFailed(false);
      } catch {
        if (!alive) return;
        setView(null);
        setFailed(true);
      }
      timer = window.setTimeout(() => void tick(), POLL_MS);
    };
    void tick();
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, []);
  return useMemo(() => ({ view, failed }), [view, failed]);
}
