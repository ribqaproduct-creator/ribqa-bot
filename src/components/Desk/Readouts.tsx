import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { ordersOnTestnet, scopeLabelKey } from "@/lib/liveMode";
import { dailyLossUsed } from "@/lib/riskReadout";
import { Link } from "@/app/router/router";
import { Chip } from "@/components/ui/Chip/Chip";
import { Meter } from "@/components/ui/KpiTile/KpiTile";
import { FactList, Panel } from "@/components/ui/Panel/Panel";
import { localeForLanguage } from "@/i18n";
import { formatPercent, formatPnl, formatSignedUsdt, NO_VALUE, pnlToneAttr } from "@/lib/format";

/** BTC regime as the engine last read it (bot_status.btcRegime). */
export function RegimeBadge() {
  const { t } = useTranslation();
  const { desk } = useDeskContext();
  const regime = desk.loaded ? desk.status.btcRegime : "unknown";
  return (
    <Chip tone={regime === "normal" ? "success" : regime === "break" ? "danger" : "warn"}>
      {t(`statusbar.regime.${regime}`)}
    </Chip>
  );
}

/** Regime card: state and what it blocks. */
export function RegimeCard() {
  const { t } = useTranslation();
  const { desk } = useDeskContext();
  const regime = desk.loaded ? desk.status.btcRegime : "unknown";
  return (
    <Panel title={t("safety.regime.title")} aside={<RegimeBadge />}>
      <p className="ae-muted">{t(`safety.regime.effect.${regime}`)}</p>
    </Panel>
  );
}

/**
 * Compact risk level readout. Each row names the bots it covers: the
 * position cap and the daily stop hold TradingView and Pine only;
 * DCA and Grid bots sit under their own budget cap and portfolio breaker.
 * Shown in the Risk & safety summary panel (`link` off there: it is the page).
 */
export function RiskReadout({ link = true }: { link?: boolean }) {
  const { t } = useTranslation();
  const { risk, strategy } = useDeskContext();
  const s = risk.state;
  const sr = strategy.risk;
  return (
    <Panel
      title={t("safety.level.title")}
      aside={
        link ? (
          <Link to="/risk" className="ae-link ae-muted">
            {t("nav.risk")}
          </Link>
        ) : undefined
      }
    >
      {s ? (
        <>
          <span className="ae-risklevel" data-level={s.limits.level}>
            {t(`risk.levels.${s.limits.level}`)}
          </span>
          <FactList
            rows={[
              { label: t("safety.scope.leverageAll"), value: `${s.limits.maxLeverage}x` },
              { label: t("safety.scope.positionsPerBot"), value: s.limits.maxConcurrentPositions },
              { label: t("safety.scope.dailyStopPositions"), value: `${s.effectiveDailyLossPct}%` },
              ...(sr
                ? [
                    { label: t("safety.scope.strategyBudget"), value: `${sr.budgetCapPct}%` },
                    { label: t("safety.scope.strategyBreaker"), value: `${sr.portfolioDdPct}%` },
                  ]
                : []),
            ]}
          />
        </>
      ) : risk.error ? (
        <p className="ae-error">{risk.error}</p>
      ) : (
        <p className="ae-subtle">{t("workspace.loading")}</p>
      )}
    </Panel>
  );
}

/**
 * The daily stop: tripped or not, and today's realized result against the
 * limit, as the engine judges them (Rust risk/daily_stop.rs): real trades
 * against the wallet while a Live bot runs, simulated ones otherwise.
 * Realized only; floating loss is not part of this stop.
 */
export function KillSwitchCard() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { desk, dailyStop } = useDeskContext();
  const tripped = desk.loaded && desk.status.killSwitchTripped;
  const day = dailyStop?.view ?? null;

  return (
    <Panel
      title={t("safety.killSwitch.title")}
      tone={tripped ? "danger" : "default"}
      aside={<Chip tone={tripped ? "danger" : "success"}>{t(tripped ? "safety.killSwitch.tripped" : "safety.killSwitch.ok")}</Chip>}
    >
      <FactList
        rows={[
          {
            label: day
              ? t("safety.killSwitch.realizedTodayScoped", { scope: t(scopeLabelKey(day.scope, ordersOnTestnet(desk.status, desk.loaded))) })
              : t("safety.killSwitch.realizedToday"),
            value: day === null ? NO_VALUE : formatPnl(day.todayPnl, locale).text,
            tone: pnlToneAttr(day?.todayPnl ?? null),
          },
          {
            label: t("safety.killSwitch.limit"),
            value: !day || day.limit === null ? NO_VALUE : `${formatSignedUsdt(-day.limit, locale)} (${formatPercent(day.limitPct, locale, 1)})`,
          },
        ]}
      />
      {day?.limit ? <Meter fraction={dailyLossUsed(day)} label={t("safety.killSwitch.meter")} /> : null}
      {dailyStop?.failed ? <p className="ae-error">{t("safety.dailyStopFailed")}</p> : null}
      {day ? <p className="ae-subtle">{t(day.limit === null ? "safety.walletPending" : `safety.killSwitch.judges.${day.scope}`)}</p> : null}
      <p className="ae-subtle">{t(tripped ? "safety.killSwitch.resets" : "safety.killSwitch.scope")}</p>
    </Panel>
  );
}
