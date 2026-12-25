import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { allBotRows } from "./botRows";
import { isLiveView, useStrategyLive } from "./strategy/useStrategyLive";

export interface LiveBlocker {
  name: string;
  path: string;
}

/**
 * The bots with real money in play, as Rust's `live_exposure` reads it: a
 * Live DCA / Grid bot switched on or holding a real position, a desk bot in
 * Live mode, or a real position of a desk bot. Key changes and vault locks
 * are refused while any is left (vaultBusyLive); this names them.
 */
export function useLiveBlockers(): LiveBlocker[] {
  const { t } = useTranslation();
  const { desk, strategy } = useDeskContext();
  const { views } = useStrategyLive();
  const out: LiveBlocker[] = [];
  for (const v of views.filter(isLiveView)) {
    const bot = strategy.bots?.find((b) => b.id === v.botId);
    out.push({ name: bot?.name ?? v.label?.name ?? v.botId, path: `/bots/${v.botId}` });
  }
  if (desk.loaded) {
    const realKinds = new Set(desk.status.openPositions.filter((p) => p.live).map((p) => p.botKind));
    for (const r of allBotRows(desk.status)) {
      if (r.live || realKinds.has(r.kind)) out.push({ name: r.name ?? t(`bots.kind.${r.kind}`), path: `/bots/${r.id}` });
    }
  }
  return out;
}
