import type { ReactNode } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { Link } from "@/app/router/router";
import { FactList, Panel } from "@/components/ui/Panel/Panel";
import { Tooltip } from "@/components/ui/Tooltip/Tooltip";
import { localeForLanguage } from "@/i18n";
import { formatPrice, formatSignedPercent, NO_VALUE } from "@/lib/format";
import type { MarketTrend } from "@/lib/ipc/market/trend";
import { useMarketTrend, type TrendReading } from "@/lib/ipc/market/useMarketTrend";
import { isActive, type StrategyBotView } from "@/lib/ipc/strategy/strategy";
import { FIT_PERIOD, templateFit } from "@/lib/marketFit";
import "./MarketTrend.css";

const FAQ_PATH = "/faq?s=market-trend";

/*
 * BTC against its 50-day average, as numbers only. v0.4 took the direction
 * words out of the app (owner, 3 Dec 2026): no "trend up / down" label, no
 * arrow, no pill. The confirmed side of the average (`trend.state`) is still
 * read by the long-grid gate. The bot note below states where the close sits
 * against the average, as a fact.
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
        <p className="ae-subtle">{t("trend.fit.short.unavailable")}</p>
      ) : (
        <p className="ae-subtle">{t("workspace.loading")}</p>
      )}
    </Panel>
  );
}

/** Which way a DCA / Grid bot is set up; a neutral grid takes no side. */
export type FitSide = "long" | "short" | "neutral";

/**
 * True while BTC's last daily close is on the other side of its 50-day
 * average from the bot. Read from the same number the text shows
 * (`gapPct`), so the two cannot disagree on a day the confirmed state lags.
 */
export function fitAgainst(side: FitSide, trend: MarketTrend | null): boolean {
  if (!trend || side === "neutral") return false;
  return side === "long" ? trend.gapPct < 0 : trend.gapPct >= 0;
}

/** "Dec 2024" from "2024-12". */
function fitMonth(ym: string, locale: string): string {
  return new Date(`${ym}-01T00:00:00Z`).toLocaleDateString(locale, { month: "short", year: "numeric", timeZone: "UTC" });
}

/** The full reading, behind the banner's Details. */
function fitText(t: TFunction, locale: string, side: FitSide, templateId: string | null, reading: TrendReading): string {
  const k = (name: string) => `trend.fit.${name}`;
  const out = [t(k(side === "long" ? "gainsRise" : side === "short" ? "gainsFall" : "noSide"))];
  const { trend, error } = reading;
  if (trend) out.push(t(k(trend.gapPct < 0 ? "below" : "above"), { gap: formatSignedPercent(trend.gapPct, locale) }));
  else if (error) out.push(t(k("unavailable")));
  const fit = templateId ? templateFit(templateId) : null;
  if (fit) {
    const bothLost = side === "neutral" && fit.rising.meanPct < 0 && fit.falling.meanPct < 0;
    out.push(
      t(k(bothLost ? "testBothLost" : "test"), {
        from: fitMonth(FIT_PERIOD.first, locale),
        to: fitMonth(FIT_PERIOD.last, locale),
        rise: formatSignedPercent(fit.rising.meanPct, locale, 1),
        riseMonths: fit.rising.months,
        fall: formatSignedPercent(fit.falling.meanPct, locale, 1),
        fallMonths: fit.falling.months,
      }),
      t("trend.fit.basis"),
    );
  }
  return out.join(" ");
}

/** "Test average: +3.4% in months BTC rose, -5.7% in months BTC fell."; null for a custom bot. */
function testLine(t: TFunction, locale: string, templateId: string | null): string | null {
  const fit = templateId ? templateFit(templateId) : null;
  return fit
    ? t("trend.fit.short.row", {
        rise: formatSignedPercent(fit.rising.meanPct, locale, 1),
        fall: formatSignedPercent(fit.falling.meanPct, locale, 1),
      })
    : null;
}

/**
 * The outcome in one line: where BTC is against the bot and what the
 * template averaged each way (owner, 22 Dec 2026: results, not an
 * explanation). A neutral grid takes no side, so BTC is left out. Empty
 * when there is nothing to say (a custom bot while BTC loads).
 */
function fitSummary(t: TFunction, locale: string, side: FitSide, templateId: string | null, { trend, error }: TrendReading): string {
  const btc =
    side === "neutral" ? null : trend ? t(`trend.fit.short.${trend.gapPct < 0 ? "below" : "above"}`) : error ? t("trend.fit.short.unavailable") : null;
  return [btc, testLine(t, locale, templateId)].filter(Boolean).join(" ");
}

/** The warning mark: a shape and a spoken word beside the colour. */
function FitMark() {
  const { t } = useTranslation();
  return (
    <>
      <svg className="ae-fitnote__mark" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
        <path d="M8 1.5 15 14H1Z" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" />
        <path d="M8 6v4M8 11.6v.9" stroke="currentColor" strokeWidth="1.5" />
      </svg>
      <span className="ae-visually-hidden">{t("trend.fit.warning")} </span>
    </>
  );
}

/** A template row under `MarketFitTableNote`, which holds what every row shares. */
export function MarketFitRow({ side, templateId }: { side: FitSide; templateId: string }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const against = fitAgainst(side, useMarketTrend().trend);
  const test = testLine(t, locale, templateId);
  return (
    <span className="ae-fitline" data-tone={against ? "warn" : "info"} data-testid="market-fit">
      {against ? <FitMark /> : null}
      {t(`trend.fit.short.${side === "long" ? "gainsRise" : side === "short" ? "gainsFall" : "noSide"}`)}
      {test ? ` ${test}` : null}
    </span>
  );
}

/** Above the templates table: where BTC is, and what the rows' averages are. */
export function MarketFitTableNote() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { trend, error } = useMarketTrend();
  const months = templateFit("dca_long_classic");
  return (
    <p className="ae-subtle" data-testid="market-fit-table">
      {trend
        ? `${t(`trend.fit.${trend.gapPct < 0 ? "below" : "above"}`, { gap: formatSignedPercent(trend.gapPct, locale) })} `
        : error
          ? `${t("trend.fit.unavailable")} `
          : null}
      {months
        ? `${t("trend.fit.table", {
            from: fitMonth(FIT_PERIOD.first, locale),
            to: fitMonth(FIT_PERIOD.last, locale),
            riseMonths: months.rising.months,
            fallMonths: months.falling.months,
          })} `
        : null}
      <Link to={FAQ_PATH} className="ae-link">
        {t("trend.more")}
      </Link>
    </p>
  );
}

/** One line for a table row or a card. */
function FitLine({ side, templateId, reading }: { side: FitSide; templateId: string | null; reading: TrendReading }) {
  const { t, i18n } = useTranslation();
  const text = fitSummary(t, localeForLanguage(i18n.resolvedLanguage ?? "en"), side, templateId, reading);
  if (!text) return null;
  const against = fitAgainst(side, reading.trend);
  return (
    <span className="ae-fitline" data-tone={against ? "warn" : "info"} data-testid="market-fit">
      {against ? <FitMark /> : null}
      {text}
    </span>
  );
}

/**
 * What a DCA / Grid bot's side means now, in one line: where BTC sits
 * against its 50-day average and, for an unchanged template (`templateId`),
 * its test averages in months BTC rose and in months it fell; the period and
 * the method open under Details. Facts only,
 * no verdict; a warning only while BTC is on the other side. It never
 * touches Start or Stop. Without BTC data it says so and keeps the rest.
 * `gate`: the long-grid switch that holds new cycles while the confirmed
 * close is below the average (StrategyConfig.pauseInBtcDowntrend).
 */
export function MarketFitNote({
  side,
  templateId = null,
  compact = false,
  gate,
}: {
  side: FitSide;
  templateId?: string | null;
  compact?: boolean;
  gate?: { on: boolean; set: (on: boolean) => void };
}) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const reading = useMarketTrend();
  if (compact) return <FitLine side={side} templateId={templateId} reading={reading} />;
  const summary = fitSummary(t, locale, side, templateId, reading);
  if (!summary) return null;
  const against = fitAgainst(side, reading.trend);
  const offer = against && reading.trend?.state === "down" && gate;
  return (
    <div className="ae-banner ae-fitnote" data-tone={against ? "warn" : "info"} role="note" data-testid="market-fit">
      {against ? <FitMark /> : null}
      <div className="ae-fitnote__text">
        <span data-testid="market-fit-summary">{summary}</span>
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
        <details className="ae-fitnote__more">
          <summary>{t("table.details")}</summary>
          <p>
            {fitText(t, locale, side, templateId, reading)}{" "}
            <Link to={FAQ_PATH} className="ae-link">
              {t("trend.more")}
            </Link>
          </p>
        </details>
      </div>
    </div>
  );
}

type FitBot = Pick<StrategyBotView, "side" | "runState" | "acceptingNewCycles" | "presetId" | "presetUnchanged">;

/** The template whose figures describe this bot: only an unchanged one. */
function fitTemplate(v: FitBot): string | null {
  return v.presetUnchanged ? v.presetId : null;
}

/**
 * The bot lists' line: beside Start on a bot that can be started, and on a
 * running bot only while BTC is on the other side. Null = no line.
 */
export function useBotFitLine(): (v: FitBot) => ReactNode | null {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const reading = useMarketTrend();
  return (v) => {
    if (v.runState === "dead" || (isActive(v) && !fitAgainst(v.side, reading.trend))) return null;
    // Nothing to say = no note row at all.
    if (!fitSummary(t, locale, v.side, fitTemplate(v), reading)) return null;
    return <FitLine side={v.side} templateId={fitTemplate(v)} reading={reading} />;
  };
}

/** A row's control message and its BTC line, one under the other; null when there is neither. */
export function joinNotes(first: ReactNode, second: ReactNode): ReactNode | null {
  if (!first || !second) return first || second || null;
  return (
    <>
      {first}
      {second}
    </>
  );
}

/**
 * The bot page's note under its controls: always while the bot can be
 * started; on a running one while BTC is on the other side, or when BTC
 * data is missing and that cannot be told.
 */
export function BotFitNote({ view }: { view: FitBot }) {
  const { trend, error } = useMarketTrend();
  if (view.runState === "dead") return null;
  if (isActive(view) && !fitAgainst(view.side, trend) && !(error && view.side !== "neutral")) return null;
  return <MarketFitNote side={view.side} templateId={fitTemplate(view)} />;
}
