import { useEffect, useState } from "react";
import type { TFunction } from "i18next";
import { formatNumber, formatSignedPercent } from "@/lib/format";
import { strategyTails, type BotTail } from "@/lib/ipc/strategy/strategy";

const DAY = 86_400_000;

/** "3 d 4 h" / "5 h"; "None" for no deal. */
export function dealDuration(t: TFunction, ms: number): string {
  if (ms <= 0) return t("backtest.duration.none");
  const days = Math.floor(ms / DAY);
  const hours = Math.round((ms % DAY) / 3_600_000);
  return days > 0 ? t("backtest.duration.dh", { d: days, h: hours }) : t("backtest.duration.h", { h: Math.max(1, hours) });
}

/**
 * The loss tail that sits next to a win rate: worst adverse move of any
 * deal (the open one included), liquidations, the open deal and the longest
 * deal. One line for a table cell.
 */
export function tailLine(t: TFunction, tail: BotTail, locale: string, now: number): string {
  const parts = [
    t("strategy.tail.worst", { value: formatSignedPercent(tail.worstAdversePct, locale) }),
    t("strategy.tail.liquidations", { n: formatNumber(tail.liquidations, locale) }),
    t("strategy.tail.longest", { value: dealDuration(t, tail.longestCycleMs) }),
  ];
  if (tail.openSince !== null) parts.push(t("strategy.tail.openFor", { value: dealDuration(t, Math.max(0, now - tail.openSince)) }));
  return parts.join(" · ");
}

/** Every bot's tail by id (strategy_tails), read again when `key` changes. */
export function useStrategyTails(key: string): Map<string, BotTail> | null {
  const [tails, setTails] = useState<Map<string, BotTail> | null>(null);
  useEffect(() => {
    let live = true;
    strategyTails()
      .then((rows) => {
        if (live) setTails(new Map(rows.map((r) => [r.botId, r])));
      })
      .catch(() => {
        if (live) setTails(new Map());
      });
    return () => {
      live = false;
    };
  }, [key]);
  return tails;
}
