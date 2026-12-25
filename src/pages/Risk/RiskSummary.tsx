import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { KpiGrid } from "@/components/ui/KpiGrid/KpiGrid";
import { KpiTile, Meter } from "@/components/ui/KpiTile/KpiTile";
import { localeForLanguage } from "@/i18n";
import { formatNumber, formatPnl, formatUsdt, NO_VALUE, pnlToneAttr } from "@/lib/format";
import { ordersOnTestnet, scopeLabelKey } from "@/lib/liveMode";
import { dailyLossUsed, judgedPositions, stopRisk, stopsWouldTrip, strategyRoom } from "@/lib/riskReadout";

/**
 * Risk & safety, at the top: what every stop filling would book now, the
 * room left before the daily stop, capital in use, and the DCA / Grid budget
 * and breaker. Each figure is read from the desk; none is estimated.
 */
export function RiskSummary() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { desk, risk, strategy, dailyStop } = useDeskContext();
  const s = desk.status;
  const r = risk.state;
  const usdt = (n: number) => formatUsdt(n, locale);
  const signed = (n: number) => formatPnl(n, locale).text;
  const pct = (part: number, whole: number) => formatNumber((part / whole) * 100, locale, { maximumFractionDigits: 1 });

  const stops = stopRisk(s.openPositions, s.atStop);
  // The engine's own figures (Rust risk/daily_stop.rs), not the History scope's.
  const day = dailyStop?.view ?? null;
  const judged = day ? stopRisk(judgedPositions(s.openPositions, day.scope), s.atStop) : null;
  const tripped = desk.loaded && s.killSwitchTripped;
  const wouldTrip = day && day.room !== null && judged ? stopsWouldTrip(judged.atStops, day.room) : false;
  const sr = strategy.risk ? strategyRoom(strategy.risk) : null;

  return (
    <KpiGrid minTile={170} label={t("safety.summary.label")}>
      <KpiTile
        label={t("safety.summary.atStops")}
        value={!desk.loaded ? null : stops.positions === 0 ? NO_VALUE : signed(stops.atStops)}
        tone={stops.positions === 0 ? undefined : pnlToneAttr(stops.atStops)}
        note={
          !desk.loaded
            ? undefined
            : stops.positions === 0
              ? t("safety.summary.noPositions")
              : r
                ? t("safety.summary.atStopsNote", { count: stops.positions, pct: pct(-Math.min(0, stops.atStops), r.balance) })
                : undefined
        }
      />
      <KpiTile
        label={
          day
            ? t("safety.summary.dailyLeftScoped", { scope: t(scopeLabelKey(day.scope, ordersOnTestnet(s, desk.loaded))) })
            : t("safety.summary.dailyLeft")
        }
        value={!day ? (dailyStop?.failed ? NO_VALUE : null) : tripped || day.room === null ? NO_VALUE : usdt(day.room)}
        tone={tripped || wouldTrip ? "down" : undefined}
        note={
          !day ? (
            dailyStop?.failed ? t("safety.dailyStopFailed") : undefined
          ) : day.limit === null && !tripped ? (
            t("safety.walletPending")
          ) : (
            <>
              <Meter fraction={dailyLossUsed(day)} label={t("safety.killSwitch.meter")} />
              <span>
                {tripped
                  ? t("safety.summary.tripped")
                  : judged!.positions === 0
                    ? t("safety.summary.ofLimit", { limit: usdt(day.limit ?? 0) })
                    : wouldTrip
                      ? t("safety.summary.wouldTrip")
                      : t("safety.summary.roomForStops")}
              </span>
            </>
          )
        }
      />
      <KpiTile
        label={t("dashboard.kpi.capitalInUse")}
        value={desk.loaded ? usdt(stops.capital) : null}
        note={r && r.balance > 0 ? t("dashboard.ofBalance", { pct: pct(stops.capital, r.balance) }) : undefined}
      />
      <KpiTile
        label={t("safety.summary.strategyBudget")}
        value={sr ? `${usdt(sr.reserved)}` : null}
        note={
          sr ? (
            <>
              <Meter fraction={sr.cap > 0 ? sr.reserved / sr.cap : 0} label={t("safety.summary.strategyBudget")} />
              <span>{t("safety.summary.budgetNote", { cap: usdt(sr.cap), free: usdt(sr.free) })}</span>
            </>
          ) : undefined
        }
      />
      <KpiTile
        label={t("safety.summary.breakerLeft")}
        value={sr ? (strategy.risk?.tripped ? NO_VALUE : usdt(sr.ddLeft)) : null}
        tone={strategy.risk?.tripped ? "down" : undefined}
        note={
          sr ? (
            <>
              <Meter fraction={sr.ddLimit > 0 ? sr.ddUsed / sr.ddLimit : 0} label={t("safety.summary.breakerLeft")} />
              <span>
                {strategy.risk?.tripped
                  ? t("strategy.notes.portfolioDdTripped")
                  : t("safety.summary.breakerNote", { limit: usdt(sr.ddLimit), bots: strategy.risk?.breakerBots ?? 0 })}
              </span>
            </>
          ) : undefined
        }
      />
    </KpiGrid>
  );
}
