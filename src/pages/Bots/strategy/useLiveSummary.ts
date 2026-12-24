import { useEffect, useState } from "react";
import { errorMessage } from "@/lib/ipc/bridge";
import { strategyBudgetFloor, strategyPreview, type PreviewDto, type StrategyConfig } from "@/lib/ipc/strategy/strategy";
import { saveMinimum } from "./budgetFloor";

export interface LiveSummary {
  preview: PreviewDto | null;
  error: string | null;
  minBudget: number | null;
}

const REFRESH_MS = 30_000;

/**
 * The Summary card of a bot on real money. Its settings are locked, so no
 * form is mounted to fill the card; this reads the same two Rust figures the
 * form reads. `configKey` is the config as JSON ("" = off), so a reload that
 * returns equal settings does not start over. A failed read says why and is
 * tried again.
 */
export function useLiveSummary(configKey: string, botId: string): LiveSummary {
  const [state, setState] = useState<LiveSummary & { key: string }>({ key: "", preview: null, error: null, minBudget: null });
  useEffect(() => {
    if (!configKey) return;
    const cfg = JSON.parse(configKey) as StrategyConfig;
    let alive = true;
    const read = async () => {
      const [p, f] = await Promise.allSettled([strategyPreview(cfg, null, botId), strategyBudgetFloor(cfg)]);
      if (!alive) return;
      const minBudget = f.status === "fulfilled" ? saveMinimum({ status: "ready", floor: f.value }) : null;
      setState((old) => {
        const kept = old.key === configKey ? old : null;
        return p.status === "fulfilled"
          ? { key: configKey, preview: p.value, error: null, minBudget: minBudget ?? kept?.minBudget ?? null }
          : { key: configKey, preview: kept?.preview ?? null, error: errorMessage(p.reason, "priceUnavailable"), minBudget: minBudget ?? kept?.minBudget ?? null };
      });
    };
    void read();
    const timer = window.setInterval(() => void read(), REFRESH_MS);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [configKey, botId]);
  return state.key === configKey ? state : { preview: null, error: null, minBudget: null };
}
