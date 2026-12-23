import { useEffect, useState } from "react";
import { KpiGrid } from "@/components/ui/KpiGrid/KpiGrid";
import { KpiTile } from "@/components/ui/KpiTile/KpiTile";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { Link, navigate, useRoute } from "@/app/router/router";
import { withQuery } from "@/app/router/routes";
import { Button } from "@/components/ui/Button/Button";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";
import { FilterGroup } from "@/components/ui/FilterPanel/FilterPanel";
import { PageShell } from "@/components/ui/PageShell/PageShell";
import { FactList, Panel, type Fact } from "@/components/ui/Panel/Panel";
import { localeForLanguage } from "@/i18n";
import { formatNumber, formatPercent, formatSignedPercent, NO_VALUE, pnlToneAttr } from "@/lib/format";
import { liveRankable, presetsLive, type LiveTemplate, type PresetsLive } from "@/lib/ipc/strategy/presetsLive";
import type { Preset, StrategyKind } from "@/lib/ipc/strategy/strategy";
import { presetName, sideText, universeText } from "@/lib/strategyText";
import { EvidenceBadge, monthName, PreviousStopTag, presetEvidence, presetNote, presetOffered, provenFirst, provenPreset, reasonLines, ReplacedPresetNote, shortDate, testSplit, usePresets, useTemplateLauncher, VerdictChip, verdictBucket, worstBotDd } from "./presetUi";
import { MarketFitNote, MarketFitRow, MarketFitTableNote } from "@/components/Desk/MarketTrend";
import { InfoTip } from "@/components/ui/InfoTip/InfoTip";
import { MetaLine } from "@/components/ui/MetaLine/MetaLine";
import { droppedOrdersText, stopPlanText } from "@/pages/Bots/strategy/stopPlanLine";
import "./Presets.css";

const KINDS: StrategyKind[] = ["dca", "grid"];

/** The server's ghost track (null while loading or when unavailable). */
function usePresetsLive() {
  const [live, setLive] = useState<PresetsLive | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let alive = true;
    presetsLive()
      .then((v) => alive && setLive(v))
      .catch(() => alive && setFailed(true));
    return () => {
      alive = false;
    };
  }, []);
  return { live, failed };
}

function liveOf(live: PresetsLive | null, id: string): LiveTemplate | null {
  return live?.templates.find((x) => x.id === id) ?? null;
}

/** "8 Oct" (UTC day), or with the local time for an update stamp. */
function liveDate(iso: string, locale: string, time = false): string {
  return new Date(iso).toLocaleString(locale, time ? { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" } : { day: "numeric", month: "short", timeZone: "UTC" });
}

/** Ghost track status line: start, day count against the 30-day rule, last update. */
function LiveLine({ live, failed }: { live: PresetsLive | null; failed: boolean }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  if (failed) return <p className="ae-subtle">{t("strategy.preset.live.unavailable")}</p>;
  if (!live) return null;
  const date = (iso: string, time = false) => liveDate(iso, locale, time);
  return (
    <p className="ae-subtle">
      {t(liveRankable(live) ? "strategy.preset.live.lineReady" : "strategy.preset.live.line", {
        since: date(live.t0),
        days: Math.floor(live.days),
        min: live.minDaysForRanking,
        updated: date(live.updatedAt, true),
      })}
    </p>
  );
}

/** One template's ghost track on its own page: always the numbers, with the 30-day note while early. */
function LivePanel({ live, failed, id }: { live: PresetsLive | null; failed: boolean; id: string }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const l = liveOf(live, id);
  return (
    <Panel title={t("strategy.preset.live.title")}>
      {failed ? (
        <p className="ae-subtle">{t("strategy.preset.live.unavailable")}</p>
      ) : !live ? (
        <p className="ae-subtle">{t("workspace.loading")}</p>
      ) : !l ? (
        <p className="ae-subtle">{t("strategy.preset.live.notTracked")}</p>
      ) : (
        <>
          {!liveRankable(live) ? (
            <p className="ae-banner" data-tone="info">
              {t("strategy.preset.live.early", { days: Math.floor(live.days), min: live.minDaysForRanking })}
            </p>
          ) : null}
          <FactList
            rows={[
              // A total since the start, not a per-month figure like the test mean.
              { label: t("strategy.preset.live.return", { since: liveDate(live.t0, locale) }), value: formatSignedPercent(l.returnPct, locale), tone: l.returnPct >= 0 ? "up" : "down" },
              { label: t("strategy.preset.worstBotDd"), value: l.worstDdPct === null ? NO_VALUE : formatSignedPercent(l.worstDdPct, locale, 1) },
              { label: t("strategy.preset.live.medianDd"), value: l.medianDdPct === null ? NO_VALUE : formatSignedPercent(l.medianDdPct, locale, 1) },
              { label: t("strategy.preset.live.bots"), value: l.bots },
              { label: t("strategy.preset.live.cycles"), value: `${l.cycles} · ${t("strategy.preset.live.open", { count: l.openCycles })}` },
            ]}
          />
          <LiveLine live={live} failed={false} />
          <p className="ae-subtle">{t("strategy.preset.live.method")}</p>
        </>
      )}
    </Panel>
  );
}

/**
 * The recommendation above the list: the recommended proven template
 * (Classic), on its own majors universe, with its TEST numbers and, when the
 * data has it, what the same settings did on a wider pair list. `also` are the
 * other proven templates in the list, named with their own TEST numbers.
 */
function ProvenPick({ p, also, onUse }: { p: Preset; also: Preset[]; onUse: () => void }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const s = testSplit(p);
  const dd = worstBotDd(p);
  const w = p.wideUniverse;
  return (
    <div className="ae-banner ae-preset__pick" data-tone="info" role="note">
      <div>
        <p>
          <strong>{t("strategy.preset.evidence.pickTitle", { name: presetName(t, p), universe: universeText(t, p.universe) })}</strong>{" "}
          {s && dd !== null
            ? t("strategy.preset.evidence.pickBody", {
                mean: formatSignedPercent(s.meanPerBotMonthPct, locale),
                dd: formatSignedPercent(dd, locale, 1),
              })
            : null}
          {s && dd !== null ? <PreviousStopTag p={p} /> : null}{" "}
          {w ? t("strategy.preset.evidence.pickWide", { n: w.topN, dd: formatSignedPercent(w.worstBotDrawdownPct, locale, 1) }) : null}{" "}
          {also.length > 0
            ? t("strategy.preset.evidence.pickAlso", {
                names: also
                  .map((o) => {
                    const os = testSplit(o);
                    return os
                      ? t("strategy.preset.evidence.pickAlsoItem", { name: presetName(t, o), mean: formatSignedPercent(os.meanPerBotMonthPct, locale) })
                      : presetName(t, o);
                  })
                  .join("; "),
              })
            : t("strategy.preset.evidence.pickOthers")}
          {p.historyStopRule !== "previous" ? <PreviousStopTag p={also.find((o) => o.historyStopRule === "previous")} /> : null}
        </p>
        <MarketFitNote compact side={p.config.side} templateId={p.id} />
      </div>
      <Button size="sm" onClick={onUse}>
        {t("strategy.preset.evidence.pickUse", { name: presetName(t, p) })}
      </Button>
    </div>
  );
}

/** Settings of a preset in one line of labels and numbers. */
function configFacts(t: TFunction, p: Preset, locale: string): Fact[] {
  const c = p.config;
  const n = (v: number) => formatNumber(v, locale, { maximumFractionDigits: 2 });
  const rows: Fact[] = [
    { label: t("table.type"), value: t(`botsList.type.${c.params.kind}`) },
    { label: t("table.market"), value: t(`filters.market.${c.market}`) },
    { label: t("table.side"), value: sideText(t, c.side) },
    { label: t("table.leverage"), value: `${c.leverage}x` },
    { label: t("strategy.preview.minBudget"), value: p.minBudget !== null ? `${formatNumber(p.minBudget, locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} USDT` : NO_VALUE },
  ];
  if (c.params.kind === "dca") {
    const d = c.params;
    rows.push(
      {
        label: t("strategy.field.sizing"),
        value: d.baseWeight !== null ? `${t("strategy.sizing.weights")} ${n(d.baseWeight)} / ${n(d.safetyWeight ?? 1)}` : t("strategy.sizing.fixed"),
      },
      { label: t("strategy.field.maxSo"), value: d.maxSo },
      { label: t("strategy.field.soStep"), value: `${n(d.soStepPct)}%` },
      { label: t("strategy.field.stepScale"), value: n(d.stepScale) },
      { label: t("strategy.field.volumeScale"), value: n(d.volumeScale) },
      { label: t("strategy.field.tp"), value: `${n(d.tpPct)}%` },
      p.stopPlan
        ? { label: t("strategy.stopRule.label"), value: stopPlanText(t, p.stopPlan, c.side === "short", locale) }
        : { label: t("strategy.field.sl"), value: d.slPct !== null ? `${n(d.slPct)}%` : t("strategy.preset.none"), tone: d.slPct === null ? "warn" : undefined },
    );
  } else {
    const g = c.params;
    rows.push(
      { label: t("strategy.field.nGrids"), value: g.nGrids },
      { label: t("strategy.field.spacing"), value: t(`strategy.spacing.${g.spacing}`) },
      p.stopPlan
        ? { label: t("strategy.stopRule.label"), value: stopPlanText(t, p.stopPlan, c.side === "short", locale) }
        : { label: t("strategy.field.stopOutPct"), value: g.stopOutPct !== null ? `${n(g.stopOutPct)}%` : t("strategy.preset.none") },
    );
  }
  const dropped = p.stopPlan ? droppedOrdersText(t, p.stopPlan, c.params.kind, c.side === "short", locale) : null;
  if (dropped) rows.push({ label: t("strategy.stopRule.orders"), value: dropped });
  rows.push(
    { label: t("strategy.field.ddStop"), value: c.maxDrawdownPct !== null ? `${n(c.maxDrawdownPct)}%` : t("strategy.preset.none"), tone: c.maxDrawdownPct === null ? "warn" : undefined },
    { label: t("strategy.field.btcGate"), value: t(c.pauseOnBtcBreak ? "strategy.preset.on" : "strategy.preset.off") },
    { label: t("strategy.risk.breaker"), value: t(c.portfolioBreaker ? "strategy.preset.on" : "strategy.preset.off") },
  );
  return rows;
}

/**
 * #/presets. Only presets the engine ships (strategy_presets: verdict
 * PRESET-READY), each with its historical-simulation numbers as served.
 * A simulation is labelled as one, never as a track record.
 */
export function PresetsPage() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const route = useRoute();
  const { presets, error } = usePresets();
  const type = route.query.get("type");
  const filter = type === "dca" || type === "grid" ? type : null;
  const rows = presets ? provenFirst(presets.filter((p) => !filter || p.config.params.kind === filter)) : null;
  const proven = rows ? provenPreset(rows) : null;
  const { launch, customize, dialog, busyId } = useTemplateLauncher();
  const { live, failed: liveFailed } = usePresetsLive();
  const count = (b: ReturnType<typeof verdictBucket>) => rows?.filter((p) => verdictBucket(p) === b).length ?? 0;

  const left = (
    <FilterGroup
      label={t("filters.type")}
      single
      options={KINDS.map((k) => ({ value: k, label: t(`botsList.type.${k}`), count: presets?.filter((p) => p.config.params.kind === k).length ?? 0 }))}
      selected={filter ? [filter] : []}
      onChange={(v) => navigate(withQuery("/presets", { type: v[0] ?? null }), { replace: true })}
    />
  );

  const columns: DataColumn<Preset>[] = [
    {
      id: "name",
      header: t("table.name"),
      width: "28%",
      // Name, evidence badge and situation wrap: the badge must not push the
      // verdict under the pinned actions.
      wrap: true,
      cell: (p) => (
        <>
          <Link to={`/presets/${p.id}`} className="ae-link">
            {presetName(t, p)}
          </Link>{" "}
          <EvidenceBadge p={p} bare besideVerdict />
          <span className="ae-preset__situation">
            {t(`strategy.preset.situation.${p.situation}`, { defaultValue: p.situation })}
            {p.minBudget !== null ? ` · ${t("strategy.preset.minBudgetShort", { amount: formatNumber(Math.ceil(p.minBudget), locale, { maximumFractionDigits: 0 }) })}` : null}
          </span>
          {presetNote(t, p) ? <span className="ae-preset__situation">{presetNote(t, p)}</span> : null}
        </>
      ),
    },
    { id: "type", header: t("table.type"), priority: 3, cell: (p) => t(`botsList.type.${p.config.params.kind}`) },
    { id: "market", header: t("table.market"), priority: 3, cell: (p) => t(`filters.market.${p.config.market}`) },
    { id: "side", header: t("table.side"), priority: 2, cell: (p) => `${sideText(t, p.config.side)} · ${p.config.leverage}x` },
    {
      id: "testMean",
      header: t("strategy.preset.col.testMean"),
      keep: true,
      headerTip: t("strategy.preset.testMean"),
      detailLabel: t("strategy.preset.testMean"),
      numeric: true,
      cell: (p) => {
        const s = testSplit(p);
        return s ? (
          <span className="ae-twoline">
            <span>{formatSignedPercent(s.meanPerBotMonthPct, locale)}</span>
            <PreviousStopTag p={p} short />
          </span>
        ) : (
          NO_VALUE
        );
      },
      tone: (p) => pnlToneAttr(testSplit(p)?.meanPerBotMonthPct),
    },
    {
      id: "ci95",
      header: t("strategy.preset.ci95"),
      numeric: true,
      priority: 3,
      cell: (p) => {
        const s = testSplit(p);
        return s ? `${formatNumber(s.ci95LowPct, locale, { maximumFractionDigits: 2 })} – ${formatPercent(s.ci95HighPct, locale)}` : NO_VALUE;
      },
    },
    {
      id: "worstDd",
      header: t("strategy.col.drawdownShort"),
      headerTip: t("strategy.preset.worstBotDd"),
      detailLabel: t("strategy.preset.worstBotDd"),
      numeric: true,
      // What a beginner checks before starting: never folded away.
      keep: true,
      cell: (p) => {
        const dd = worstBotDd(p);
        return dd === null ? NO_VALUE : formatSignedPercent(dd, locale, 1);
      },
    },
    {
      // A total since the ghost start, not per month: the header says since when.
      id: "live",
      header: live ? t("strategy.preset.live.col", { since: liveDate(live.t0, locale) }) : t("strategy.preset.live.title"),
      headerTip: t("strategy.preset.live.tip"),
      detailLabel: live ? t("strategy.preset.live.col", { since: liveDate(live.t0, locale) }) : t("strategy.preset.live.title"),
      numeric: true,
      cell: (p) => {
        const l = liveOf(live, p.id);
        if (!live || !l) return NO_VALUE;
        if (!liveRankable(live)) {
          return <span className="ae-subtle">{t("strategy.preset.live.collectingShort", { days: Math.floor(live.days), min: live.minDaysForRanking })}</span>;
        }
        return formatSignedPercent(l.returnPct, locale);
      },
      tone: (p) => (live && liveRankable(live) ? pnlToneAttr(liveOf(live, p.id)?.returnPct) : undefined),
    },
    {
      id: "verdict",
      header: t("strategy.preset.verdict"),
      // The verdict is the column a beginner needs most: never folded away.
      keep: true,
      cell: (p) => <VerdictChip p={p} />,
    },
    {
      id: "reason",
      header: t("strategy.preset.reasonCol"),
      detailOnly: true,
      wrap: true,
      cell: (p) =>
        p.failReasons.length
          ? reasonLines(t, p)
          : p.verdict === "underReview"
            ? t("strategy.preset.monthEnd.notInFirstTest")
            : p.history.recheck
            ? t("strategy.preset.checksToWindow", { date: shortDate(p.history.recheck.testWindowEnd, locale) })
            : t("strategy.preset.allChecksPassed"),
    },
  ];

  return (
    <PageShell title={t("nav.presets")} crumbs={[{ label: t("nav.groups.research") }]} left={left}>
      <p>
        <Link to="/guide?s=which-bot" className="ae-link">
          {t("guide.presetsLink")}
        </Link>
      </p>
      <MetaLine
        items={[{ text: t("backtest.label.historical") }]}
        aside={
          <InfoTip
            label={t("backtest.label.historical")}
            content={
              <>
                {t("strategy.preset.simulationLabel")}
                <br />
                {t("strategy.preset.testMeanNote")}
              </>
            }
          />
        }
      />
      {dialog}
      {proven ? <ProvenPick p={proven} also={(rows ?? []).filter((r) => r.id !== proven.id && presetEvidence(r) === "proven")} onUse={() => launch(proven)} /> : rows && rows.length > 0 ? <p className="ae-subtle">{t("strategy.preset.evidence.noneOfType")}</p> : null}
      {rows && rows.length > 0 ? (
        <KpiGrid minTile={150} label={t("strategy.preset.summary.label")}>
          <KpiTile label={t("strategy.preset.summary.passed")} value={count("passed")} tone={count("passed") > 0 ? "up" : undefined} note={t("strategy.preset.summary.passedNote")} />
          <KpiTile label={t("strategy.preset.summary.review")} value={count("review")} />
          <KpiTile label={t("strategy.preset.summary.failed")} value={count("failed")} tone={count("failed") > 0 ? "down" : undefined} note={t("strategy.preset.summary.failedNote")} />
          <KpiTile
            label={t("strategy.preset.live.title")}
            value={live ? (liveRankable(live) ? t("strategy.preset.summary.ghostDays", { days: Math.floor(live.days) }) : t("strategy.preset.summary.ghostDay", { days: Math.floor(live.days), min: live.minDaysForRanking })) : NO_VALUE}
            note={
              liveFailed
                ? t("strategy.preset.summary.ghostOff")
                : live
                  ? t("strategy.preset.summary.ghostNote", { since: liveDate(live.t0, locale), updated: liveDate(live.updatedAt, locale, true) })
                  : undefined
            }
          />
        </KpiGrid>
      ) : (
        <LiveLine live={live} failed={liveFailed} />
      )}
      {rows?.some((p) => p.historyStopRule === "previous") ? (
        <p className="ae-banner" data-tone="warn" data-testid="history-previous-stop">
          {t("strategy.stopRule.historyPrevious")}
        </p>
      ) : null}
      {error ? (
        <EmptyState tone="error" title={error} />
      ) : (
        <>
        <MarketFitTableNote />
        <DataTable
          label={t("nav.presets")}
          columns={columns}
          rows={rows ?? []}
          rowKey={(p) => p.id}
          loading={rows === null}
          rowNote={(p) => <MarketFitRow side={p.config.side} templateId={p.id} />}
          empty={<EmptyState title={filter ? t(`strategy.preset.noneOf.${filter}`) : t("strategy.preset.empty")} />}
          actions={(p) => (
            <>
              <Button variant="secondary" size="xs" disabled={busyId !== null} aria-busy={busyId === p.id || undefined} title={t("strategy.preset.useTip")} onClick={() => launch(p)}>
                {t("strategy.preset.use")}
              </Button>
              <Button variant="ghost" size="xs" onClick={() => customize(p)}>
                {t("strategy.preset.quick.customize")}
              </Button>
            </>
          )}
        />
        </>
      )}
    </PageShell>
  );
}

/** #/presets/:presetId — one preset, every number of its simulation. */
export function PresetDetailPage({ presetId }: { presetId: string }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  // A replaced template keeps its page: bots made from it still link here.
  const { all: presets, error } = usePresets();
  const { live, failed: liveFailed } = usePresetsLive();
  const crumbs = [
    { label: t("nav.groups.research") },
    { label: t("nav.presets"), to: "/presets" },
  ];
  const p = presets?.find((x) => x.id === presetId) ?? null;
  const { launch, customize, dialog, busyId } = useTemplateLauncher();

  if (error || (presets && !p)) {
    return (
      <PageShell title={t("page.presetDetail")} crumbs={crumbs} single>
        <EmptyState
          tone={error ? "error" : "default"}
          title={error ?? t("strategy.form.presetUnknown", { id: presetId })}
          actions={
            <Button variant="secondary" size="sm" onClick={() => navigate("/presets")}>
              {t("nav.presets")}
            </Button>
          }
        />
      </PageShell>
    );
  }
  if (!p) {
    return (
      <PageShell title={t("page.presetDetail")} crumbs={crumbs} single>
        <p className="ae-subtle">{t("workspace.loading")}</p>
      </PageShell>
    );
  }

  const h = p.history;
  const pctN = (v: number, d = 2) => `${formatNumber(v, locale, { maximumFractionDigits: d })}%`;

  const opt = (v: number | null, f: (n: number) => string) => (v === null ? NO_VALUE : f(v));
  const hasPerDay = h.splits.some((s) => s.oneBotReturnPerDayPct !== null);
  const me = h.monthEnd;
  const note = presetNote(t, p);
  const refPreset = me ? presets?.find((x) => x.id === me.referenceId) : undefined;

  return (
    <PageShell
      title={presetName(t, p)}
      crumbs={crumbs}
      secondary={
        <>
          <Button variant="secondary" size="sm" onClick={() => navigate(`/backtest?preset=${p.id}`)}>
            {t("backtest.backtestThis")}
          </Button>
          {presetOffered(p) ? (
            <Button variant="secondary" size="sm" onClick={() => customize(p)}>
              {t("strategy.preset.quick.customize")}
            </Button>
          ) : null}
        </>
      }
      primary={
        presetOffered(p) ? (
          <Button size="sm" disabled={busyId !== null} title={t("strategy.preset.useTip")} onClick={() => launch(p)}>
            {t("strategy.preset.use")}
          </Button>
        ) : null
      }
      left={
        <Panel title={t("strategy.preset.settings")}>
          <FactList rows={configFacts(t, p, locale)} />
        </Panel>
      }
      right={
        <>
          <Panel title={t("strategy.preset.universeTitle")}>
            <FactList
              rows={[
                { label: t("strategy.preset.rule"), value: universeText(t, p.universe) },
                { label: t("strategy.preset.reselect"), value: t(`strategy.preset.reselectEvery.${p.universe.reselect}`, { defaultValue: p.universe.reselect }) },
                { label: t("strategy.preset.excluded"), value: p.universe.exclude.join(", ") },
                { label: t("strategy.preset.capitalModel"), value: t(`strategy.preset.capital.${p.capitalModel}`, { defaultValue: p.capitalModel }) },
              ]}
            />
          </Panel>
          <Panel title={t("strategy.preset.method")}>
            <FactList
              rows={[
                { label: t("strategy.preset.simulator"), value: `${h.simulator} · ${h.barInterval}` },
                { label: t("strategy.preview.makerFee"), value: pctN(h.makerFeePct, 3) },
                { label: t("strategy.preview.takerFee"), value: pctN(h.takerFeePct, 3) },
                { label: t("strategy.preview.slippage"), value: pctN(h.slippagePct, 3) },
                { label: t("strategy.preset.fillRule"), value: t(`strategy.preset.fillRules.${h.fillRule}`, { defaultValue: h.fillRule }) },
              ]}
            />
          </Panel>
        </>
      }
    >
      {dialog}
      <MetaLine
        items={[{ text: t("backtest.label.historical") }]}
        aside={
          <InfoTip
            label={t("backtest.label.historical")}
            content={
              <>
                {t("strategy.preset.simulationLabel")}
                <br />
                {t("strategy.preset.testMeanNote")}
              </>
            }
          />
        }
      />
      <p className="ae-preset__situation-line">
        <EvidenceBadge p={p} /> {t(`strategy.preset.situation.${p.situation}`, { defaultValue: p.situation })}
      </p>
      {note ? <p className="ae-banner" data-tone="warn">{note}</p> : null}
      <ReplacedPresetNote p={p} all={presets} />
      <MarketFitNote side={p.config.side} templateId={p.id} />
      {p.historyStopRule === "previous" ? (
        <p className="ae-banner" data-tone="warn" data-testid="history-previous-stop">
          {t("strategy.stopRule.historyPrevious")}
        </p>
      ) : null}
      <LivePanel live={live} failed={liveFailed} id={p.id} />
      {p.verdict === "failed" ? (
        <div className="ae-banner" data-tone="danger" role="note">
          <strong>{t("strategy.preset.failedBanner")}</strong>
          {reasonLines(t, p)}
        </div>
      ) : me ? (
        <p className="ae-banner" data-tone="warn">
          {t("strategy.preset.monthEnd.banner", { from: monthName(me.firstMonth, locale), to: monthName(me.lastMonth, locale), months: me.months })}
        </p>
      ) : (
        <p className="ae-banner" data-tone={h.recheck ? "warn" : "info"}>
          {h.recheck ? t("strategy.preset.recheckBanner", { windowEnd: shortDate(h.recheck.testWindowEnd, locale) }) : t("strategy.preset.passedBanner")}
        </p>
      )}
      {me ? (
        <Panel title={t("strategy.preset.monthEnd.title", { months: me.months })} aside={<PreviousStopTag p={p} />}>
          <FactList
            rows={[
              { label: t("strategy.preset.monthEnd.period"), value: `${monthName(me.firstMonth, locale)} – ${monthName(me.lastMonth, locale)}` },
              { label: t("strategy.preset.meanPerBotMonth"), value: formatSignedPercent(me.meanPerBotMonthPct, locale), tone: me.meanPerBotMonthPct >= 0 ? "up" : "down" },
              { label: t("strategy.preset.monthsPositive"), value: `${me.monthsPositive}/${me.months}` },
              {
                label: t("strategy.preset.monthEnd.worstMonth"),
                value: `${formatSignedPercent(me.worstMonthPct, locale)} (${monthName(me.worstMonth, locale)})`,
                tone: me.worstMonthPct < 0 ? "down" : undefined,
              },
              { label: t("strategy.preset.worstBotDd"), value: formatSignedPercent(me.worstBotDrawdownPct, locale, 1), tone: "down" },
              { label: t("strategy.preset.monthEnd.liquidated"), value: me.liquidatedBots, tone: me.liquidatedBots > 0 ? "down" : undefined },
              { label: t("strategy.preset.monthEnd.liquidatedLeftOpen"), value: me.liquidatedBotsIfLeftOpen, tone: me.liquidatedBotsIfLeftOpen > 0 ? "down" : undefined },
              { label: t("strategy.preset.monthEnd.botMonths"), value: me.botMonths },
              {
                label: t("strategy.preset.monthEnd.reference", { name: refPreset ? presetName(t, refPreset) : me.referenceId }),
                value: t("strategy.preset.monthEnd.referenceValue", {
                  mean: formatSignedPercent(me.referenceMeanPct, locale),
                  ahead: me.monthsAheadOfReference,
                  months: me.months,
                }),
              },
            ]}
          />
        </Panel>
      ) : null}
      {h.splits.length > 0 ? (
      <Panel title={t("strategy.preset.splits")} aside={<PreviousStopTag p={p} />}>
        <DataTable
          label={t("strategy.preset.splits")}
          bare
          rows={h.splits}
          rowKey={(s) => s.split}
          columns={[
            { id: "split", header: t("strategy.preset.split"), keep: true, cell: (s) => t(`strategy.preset.splitName.${s.split}`) },
            {
              id: "mean",
              header: t("strategy.preset.meanPerBotMonth"),
              numeric: true,
              cell: (s) => formatSignedPercent(s.meanPerBotMonthPct, locale),
              tone: (s) => (s.meanPerBotMonthPct > 0 ? "up" : "down"),
            },
            {
              id: "ci",
              header: t("strategy.preset.ci95"),
              numeric: true,
              priority: 2,
              cell: (s) => `${formatNumber(s.ci95LowPct, locale, { maximumFractionDigits: 2 })} – ${pctN(s.ci95HighPct)}`,
            },
            {
              id: "months",
              header: t("strategy.preset.monthsPositive"),
              numeric: true,
              // Under review: the test count stops at the test window's end, and
              // the partial month after it was negative. Never a bare "8/8".
              cell: (s) =>
                s.split === "test" && h.recheck
                  ? t("strategy.preset.monthsPositiveRecheck", {
                      n: s.monthsPositive,
                      of: s.months,
                      end: shortDate(h.recheck.testWindowEnd, locale),
                      month: monthName(h.recheck.partialMonth, locale),
                      days: formatNumber(h.recheck.partialMonthDays, locale, { maximumFractionDigits: 1 }),
                      value: formatSignedPercent(h.recheck.partialMonthMeanPct, locale),
                    })
                  : `${s.monthsPositive}/${s.months}`,
              tone: (s) => (s.split === "test" && h.recheck && h.recheck.partialMonthMeanPct < 0 ? "down" : undefined),
            },
            ...(hasPerDay
              ? [
                  {
                    id: "perDay",
                    header: t("strategy.preset.oneBotPerDay"),
                    numeric: true,
                    priority: 3 as const,
                    cell: (s: (typeof h.splits)[number]) => opt(s.oneBotReturnPerDayPct, (v) => formatSignedPercent(v, locale, 3)),
                  },
                ]
              : []),
          ]}
        />
      </Panel>
      ) : null}
      {h.splits.length > 0 ? (
      <Panel title={t("strategy.preset.testFacts")}>
        <FactList
          rows={[
            { label: t("strategy.preset.testBots"), value: h.testBots ?? NO_VALUE },
            { label: t("strategy.preset.shareBotsPositive"), value: opt(h.testShareBotsPositive, (v) => pctN(v * 100, 1)) },
            { label: t("strategy.preset.worstBotDd"), value: opt(h.testWorstBotDrawdownPct, (v) => formatSignedPercent(v, locale, 1)), tone: "down" },
            ...(h.testMeanAtTaker010Pct !== null
              ? [{ label: t("strategy.preset.meanAtTaker010"), value: formatSignedPercent(h.testMeanAtTaker010Pct, locale) }]
              : []),
            { label: t("strategy.preset.signTest"), value: t("strategy.preset.signTestValue", { p: h.testSignTestP, bar: h.bonferroniBar }) },
            ...(h.oneBotWorstDrawdownPct !== null
              ? [{ label: t("strategy.preset.oneBotWorstDd"), value: formatSignedPercent(h.oneBotWorstDrawdownPct, locale, 1), tone: "down" as const }]
              : []),
            ...(h.oneBotMedianDrawdownPct !== null
              ? [{ label: t("strategy.preset.oneBotMedianDd"), value: formatSignedPercent(h.oneBotMedianDrawdownPct, locale, 1) }]
              : []),
            { label: t("strategy.preset.maxDealDays"), value: h.maxDealDays ?? NO_VALUE, tone: (h.maxDealDays ?? 0) > 30 ? "warn" : undefined },
            { label: t("strategy.preset.openAtEnd"), value: h.openDealsAtDataEnd ?? NO_VALUE },
            { label: t("strategy.preset.liquidations"), value: h.liquidations, tone: h.liquidations > 0 ? "down" : undefined },
            { label: t("strategy.preset.stoppedDeals"), value: h.stoppedDeals },
          ]}
        />
      </Panel>
      ) : null}
      <p className="ae-subtle">{t("strategy.preset.parityNote")}</p>
    </PageShell>
  );
}
