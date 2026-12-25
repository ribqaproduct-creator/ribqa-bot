import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { KpiGrid } from "@/components/ui/KpiGrid/KpiGrid";
import { KpiTile } from "@/components/ui/KpiTile/KpiTile";
import { localeForLanguage } from "@/i18n";
import { formatPnl, NO_VALUE, pnlToneAttr } from "@/lib/format";
import type { StrategyBotView, StrategyKind } from "@/lib/ipc/strategy/strategy";
import { allBotRows, signalBotRows, type BotRow } from "./botRows";
import { deskStateKey, strategyStateKey } from "./botStateKey";
import { isLiveView, useStrategyLive } from "./strategy/useStrategyLive";
import { bookBotIsReal, strategyBotMoney, sumMoney, totalOf, useSignalBotMoney, withTag, type BotMoney } from "./botMoney";

export type BotsScope = "all" | "signal" | StrategyKind;

/**
 * The bots of a page at a glance: how many run, what they have open, what
 * that would book now, what they have realized, and the two together. The
 * same figures as the bot tables below, summed.
 */
export function BotsSummary({ scope }: { scope: BotsScope }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { desk, risk, strategy } = useDeskContext();
  const signalMoney = useSignalBotMoney();
  const { viewFor } = useStrategyLive();
  if (!desk.loaded) return null;

  // All bots counts the TradingView bot too; the signal page its own three.
  const cap = risk.state?.maxCapitalQuote ?? null;
  const book = scope === "all" ? allBotRows(desk.status, cap) : scope === "signal" ? signalBotRows(desk.status, cap) : [];
  const signals = book.filter((r) => r.config);
  const strategies = scope === "signal" ? [] : (strategy.bots ?? []).filter((b) => scope === "all" || b.kind === scope);
  const total = signals.length + strategies.length;
  if (total === 0) return null;
  // The same state key as the rows and the State filter.
  const running =
    signals.filter((r) => deskStateKey(r) === "running").length + strategies.filter((b) => strategyStateKey(b, viewFor(b.id)) === "running").length;
  // Real and simulated money are summed apart and never shown as one figure.
  const isRealSignal = (r: BotRow) => bookBotIsReal(desk.status, r.kind);
  const isRealStrategy = (b: StrategyBotView) => isLiveView(viewFor(b.id));
  const moneyOf = (real: boolean) => {
    const rows = [
      ...signals.filter((r) => isRealSignal(r) === real).map((r) => signalMoney(r.kind)),
      ...strategies.filter((b) => isRealStrategy(b) === real).map((b) => strategyBotMoney(b, viewFor(b.id))),
    ];
    return rows.length > 0 ? sumMoney(rows) : null;
  };
  const realMoney = moneyOf(true);
  const simMoney = moneyOf(false);
  const positions = signals.reduce((n, r) => n + r.openPositions, 0);
  const cycles = strategies.filter((b) => b.openCycle).length;
  const usdt = (n: number | null) => (n === null ? NO_VALUE : formatPnl(n, locale).text);
  // With real money in the list the headline is the real figure, marked; the
  // simulated one of the Paper bots stands under it.
  const tile = (label: string, pick: (m: BotMoney) => number | null, note: string) => {
    const head = realMoney ?? simMoney!;
    const v = pick(head);
    return (
      <KpiTile
        label={realMoney ? withTag(label, t("strategy.col.realTag")) : label}
        value={usdt(v)}
        tone={v === null ? undefined : pnlToneAttr(v)}
        note={
          realMoney && simMoney ? (
            <>
              <span>{t("botsSummary.paperToo", { amount: usdt(pick(simMoney)) })}</span>
              <span>{note}</span>
            </>
          ) : (
            note
          )
        }
      />
    );
  };

  return (
    <KpiGrid minTile={150} label={t("botsSummary.label")}>
      <KpiTile label={t("botsSummary.running")} value={t("botsSummary.runningOf", { running, total })} />
      {tile(
        t("dashboard.col.openPnl"),
        (m) => (m.open === 0 ? null : m.openPnl),
        scope === "signal"
          ? t("botsSummary.positions", { count: positions })
          : scope === "all"
            ? t("botsSummary.positionsCycles", { positions, cycles })
            : t("botsSummary.cycles", { count: cycles }),
      )}
      {tile(t("dashboard.col.realized"), (m) => m.realized, t("botsSummary.realizedNote"))}
      {tile(t("dashboard.col.totalClosedOpen"), totalOf, t("botsSummary.totalNote"))}
    </KpiGrid>
  );
}
