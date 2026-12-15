import type { TFunction } from "i18next";
import { useMemo, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/Button/Button";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { KpiGrid } from "@/components/ui/KpiGrid/KpiGrid";
import { KpiTile } from "@/components/ui/KpiTile/KpiTile";
import { MetaLine } from "@/components/ui/MetaLine/MetaLine";
import { Panel } from "@/components/ui/Panel/Panel";
import { localeForLanguage } from "@/i18n";
import { formatNumber, formatSignedPercent, NO_VALUE, pnlToneAttr } from "@/lib/format";
import type { Holdout, MultiStartDto, PeriodResult } from "@/lib/ipc/strategy/backtest";
import { motionStore } from "@/lib/motionPolicy";
import { backtestErrorText } from "@/lib/strategyText";
import { costModelItems } from "./costModelItems";

const DAY = 86_400_000;

function useLocale() {
  const { i18n } = useTranslation();
  return localeForLanguage(i18n.resolvedLanguage ?? "en");
}

const day = (ms: number, locale: string) => new Date(ms).toLocaleDateString(locale, { timeZone: "UTC" });

/** "Tried N settings on this pair" (null when the ledger could not be read). */
export function triedText(t: TFunction, n: number | null | undefined): string | null {
  if (typeof n !== "number" || n <= 0) return null;
  return n === 1 ? t("backtest.ledger.triedOne") : t("backtest.ledger.tried", { n });
}

/**
 * Horizontal positions (0..100) of `values` on a strip whose range always
 * includes 0, with a small margin so no dot sits on the edge.
 */
export function stripPositions(values: number[]): { zero: number; xs: number[]; lo: number; hi: number } {
  const finite = values.filter((v) => Number.isFinite(v));
  const lo = Math.min(0, ...finite);
  const hi = Math.max(0, ...finite);
  const span = hi - lo || 1;
  const pad = 4;
  const x = (v: number) => pad + ((v - lo) / span) * (100 - 2 * pad);
  return { zero: x(0), xs: values.map((v) => (Number.isFinite(v) ? x(v) : NaN)), lo, hi };
}

/** The whole multi-start strip reveal stays under this, however many starts. */
const STRIP_REVEAL_MS = 700;

/** Delay step between strip dots: 40 ms, shorter when many starts would run past the cap. */
export function stripStepMs(n: number): number {
  return n <= 1 ? 0 : Math.min(40, Math.floor(STRIP_REVEAL_MS / n));
}

/**
 * One dot per start on a net-result axis; 0 is the dashed line. The table
 * below holds the same figures. When the result arrives the dots appear in
 * start-date order (motion Full and a visible window only).
 */
function StartStrip({ rows, label }: { rows: PeriodResult[]; label: string }) {
  const locale = useLocale();
  // Decided once per mount: a result that arrived while the window was
  // hidden, or with motion off, just shows.
  const [reveal] = useState(() => motionStore.canAnimate());
  const ran = rows.filter((r) => r.totalPnlPct !== null);
  if (ran.length === 0) return null;
  const { zero, xs, lo, hi } = stripPositions(ran.map((r) => r.totalPnlPct as number));
  return (
    <figure
      className="ae-strip"
      data-reveal={reveal || undefined}
      style={{ "--strip-step": `${stripStepMs(ran.length)}ms` } as CSSProperties}
    >
      <svg className="ae-strip__svg" role="img" aria-label={label} width="100%" height="28">
        <line className="ae-strip__zero" x1={`${zero}%`} x2={`${zero}%`} y1="2" y2="26" />
        {ran.map((r, i) => (
          <circle
            key={r.startMs}
            className="ae-strip__dot"
            data-tone={pnlToneAttr(r.totalPnlPct)}
            data-liq={r.liquidations > 0 || undefined}
            cx={`${xs[i]}%`}
            cy="14"
            r="4.5"
            style={{ "--i": i } as CSSProperties}
          >
            <title>{`${day(r.startMs, locale)}: ${formatSignedPercent(r.totalPnlPct as number, locale)}`}</title>
          </circle>
        ))}
      </svg>
      <figcaption className="ae-strip__axis tabular" aria-hidden="true">
        <span>{formatSignedPercent(lo, locale)}</span>
        <span>{formatSignedPercent(hi, locale)}</span>
      </figcaption>
    </figure>
  );
}

/**
 * The multi-start result: the distribution over the start dates, a strip of
 * their net results and one row per start. Not stored as a run.
 */
export function MultiStartPanel({ dto, onClose }: { dto: MultiStartDto; onClose: () => void }) {
  const { t } = useTranslation();
  const locale = useLocale();
  const s = dto.summary;
  const pct = (v: number | null) => (v !== null ? formatSignedPercent(v, locale) : NO_VALUE);
  const tried = triedText(t, dto.triedSettings);
  // A new result remounts the strip, so its dots reveal again.
  const stripKey = useMemo(() => `${dto.symbol}:${dto.startMs}:${dto.endMs}:${Math.random()}`, [dto]);

  const columns: DataColumn<PeriodResult>[] = [
    { id: "start", header: t("backtest.multi.col.start"), keep: true, cell: (r) => <span className="tabular">{day(r.startMs, locale)}</span> },
    {
      id: "days",
      header: t("backtest.multi.col.days"),
      numeric: true,
      priority: 2,
      cell: (r) => formatNumber((r.endMs - r.startMs) / DAY, locale, { maximumFractionDigits: 1 }),
    },
    {
      id: "net",
      header: t("backtest.col.net"),
      numeric: true,
      wrap: true,
      cell: (r) => (r.totalPnlPct !== null ? formatSignedPercent(r.totalPnlPct, locale) : backtestErrorText(t, r.error ?? "historyEmpty")),
      tone: (r) => (r.totalPnlPct !== null ? pnlToneAttr(r.totalPnlPct) : "muted"),
    },
    {
      id: "dd",
      header: t("strategy.col.drawdownShort"),
      headerTip: t("backtest.col.maxDd"),
      detailLabel: t("backtest.col.maxDd"),
      numeric: true,
      cell: (r) => (r.maxDrawdownPct !== null ? formatSignedPercent(r.maxDrawdownPct, locale) : NO_VALUE),
    },
    {
      id: "liq",
      header: t("backtest.kpi.liquidations"),
      numeric: true,
      priority: 2,
      cell: (r) => r.liquidations,
      tone: (r) => (r.liquidations > 0 ? "down" : undefined),
    },
    { id: "cycles", header: t("backtest.col.cycles"), numeric: true, priority: 3, cell: (r) => (r.openAtEnd ? `${r.closedCycles} +1` : r.closedCycles) },
  ];

  return (
    <Panel
      title={t("backtest.multi.title", { n: s.starts })}
      aside={
        <span className="ae-bt__runsaside">
          {tried ? <span className="ae-muted">{tried}</span> : null}
          <Button size="xs" variant="ghost" onClick={onClose}>
            {t("backtest.multi.close")}
          </Button>
        </span>
      }
    >
      <MetaLine
        items={[
          { text: `${dto.symbol} · ${t(`filters.market.${dto.market}`)} · ${dto.interval}` },
          { text: `${day(dto.startMs, locale)} – ${day(dto.endMs - 1, locale)}` },
          { text: t("backtest.multi.rule", { n: s.starts }) },
          ...costModelItems(t, dto, locale),
        ]}
      />
      <KpiGrid>
        <KpiTile label={t("backtest.multi.kpi.median")} value={pct(s.medianNetPct)} tone={pnlToneAttr(s.medianNetPct)} />
        <KpiTile label={t("backtest.multi.kpi.worst")} value={pct(s.worstNetPct)} tone={pnlToneAttr(s.worstNetPct)} />
        <KpiTile label={t("backtest.multi.kpi.best")} value={pct(s.bestNetPct)} tone={pnlToneAttr(s.bestNetPct)} />
        <KpiTile label={t("backtest.multi.kpi.worstDd")} value={pct(s.worstDrawdownPct)} />
        <KpiTile
          label={t("backtest.kpi.liquidations")}
          value={s.liquidations}
          tone={s.liquidations > 0 ? "down" : undefined}
          note={t("backtest.multi.kpi.liqStarts", { n: s.liquidatedStarts, of: s.ran })}
        />
        <KpiTile
          label={t("backtest.multi.kpi.losing")}
          value={t("backtest.multi.kpi.ofStarts", { n: s.losingStarts, of: s.ran })}
          tone={s.losingStarts > 0 ? "down" : undefined}
          note={s.pausedStarts !== undefined ? t("backtest.multi.kpi.pausedStarts", { n: s.pausedStarts, of: s.ran }) : undefined}
        />
      </KpiGrid>
      {s.ran < s.starts ? <p className="ae-muted">{t("backtest.multi.refused", { n: s.starts - s.ran })}</p> : null}
      <StartStrip
        key={stripKey}
        rows={dto.starts}
        label={t("backtest.multi.stripLabel", { n: s.ran, worst: pct(s.worstNetPct), median: pct(s.medianNetPct), best: pct(s.bestNetPct) })}
      />
      <DataTable label={t("backtest.multi.tableLabel")} columns={columns} rows={dto.starts} rowKey={(r) => String(r.startMs)} bare compact />
    </Panel>
  );
}

type Metric = { id: string; label: string; tuning: string; held: string; tone?: (p: PeriodResult) => "up" | "down" | undefined };

/** The tuning and held-aside parts of a run side by side, and the ledger count. */
export function HoldoutPanel({ holdout }: { holdout: Holdout }) {
  const { t } = useTranslation();
  const locale = useLocale();
  const v = (p: PeriodResult, f: (p: PeriodResult) => string) => (p.totalPnlPct === null ? backtestErrorText(t, p.error ?? "historyEmpty") : f(p));
  const pct = (x: number | null) => (x !== null ? formatSignedPercent(x, locale) : NO_VALUE);
  const both = (f: (p: PeriodResult) => string) => ({ tuning: v(holdout.tuning, f), held: v(holdout.held, f) });
  const rows: (Metric & { tone?: (p: PeriodResult) => "up" | "down" | undefined })[] = [
    { id: "dates", label: t("backtest.window"), ...both((p) => `${day(p.startMs, locale)} – ${day(p.endMs - 1, locale)}`) },
    { id: "net", label: t("backtest.kpi.net"), ...both((p) => pct(p.totalPnlPct)), tone: (p) => pnlToneAttr(p.totalPnlPct) },
    { id: "dd", label: t("backtest.col.maxDd"), ...both((p) => pct(p.maxDrawdownPct)) },
    {
      id: "closed",
      label: t("backtest.kpi.closed"),
      ...both((p) => t("backtest.holdout.closedValue", { n: p.closedCycles, wins: p.wins, losses: p.losses })),
    },
    { id: "liq", label: t("backtest.kpi.liquidations"), ...both((p) => String(p.liquidations)), tone: (p) => (p.liquidations > 0 ? "down" : undefined) },
  ];
  const columns: DataColumn<(typeof rows)[number]>[] = [
    { id: "label", header: "", keep: true, cell: (r) => r.label },
    { id: "tuning", header: t("backtest.holdout.tuning"), numeric: true, keep: true, cell: (r) => r.tuning, tone: (r) => r.tone?.(holdout.tuning) },
    { id: "held", header: t("backtest.holdout.held"), numeric: true, keep: true, cell: (r) => r.held, tone: (r) => r.tone?.(holdout.held) },
  ];
  const tried = triedText(t, holdout.triedSettings);
  return (
    <Panel title={t("backtest.holdout.title")} aside={tried ? <span className="ae-muted">{tried}</span> : null}>
      <p className="ae-field__hint">{t("backtest.holdout.note", { pct: formatNumber(holdout.pct, locale, { maximumFractionDigits: 0 }) })}</p>
      <DataTable label={t("backtest.holdout.title")} columns={columns} rows={rows} rowKey={(r) => r.id} bare compact />
    </Panel>
  );
}
