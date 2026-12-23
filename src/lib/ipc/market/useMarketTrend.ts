import { useEffect, useState } from "react";
import { errorMessage } from "../bridge";
import { marketTrend, type MarketTrend } from "./trend";

const REFRESH_MS = 15 * 60_000;
/** After a failure: Rust refuses new reads for 5 minutes. */
const RETRY_MS = 5 * 60_000 + 1_000;

let cached: MarketTrend | null = null;
let inflight: Promise<MarketTrend> | null = null;

function load(): Promise<MarketTrend> {
  const now = fresh();
  if (now) return Promise.resolve(now);
  inflight ??= marketTrend()
    .then((t) => (cached = t))
    .finally(() => {
      inflight = null;
    });
  return inflight;
}

export interface TrendReading {
  trend: MarketTrend | null;
  error: string | null;
}

/** A reading young enough to show; an older one is no longer "now". */
function fresh(): MarketTrend | null {
  return cached && Date.now() - cached.checkedAtMs < REFRESH_MS ? cached : null;
}

/**
 * The shared BTC trend reading: one request for every view, refreshed every
 * 15 minutes. A failed refresh drops the old reading, so nothing shows a
 * past state as the current one; it is read again after 5 minutes.
 */
export function useMarketTrend(): TrendReading {
  const [reading, setReading] = useState<TrendReading>(() => ({ trend: fresh(), error: null }));
  useEffect(() => {
    let alive = true;
    let timer: number | undefined;
    const run = () => {
      const again = (ms: number) => {
        if (alive) timer = window.setTimeout(run, ms);
      };
      load().then(
        (trend) => {
          if (alive) setReading({ trend, error: null });
          again(REFRESH_MS);
        },
        (e) => {
          if (alive) setReading({ trend: null, error: errorMessage(e, "trendUnavailable") });
          again(RETRY_MS);
        },
      );
    };
    run();
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, []);
  return reading;
}
