import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { SignInLine } from "@/components/Membership/SignInLine/SignInLine";
import { Button } from "@/components/ui/Button/Button";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { Panel } from "@/components/ui/Panel/Panel";
import { localeForLanguage } from "@/i18n";
import { formatNumber, formatSignedPercent, NO_VALUE, pnlToneAttr } from "@/lib/format";
import type { CrashReplayDto, CrashReplayRow } from "@/lib/ipc/strategy/backtest";
import type { StrategyConfig } from "@/lib/ipc/strategy/strategy";
import { hasProtectiveLevel } from "@/lib/liveMode";
import { backtestErrorText } from "@/lib/strategyText";
import { useCrashReplay } from "./crashReplayStore";
import "./CrashReplay.css";

const DAY = 86_400_000;

/** A window the symbol minimum refused at that window's first price. */
const BELOW_MIN = "paperOrderBelowSymbolMin";

/**
 * The rows split for display (8 Dec 2026): windows that ran keep a row each;
 * windows refused because the budget is under the symbol minimum at crash
 * prices fold into one count; any other refusal folds into another, with the
 * first reason. A refusal sentence never fills a narrow table cell.
 */
export function crashRows(dto: CrashReplayDto): { ran: CrashReplayRow[]; belowMin: number; other: CrashReplayRow[] } {
  const ran = dto.rows.filter((r) => r.result.totalPnlPct !== null);
  const refused = dto.rows.filter((r) => r.result.totalPnlPct === null);
  const belowMin = refused.filter((r) => (r.result.error ?? "").split("|")[0] === BELOW_MIN).length;
  const other = refused.filter((r) => (r.result.error ?? "").split("|")[0] !== BELOW_MIN);
  return { ran, belowMin, other };
}

/** "Budget below the minimum at crash prices in 5 of 5 windows: needs 3,050.12 USDT". */
export function crashBelowMinText(t: TFunction, dto: CrashReplayDto, locale: string): string | null {
  const { belowMin } = crashRows(dto);
  if (belowMin === 0) return null;
  const min = dto.minBudgetAtCrash ?? null;
  return min !== null
    ? t("backtest.crash.belowMin", { n: belowMin, total: dto.rows.length, min: formatNumber(min, locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 }) })
    : t("backtest.crash.belowMinNoFigure", { n: belowMin, total: dto.rows.length });
}

/**
 * "Crash replay: 3 of 5 windows lost more than 10%", over the windows that
 * ran, or that no window met the rule in the history served. When none ran
 * because of the budget, that line instead. The figures are Rust's.
 */
export function crashSummaryText(t: TFunction, dto: CrashReplayDto, locale: string): string {
  if (dto.rows.length === 0) return t("backtest.crash.summaryNone");
  const { ran } = crashRows(dto);
  if (ran.length === 0) {
    const below = crashBelowMinText(t, dto, locale);
    if (below) return below;
  }
  return t("backtest.crash.summary", {
    lost: dto.lostMoreThanLine,
    total: ran.length,
    line: formatNumber(dto.lossLinePct, locale, { maximumFractionDigits: 1 }),
  });
}

const day = (ms: number, locale: string) => new Date(ms).toLocaleDateString(locale, { timeZone: "UTC" });

/**
 * One-click replay of `cfg` through the largest 24 h falls in its pair's
 * hourly history (Rust chooses them by a fixed rule). Informational: Start
 * and Go live never wait on it.
 */
export function CrashReplayPanel({ cfg, onUseBudget }: { cfg: StrategyConfig | null; onUseBudget?: (budget: number) => void }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { entry, run } = useCrashReplay(cfg);
  const signedIn = useDeskContext().membership.view.authenticated;
  const running = entry?.status === "running";
  const dto = entry?.status === "done" ? entry.dto : null;
  const noStop = cfg ? !hasProtectiveLevel(cfg) : false;
  const split = dto ? crashRows(dto) : null;
  const belowText = dto ? crashBelowMinText(t, dto, locale) : null;
  const need = dto?.minBudgetAtCrash ?? null;
  const useButton =
    belowText && need !== null && onUseBudget && cfg && cfg.budget < need - 1e-9 ? (
      <button
        type="button"
        className="ae-sfield__fill"
        aria-label={t("strategy.budgetFloor.fillLabel", { min: formatNumber(need, locale, { maximumFractionDigits: 2 }) })}
        onClick={() => onUseBudget(need)}
      >
        {t("strategy.budgetFloor.fill")}
      </button>
    ) : null;

  const columns: DataColumn<CrashReplayRow>[] = [
    {
      id: "fall",
      header: t("backtest.crash.col.fall"),
      keep: true,
      cell: (r) => (
        <>
          <span className="tabular">{day(r.window.fallFromMs, locale)}</span>
          <span className="ae-crash__sub tabular">{formatSignedPercent(r.window.fallPct, locale)}</span>
        </>
      ),
    },
    {
      id: "net",
      header: t("backtest.col.net"),
      numeric: true,
      cell: (r) => (r.result.totalPnlPct !== null ? formatSignedPercent(r.result.totalPnlPct, locale) : NO_VALUE),
      tone: (r) => (r.result.totalPnlPct !== null ? pnlToneAttr(r.result.totalPnlPct) : "muted"),
    },
    {
      id: "dd",
      header: t("strategy.col.drawdownShort"),
      headerTip: t("backtest.col.maxDd"),
      detailLabel: t("backtest.col.maxDd"),
      numeric: true,
      cell: (r) => (r.result.maxDrawdownPct !== null ? formatSignedPercent(r.result.maxDrawdownPct, locale) : NO_VALUE),
    },
    {
      id: "liq",
      header: t("backtest.crash.col.liquidated"),
      cell: (r) => (r.result.totalPnlPct === null ? NO_VALUE : t(r.result.liquidations > 0 ? "backtest.crash.yes" : "backtest.crash.no")),
      tone: (r) => (r.result.liquidations > 0 ? "down" : undefined),
    },
    {
      id: "stop",
      header: t("backtest.crash.col.stop"),
      priority: 2,
      cell: (r) =>
        r.result.totalPnlPct === null ? NO_VALUE : noStop ? t("backtest.crash.noStop") : t(r.result.stopFired ? "backtest.crash.yes" : "backtest.crash.no"),
    },
    {
      id: "window",
      header: t("backtest.window"),
      priority: 3,
      cell: (r) => (
        <span className="tabular">
          {day(r.window.startMs, locale)} – {day(r.window.endMs - 1, locale)}
        </span>
      ),
    },
  ];

  return (
    <Panel
      title={t("backtest.crash.title")}
      aside={
        signedIn ? (
          <Button size="xs" variant="secondary" disabled={!cfg || running} aria-busy={running || undefined} onClick={run}>
            {running ? t("backtest.crash.running") : dto ? t("backtest.crash.again") : t("backtest.crash.run")}
          </Button>
        ) : null
      }
    >
      <p className="ae-field__hint">
        {t("backtest.crash.rule", { n: dto?.windowsAsked ?? 5, before: (dto?.beforeMs ?? 3 * DAY) / DAY, after: (dto?.afterMs ?? 4 * DAY) / DAY })}
      </p>
      {!signedIn ? <SignInLine>{t("membership.needs.candles")}</SignInLine> : null}
      <div aria-live="polite">
        {entry?.status === "error" && !signedIn ? null : entry?.status === "error" ? (
          <p className="ae-error">{backtestErrorText(t, entry.error)}</p>
        ) : dto ? (
          <>
            <p className="ae-crash__summary" data-tone={dto.lostMoreThanLine > 0 ? "down" : split && split.ran.length === 0 && belowText ? "warn" : undefined}>
              {crashSummaryText(t, dto, locale)}
              {split && split.ran.length === 0 ? useButton : null}
            </p>
            {split && split.ran.length > 0 && belowText ? (
              <p className="ae-crash__note" data-tone="warn">
                {belowText}
                {useButton}
              </p>
            ) : null}
            {split && split.other.length > 0 ? (
              <p className="ae-crash__note ae-muted">
                {t("backtest.crash.notRun", { n: split.other.length, reason: backtestErrorText(t, split.other[0].result.error ?? "historyEmpty") })}
              </p>
            ) : null}
            {split && split.ran.length > 0 ? (
              <DataTable label={t("backtest.crash.title")} columns={columns} rows={split.ran} rowKey={(r) => String(r.window.rank)} bare compact />
            ) : null}
            <p className="ae-muted ae-crash__meta">
              {dto.rows.length < dto.windowsAsked && dto.rows.length > 0
                ? `${t("backtest.crash.fewer", { n: dto.rows.length, asked: dto.windowsAsked })} · `
                : ""}
              {t("backtest.crash.history", {
                from: day(dto.historyFromMs, locale),
                to: day(dto.historyToMs - 1, locale),
                bars: formatNumber(dto.historyBars, locale),
                source: dto.source || NO_VALUE,
              })}
            </p>
          </>
        ) : null}
      </div>
    </Panel>
  );
}

/**
 * The crash replay as one line of the Live check list: its summary when
 * these settings were replayed, otherwise a button to run it. Never a
 * requirement.
 */
export function CrashReplayLine({ cfg }: { cfg: StrategyConfig | null }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { entry, run } = useCrashReplay(cfg);
  const signedIn = useDeskContext().membership.view.authenticated;
  // Informational, so signed out it is left out: the account line above asks once.
  if (!signedIn) return null;
  return (
    <li data-info aria-live="polite">
      <span className="ae-reqlist__icon" aria-hidden="true" />
      <span className="ae-reqlist__text">
        {entry?.status === "done"
          ? crashSummaryText(t, entry.dto, locale)
          : entry?.status === "error"
            ? `${t("backtest.crash.title")}: ${backtestErrorText(t, entry.error)}`
            : t("backtest.crash.title")}
      </span>
      {entry?.status === "done" || entry?.status === "error" ? null : (
        <Button className="ae-reqlist__go" variant="ghost" size="xs" disabled={!cfg || entry?.status === "running"} onClick={run}>
          {entry?.status === "running" ? t("backtest.crash.running") : t("backtest.crash.run")}
        </Button>
      )}
    </li>
  );
}
