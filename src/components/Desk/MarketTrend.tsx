import { useTranslation } from "react-i18next";
import { Link } from "@/app/router/router";
import { FactList, Panel } from "@/components/ui/Panel/Panel";
import { Tooltip } from "@/components/ui/Tooltip/Tooltip";
import { localeForLanguage } from "@/i18n";
import { formatPrice, formatSignedPercent, NO_VALUE } from "@/lib/format";
import { useMarketTrend } from "@/lib/ipc/market/useMarketTrend";
import "./MarketTrend.css";

const FAQ_PATH = "/faq?s=market-trend";

/*
 * BTC against its 50-day average, as numbers only. v0.4 took the direction
 * words out of the app (owner, 3 Dec 2026): no "trend up / down" label, no
 * arrow, no pill. The confirmed side of the average (`trend.state`) is still
 * read by the long-grid gate and by the form note below, which states it as
 * a fact about the close and the average.
 */

/** Header chip: BTC's change over the last 30 daily closes. */
export function MarketTrendChip() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { trend } = useMarketTrend();
  if (!trend || trend.change30dPct === null) return null;
  return (
    <Tooltip content={t("trend.chipTooltip")} placement="bottom">
      <Link to="/bots" className="ae-trendchip tabular">
        {t("trend.chip", { change: formatSignedPercent(trend.change30dPct, locale, 1) })}
      </Link>
    </Tooltip>
  );
}

/** Side panel on All bots: close, 50-day average, distance, 30-day change. */
export function MarketTrendPanel() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { trend, error } = useMarketTrend();
  return (
    <Panel title={t("trend.title")}>
      {trend ? (
        <>
          <FactList
            rows={[
              { label: t("trend.close"), value: formatPrice(trend.close, locale) },
              { label: t("trend.sma50"), value: formatPrice(trend.sma50, locale) },
              { label: t("trend.gap"), value: formatSignedPercent(trend.gapPct, locale) },
              {
                label: t("trend.change30"),
                value: trend.change30dPct === null ? NO_VALUE : formatSignedPercent(trend.change30dPct, locale),
              },
            ]}
          />
          <p className="ae-subtle">
            <Link to={FAQ_PATH} className="ae-link">
              {t("trend.more")}
            </Link>
          </p>
        </>
      ) : error ? (
        <p className="ae-error">{error}</p>
      ) : (
        <p className="ae-subtle">{t("workspace.loading")}</p>
      )}
    </Panel>
  );
}

/**
 * Form note: where BTC's daily close sits against its 50-day average, and a
 * warning when the bot opens only longs while the close is below it (or only
 * shorts while it is above). `gate`: the long-grid switch that holds new
 * cycles while the close is below the average
 * (StrategyConfig.pauseInBtcDowntrend), offered in place.
 */
export function TrendMismatchNote({
  long,
  short,
  gate,
}: {
  long: boolean;
  short: boolean;
  gate?: { on: boolean; set: (on: boolean) => void };
}) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { trend } = useMarketTrend();
  if (!trend) return null;
  const below = trend.state === "down";
  const against = (below && long && !short) || (!below && short && !long);
  const offer = against && below && gate;
  const args = { gap: formatSignedPercent(trend.gapPct, locale), days: trend.days };
  return (
    <p className="ae-banner" data-tone={against ? "warn" : "info"}>
      {against ? t(below ? "trend.warn.longBelow" : "trend.warn.shortAbove", args) : t("trend.formNow", args)}{" "}
      <Link to={FAQ_PATH} className="ae-link">
        {t("trend.more")}
      </Link>
      {offer ? (
        gate.on ? (
          <> · {t("trend.gateOn")}</>
        ) : (
          <>
            {" · "}
            <button type="button" className="ae-link" onClick={() => gate.set(true)}>
              {t("trend.gateOffer")}
            </button>
          </>
        )
      ) : null}
    </p>
  );
}
