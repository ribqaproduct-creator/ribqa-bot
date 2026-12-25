import { useCallback, useEffect, useRef, useState } from "react";
import { dealDuration, useStrategyTails } from "./tail";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { navigate, useQueryParam } from "@/app/router/router";
import { Button } from "@/components/ui/Button/Button";
import { Chip } from "@/components/ui/Chip/Chip";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";
import { KpiGrid } from "@/components/ui/KpiGrid/KpiGrid";
import { KpiTile } from "@/components/ui/KpiTile/KpiTile";
import { StatusChip } from "@/components/ui/StatusChip/StatusChip";
import { PageShell } from "@/components/ui/PageShell/PageShell";
import { FactList, Panel, type Fact } from "@/components/ui/Panel/Panel";
import { Tabs } from "@/components/ui/Tabs/Tabs";
import { localeForLanguage } from "@/i18n";
import { formatNumber, formatPnl, formatPrice, formatSignedPercent, formatTableTime, formatUsdt, NO_VALUE, pnlToneAttr } from "@/lib/format";
import { errorMessage, rawError } from "@/lib/ipc/bridge";
import {
  isActive,
  strategyCycles,
  strategyBudgetFloor,
  strategyDetail,
  strategyEquity,
  strategyFills,
  strategyOrders,
  strategyPresets,
  strategyStats,
  strategyUpdate,
  openCycleNet,
  type CycleRow,
  type EquityRow,
  type FillRow,
  type OrderRole,
  type OrderRow,
  type Preset,
  type StrategyNote,
  type StrategyBotView,
  type StrategyConfig,
  type StrategyDetail,
  type StrategyStats,
} from "@/lib/ipc/strategy/strategy";
import { cycleNetQuote, runStateText, presetIdName, sideText, strategyErrorText, strategyNoteText, waitingText } from "@/lib/strategyText";
import { closedCycleMeta, cycleResultText, isLiveCycle, lastClosedFor, realResultFor, resultTone } from "@/lib/cycleResult";
import { withTag } from "@/pages/Bots/botMoney";
import { totalPnlPct } from "./StrategyBotsTable";
import { useArrivals } from "@/lib/motionHooks";
import { EquityChart } from "./EquityChart";
import { StrategyForm, type FormPreview } from "./StrategyForm";
import { StrategyPreviewPanel } from "./StrategyPreviewPanel";
import { CrashReplayPanel } from "./CrashReplay";
import { StrategyLivePanel } from "./StrategyLivePanel";
import { StrategyLiveReport } from "./StrategyLiveReport";
import { StrategyRiskPanel } from "./StrategyRiskPanel";
import { StrategyControls, needsArming, strategyControlState, useStrategyControls } from "./StrategyControls";
import { BotFitNote } from "@/components/Desk/MarketTrend";
import { ControlMessageLine } from "@/components/BotControls/BotControls";
import { useControlBusy } from "@/lib/botControl";
import { StopPauseBanner } from "./StopPauseBanner";
import { NoStopNotice } from "./NoStopNotice";
import { useStrategyLive } from "./useStrategyLive";
import { freeBudget, paperBelowLiveLine, type FloorState } from "./budgetFloor";
import { DealAgeNote } from "./DealAgeNote";
import { useLiveSummary } from "./useLiveSummary";
import "../bots.css";

const TABS = ["overview", "cycles", "orders", "fills", "real", "settings", "log"] as const;
type Tab = (typeof TABS)[number];

export function roleText(t: TFunction, r: OrderRole): string {
  return "index" in r ? t(`strategy.role.${r.role}`, { n: r.index }) : t(`strategy.role.${r.role}`);
}

/** #/bots/sb_… — one DCA or Grid bot (paper). */
export function StrategyBotDetail({ view }: { view: StrategyBotView }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { strategy } = useDeskContext();
  const { liveIds, viewFor } = useStrategyLive();
  const hasReal = liveIds.has(view.id) || (viewFor(view.id)?.fills ?? 0) > 0;
  const [tabParam, setTab] = useQueryParam("tab");
  const [errParam, setErr] = useQueryParam("err");
  const tab: Tab = (TABS as readonly string[]).includes(tabParam ?? "") ? (tabParam as Tab) : "overview";
  const [detail, setDetail] = useState<StrategyDetail | null>(null);
  const [stats, setStats] = useState<StrategyStats | null>(null);
  const [equity, setEquity] = useState<EquityRow[] | null>(null);
  const [cycles, setCycles] = useState<CycleRow[] | null>(null);
  const [orders, setOrders] = useState<OrderRow[] | null>(null);
  const [fills, setFills] = useState<FillRow[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [summary, setSummary] = useState<FormPreview | null>(null);
  const [saved, setSaved] = useState(false);
  const [floor, setFloor] = useState<FloorState>({ status: "loading" });
  const isLive = liveIds.has(view.id);
  const tails = useStrategyTails(`${view.id}:${view.cyclesDone}:${view.openCycle ? 1 : 0}`);
  const tail = tails?.get(view.id) ?? null;
  // The templates, so an edit of a preset bot runs the parity check (the
  // link is dropped once a simulated setting changes).
  const [presets, setPresets] = useState<Preset[] | null>(null);
  useEffect(() => {
    let alive = true;
    strategyPresets()
      .then((p) => alive && setPresets(p))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);
  const controls = useStrategyControls();
  const controlBusy = useControlBusy(view.id);
  const id = view.id;
  const listPath = `/bots/${view.kind}`;
  // A cycle that closed or a fill that landed since the tab opened.
  const fillKey = (f: FillRow) => `${f.clientId}:${f.ts}:${f.seq}:${f.kind}:${f.qty}`;
  const freshCycles = useArrivals(cycles ? cycles.map((r) => String(r.seq)) : null);
  const freshFills = useArrivals(fills ? fills.map(fillKey) : null);
  const usdt = (v: number, signed = false) => (signed ? formatPnl(v, locale).text : formatUsdt(v, locale));
  const when = (ms: number | null) => (ms ? formatTableTime(ms, locale) : NO_VALUE);

  // The tile's cycle count when the stats last loaded (see statsBehind).
  const doneRef = useRef(view.cyclesDone);
  doneRef.current = view.cyclesDone;
  const [statsFor, setStatsFor] = useState(view.cyclesDone);
  const load = useCallback(async () => {
    try {
      const asked = doneRef.current;
      const [d, s] = await Promise.all([strategyDetail(id), strategyStats("bot", id)]);
      setDetail(d);
      setStats(s);
      setStatsFor(asked);
      if (tab === "overview") setEquity(await strategyEquity(id));
      else if (tab === "cycles") setCycles(await strategyCycles(id, 500));
      else if (tab === "orders") setOrders(await strategyOrders(id));
      else if (tab === "fills") setFills(await strategyFills(id, 500));
      setLoadError(null);
    } catch (e) {
      setLoadError(strategyErrorText(t, errorMessage(e, "storeReadFailed")));
    }
  }, [id, tab, t]);

  useEffect(() => {
    void load();
    const timer = window.setInterval(() => void load(), 10_000);
    return () => window.clearInterval(timer);
  }, [load]);

  // A cycle closed (the desk poll saw it first): read the stats now, so the
  // Cycles tile and the stats panel never disagree for up to 10 s (Mac
  // review 0.4.0 #9: "Cycles 1" next to "No closed cycles yet").
  const cyclesDone = view.cyclesDone;
  useEffect(() => {
    if (cyclesDone > 0) void load();
  }, [cyclesDone, load]);
  // The stats lag the tile until that read lands: say so, never "none yet".
  const statsBehind = statsFor < cyclesDone;

  // A Paper bot on a Binance futures pair: the symbol's real smallest order
  // (Rust strategy_budget_floor), so a bot that could not run live says so.
  // Keyed on the settings, not the object a 10 s reload replaces.
  const config = detail?.config ?? null;
  const configKey = config ? JSON.stringify(config) : "";
  useEffect(() => {
    if (!configKey || isLive) return;
    const cfg = JSON.parse(configKey) as StrategyConfig;
    if (cfg.exchangeId !== "binance" || cfg.market !== "futures") return;
    let alive = true;
    strategyBudgetFloor(cfg)
      .then((f) => alive && setFloor({ status: "ready", floor: f }))
      .catch(() => alive && setFloor({ status: "failed" }));
    return () => {
      alive = false;
    };
  }, [configKey, isLive]);
  // Real money is on: no form is mounted, so the Summary card reads for itself.
  const liveSummary = useLiveSummary(isLive && tab === "settings" ? configKey : "", view.id);
  const paperWarn = !isLive && config ? paperBelowLiveLine(t, floor, locale, config.symbol, config.budget) : null;

  const onSave = useCallback(
    async (cfg: StrategyConfig): Promise<string | null> => {
      try {
        await strategyUpdate(id, cfg);
        await strategy.refresh();
        setDetail(await strategyDetail(id));
        setSaved(true);
        return null;
      } catch (e) {
        return rawError(e, "botUnknown");
      }
    },
    [id, strategy],
  );

  const onDirty = useCallback((d: boolean) => {
    if (d) setSaved(false);
  }, []);

  const active = isActive(view);
  const total = totalPnlPct(view);
  const totalQuote = view.equity - view.budget;
  const c = view.openCycle;
  // One state, one wording: the State panel reads the same source as the controls.
  const panelState = strategyControlState(t, view, controls.viewFor(view.id));

  // Start, Pause, Stop and close, Delete: the control bar at the top of
  // the page (never folded into the header's More menu). The header keeps Clone.
  const secondary = (
    <Button variant="secondary" size="sm" onClick={() => navigate(`${listPath}/new?from=${id}`)}>
      {t("strategy.actions.clone")}
    </Button>
  );

  const facts: Fact[] = [
    { label: t("table.type"), value: t(`botsList.type.${view.kind}`) },
    { label: t("table.market"), value: t(`filters.market.${view.market}`) },
    { label: t("table.symbol"), value: view.symbol },
    { label: t("table.side"), value: sideText(t, view.side) },
    ...(view.market === "futures" ? [{ label: t("table.leverage"), value: `${view.leverage}x` }] : []),
    { label: t("strategy.field.budget"), value: usdt(view.budget) },
    { label: t("strategy.field.priceSource"), value: "Binance" },
    { label: t("strategy.detail.preset"), value: view.presetId ? presetIdName(t, view.presetId) : NO_VALUE },
    {
      label: t("strategy.risk.breaker"),
      value: detail ? t(detail.config.portfolioBreaker ? "strategy.preset.on" : "strategy.preset.off") : NO_VALUE,
    },
    { label: t("strategy.detail.created"), value: when(view.createdAt) },
    { label: t("strategy.detail.markPrice"), value: view.markPrice !== null ? formatPrice(view.markPrice, locale) : t("strategy.detail.noMark") },
    { label: t("strategy.detail.markTime"), value: when(view.markTs) },
  ];
  const ownNotes = strategy.notes.filter((n) => n.botId === id || n.botId === "").slice().reverse();

  // A bot with real fills: the cycle, order and fill rows are its simulation,
  // named as such, with each cycle's real result in its own column.
  const simHeader = (label: string) => (hasReal ? withTag(label, `(${t("strategy.col.simTag")})`) : label);
  const simNote = hasReal ? <p className="ae-subtle" data-testid="sim-note">{t("strategy.col.estimateTip")}</p> : null;
  const realNet = (r: CycleRow): number | null => {
    const live = viewFor(view.id);
    if (r.closedAt === null || !isLiveCycle(isLive, live, r.seq)) return null;
    const res = realResultFor(live, r.seq, r.closedAt, Date.now());
    return res.state === "known" ? res.cycle.netUsdt : null;
  };
  const cycleColumns: DataColumn<CycleRow>[] = [
    { id: "seq", header: "#", numeric: true, width: "1%", cell: (r) => r.seq },
    { id: "opened", header: t("strategy.detail.opened"), priority: 2, cell: (r) => when(r.openedAt) },
    { id: "closed", header: t("table.closedAt"), cell: (r) => (r.closedAt ? when(r.closedAt) : t("strategy.detail.open")) },
    {
      id: "exit",
      header: t("table.exitReason"),
      cell: (r) => (r.exitReason ? t(`strategy.exit.${r.exitReason}`, { defaultValue: r.exitReason }) : NO_VALUE),
    },
    { id: "anchor", header: t("strategy.detail.anchor"), numeric: true, priority: 3, cell: (r) => formatPrice(r.anchorPrice, locale) },
    {
      id: "avg",
      header: t("strategy.preview.avgEntry"),
      numeric: true,
      priority: 2,
      cell: (r) => (r.avgEntry !== null ? formatPrice(r.avgEntry, locale) : NO_VALUE),
    },
    {
      id: "fills",
      header: t(view.kind === "dca" ? "strategy.detail.soFilled" : "strategy.detail.closingFills"),
      numeric: true,
      priority: 3,
      cell: (r) => (view.kind === "dca" ? r.soFilled : r.gridClosingFills) ?? NO_VALUE,
    },
    {
      id: "fees",
      header: t("strategy.detail.fees"),
      numeric: true,
      priority: 3,
      cell: (r) => formatNumber(r.feesQuote, locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 }),
    },
    {
      id: "funding",
      header: t("strategy.detail.funding"),
      numeric: true,
      priority: 3,
      tone: (r) => (r.fundingUnknown ? "muted" : undefined),
      cell: (r) => (
        <span title={r.fundingUnknown ? t("strategy.notes.fundingUnknown") : undefined}>
          {formatNumber(r.fundingQuote, locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}
          {r.fundingUnknown ? "*" : ""}
        </span>
      ),
    },
    {
      id: "adverse",
      header: t("strategy.detail.maxAdverse"),
      numeric: true,
      priority: 3,
      cell: (r) => (r.maxAdversePct !== null ? formatSignedPercent(r.maxAdversePct, locale) : NO_VALUE),
    },
    {
      id: "pnlPct",
      header: simHeader(t("table.pnlPct")),
      numeric: true,
      priority: hasReal ? 3 : undefined,
      cell: (r) => (r.pnlPctBudget !== null ? formatSignedPercent(r.pnlPctBudget, locale, 3) : NO_VALUE),
      tone: (r) => pnlToneAttr(r.pnlPctBudget, 3),
    },
    {
      // The cycle's own money, never the stored % times today's budget.
      id: "pnlUsdt",
      header: simHeader(t("table.pnlUsdt")),
      numeric: true,
      priority: 2,
      cell: (r) => {
        const v = cycleNetQuote(r);
        return v !== null ? formatPnl(v, locale, { unit: "none" }).text : NO_VALUE;
      },
      tone: (r) => {
        const v = cycleNetQuote(r);
        return v !== null ? pnlToneAttr(v) : undefined;
      },
    },
    ...(hasReal
      ? [
          {
            id: "pnlReal",
            header: withTag(t("table.pnlUsdt"), t("strategy.col.realTag")),
            numeric: true,
            cell: (r: CycleRow) => {
              const v = realNet(r);
              return v !== null ? formatPnl(v, locale, { unit: "none" }).text : NO_VALUE;
            },
            tone: (r: CycleRow) => {
              const v = realNet(r);
              return v !== null ? pnlToneAttr(v) : undefined;
            },
          },
        ]
      : []),
  ];

  const orderColumns: DataColumn<OrderRow>[] = [
    { id: "seq", header: "#", numeric: true, width: "1%", cell: (o) => o.seq },
    { id: "role", header: t("strategy.detail.role"), cell: (o) => roleText(t, o.order.role) },
    { id: "side", header: t("table.side"), cell: (o) => t(`strategy.orderSide.${o.order.side}`) },
    { id: "type", header: t("table.orderType"), priority: 2, cell: (o) => t(`strategy.orderType.${o.order.kind}`) },
    { id: "price", header: t("table.price"), numeric: true, cell: (o) => formatPrice(o.order.price, locale) },
    {
      id: "qty",
      header: t("strategy.detail.qty"),
      numeric: true,
      priority: 2,
      cell: (o) => formatNumber(o.order.qty, locale, { maximumSignificantDigits: 6 }),
    },
    {
      id: "state",
      header: t("table.state"),
      cell: (o) => (
        <Chip tone={o.order.state === "open" ? "waiting" : o.order.state === "filled" ? "success" : "stopped"}>
          {t(`strategy.orderState.${o.order.state}`)}
        </Chip>
      ),
    },
    { id: "updated", header: t("strategy.detail.updated"), priority: 3, cell: (o) => when(o.updatedAt) },
  ];

  const fillColumns: DataColumn<FillRow>[] = [
    { id: "time", header: t("table.time"), cell: (f) => when(f.ts) },
    { id: "seq", header: "#", numeric: true, width: "1%", priority: 3, cell: (f) => f.seq },
    { id: "kind", header: t("strategy.detail.fillKind"), cell: (f) => t(`strategy.fillKind.${f.kind}`, { defaultValue: f.kind }) },
    {
      id: "side",
      header: t("table.side"),
      priority: 2,
      cell: (f) => (f.kind === "funding" ? NO_VALUE : t(`strategy.orderSide.${f.qty >= 0 ? "buy" : "sell"}`)),
    },
    { id: "price", header: t("table.price"), numeric: true, cell: (f) => formatPrice(f.price, locale) },
    {
      id: "qty",
      header: t("strategy.detail.qty"),
      numeric: true,
      priority: 2,
      cell: (f) => formatNumber(Math.abs(f.qty), locale, { maximumSignificantDigits: 6 }),
    },
    {
      id: "liq",
      header: t("strategy.detail.liquidity"),
      priority: 3,
      cell: (f) => t(`strategy.liquidity.${f.liquidity}`, { defaultValue: f.liquidity }),
    },
    {
      id: "fees",
      header: t("strategy.detail.fees"),
      numeric: true,
      priority: 3,
      cell: (f) => formatNumber(f.feeQuote, locale, { maximumFractionDigits: 4 }),
    },
    {
      id: "realized",
      header: t("strategy.detail.realized"),
      numeric: true,
      cell: (f) => formatPnl(f.realizedQuote, locale, { unit: "none" }).text,
      tone: (f) => pnlToneAttr(f.realizedQuote),
    },
  ];

  // A closed cycle's line names its result: a Live bot's real one first.
  const noteCtx = { liveNow: isLive, live: viewFor(view.id) };
  const noteColumns: DataColumn<StrategyNote>[] = [
    { id: "time", header: t("table.time"), width: "1%", cell: (n) => when(n.atMs) },
    { id: "symbol", header: t("table.symbol"), width: "1%", cell: (n) => n.symbol },
    { id: "reason", header: t("table.reason"), wrap: true, keep: true, cell: (n) => strategyNoteText(t, n, noteCtx) },
  ];
  // The newest closed cycle: what it earned or lost, why and when.
  const lastClosed = lastClosedFor(view.id, isLive, viewFor(view.id), strategy.pnl?.recent);
  const lastClosedTone = lastClosed ? resultTone(lastClosed.facts, lastClosed.real) : null;

  const right =
    tab === "settings" && detail ? (
      <StrategyPreviewPanel
        minBudget={(isLive ? liveSummary : summary)?.minBudget ?? null}
        preview={(isLive ? liveSummary : summary)?.preview ?? null}
        error={(isLive ? liveSummary : summary)?.error ?? null}
        cfg={isLive ? detail.config : (summary?.cfg ?? detail.config)}
        available={isLive ? freeBudget(strategy.risk, view) : (summary?.available ?? null)}
      />
    ) : (
      <>
        <Panel title={t("botDetail.stateTitle")} aside={<StatusChip status={panelState.kind} label={panelState.label} />}>
          {/* Paused with an open cycle: the chip's words, and what still runs. */}
          {c && !view.acceptingNewCycles && view.runState !== "dead" ? (
            <p className="ae-subtle" data-testid="state-paused-open-note">
              {t("strategy.detail.pausedOpenNote", { seq: c.seq })}
            </p>
          ) : null}
          <FactList
            rows={[
              {
                label: t("strategy.detail.newCycles"),
                value: !view.acceptingNewCycles
                  ? t("strategy.detail.held")
                  : view.heldBy
                    ? t(`strategy.notes.${view.heldBy}`, { defaultValue: t("strategy.detail.held") })
                    : t("strategy.detail.allowed"),
              },
              { label: t("strategy.detail.openCycle"), value: c ? `#${c.seq}` : NO_VALUE },
              {
                label: t("strategy.closed.lastCycle"),
                // Prose, like Last note: the result, then which cycle, why and when.
                value: lastClosed
                  ? `${cycleResultText(t, locale, lastClosed.facts, lastClosed.real)} · ${closedCycleMeta(t, locale, lastClosed.facts)}`
                  : NO_VALUE,
                tone: lastClosedTone === null ? undefined : (pnlToneAttr(lastClosedTone) as "up" | "down" | undefined),
              },
              ...(view.waiting ? [{ label: t("strategy.waiting.label"), value: waitingText(t, view.waiting, locale) ?? NO_VALUE }] : []),
              { label: t("strategy.detail.lastNote"), value: view.lastNote ? strategyNoteText(t, view.lastNote, noteCtx) : NO_VALUE },
            ]}
          />
        </Panel>
        {/* Before Start: the same settings through past crashes (informational). */}
        {!active && view.runState !== "dead" ? <CrashReplayPanel cfg={detail?.config ?? null} /> : null}
        <StrategyLivePanel view={view} config={detail?.config ?? null} />
        <StrategyRiskPanel />
      </>
    );

  return (
    <PageShell
      title={view.name}
      crumbs={[
        { label: t("nav.groups.bots"), to: "/bots" },
        { label: t(view.kind === "dca" ? "nav.dcaBots" : "nav.gridBots"), to: listPath },
      ]}
      secondary={secondary}
      leftLabel={t("botDetail.facts")}
      left={
        <Panel title={t("botDetail.facts")}>
          <FactList rows={facts} />
        </Panel>
      }
      right={right}
    >
      <div className="ae-botbar" data-testid="bot-controls">
        <StrategyControls view={view} api={controls} size="sm" />
        <ControlMessageLine botId={view.id} />
      </div>
      <BotFitNote view={view} />
      {errParam ? (
        <p className="ae-banner" data-tone="danger" role="alert">
          {strategyErrorText(t, errParam)}
          <Button variant="ghost" size="sm" onClick={() => setErr(null)}>
            {t("strategy.detail.dismiss")}
          </Button>
        </p>
      ) : null}
      {loadError ? (
        <p className="ae-banner" data-tone="danger" role="alert">
          {loadError}
        </p>
      ) : null}
      {view.runState === "dead" ? (
        <p className="ae-banner" data-tone="danger">
          {runStateText(t, view)}
        </p>
      ) : null}
      <StopPauseBanner view={view} busy={controlBusy} arm={needsArming(controls.viewFor(view.id))} onResume={() => void controls.run(view, "start")} />
      {view.runState !== "dead" ? (
        <NoStopNotice
          botId={id}
          config={config}
          onApplied={async () => {
            await strategy.refresh();
            setDetail(await strategyDetail(id));
          }}
        />
      ) : null}
      {paperWarn ? (
        <p className="ae-banner" data-tone="warn">
          {paperWarn}
        </p>
      ) : null}
      <Tabs
        label={t("botDetail.tabsLabel")}
        value={tab}
        onChange={(v) => {
          setSaved(false);
          setTab(v === "overview" ? null : v);
        }}
        // "Real vs paper" only for a bot that has traded real money.
        tabs={TABS.filter((x) => x !== "real" || hasReal).map((x) => ({ id: x, label: t(`strategy.tabs.${x}`) }))}
      >
        {tab === "overview" ? (
          <>
            <KpiGrid>
              <KpiTile
                label={t(isLive ? "strategy.col.totalClosedOpenSim" : "dashboard.col.totalClosedOpen")}
                info={isLive ? `${t("strategy.col.totalPnlTip")} ${t("strategy.col.estimateTip")}` : t("strategy.col.totalPnlTip")}
                value={formatSignedPercent(total, locale)}
                tone={pnlToneAttr(total)}
                note={usdt(totalQuote, true)}
              />
              <KpiTile
                label={t("strategy.detail.totalAtLiveCosts")}
                info={t("strategy.detail.totalAtLiveCostsInfo", { gap: tail ? usdt(tail.liveCostGapQuote) : NO_VALUE })}
                value={tails === null ? null : tail ? formatSignedPercent((tail.totalAtLiveCostsQuote / view.budget) * 100, locale) : NO_VALUE}
                tone={tail ? pnlToneAttr(tail.totalAtLiveCostsQuote) : undefined}
                note={tail ? usdt(tail.totalAtLiveCostsQuote, true) : undefined}
              />
              <KpiTile
                label={t(isLive ? "strategy.col.realizedSim" : "strategy.col.realized")}
                info={isLive ? t("strategy.col.estimateTip") : undefined}
                value={formatSignedPercent(view.realizedPct, locale)}
                tone={pnlToneAttr(view.realizedPct)}
                note={usdt(view.realizedQuote, true)}
              />
              <KpiTile
                label={t(isLive ? "strategy.col.thisCycleSim" : "strategy.col.thisCycle")}
                info={t("strategy.col.thisCycleTip")}
                value={formatSignedPercent(view.mtmPct, locale)}
                tone={pnlToneAttr(view.mtmPct)}
                note={c ? usdt(openCycleNet(c), true) : t("strategy.detail.noOpenCycle")}
              />
              <KpiTile
                label={t("strategy.col.drawdown")}
                value={formatSignedPercent(view.drawdownPct, locale)}
                note={t("strategy.detail.maxDrawdown", { value: formatSignedPercent(view.maxDrawdownPct, locale) })}
              />
              <KpiTile label={t("strategy.col.cycles")} value={view.cyclesDone} />
              <KpiTile
                label={t("strategy.detail.utilisation")}
                value={`${formatNumber(view.utilisationInPosition * 100, locale, { maximumFractionDigits: 1 })}%`}
                note={t("strategy.detail.committed", { value: `${formatNumber(view.utilisationCommitted * 100, locale, { maximumFractionDigits: 1 })}%` })}
              />
            </KpiGrid>

            <Panel title={t("strategy.detail.equity")}>
              {equity === null ? (
                <p className="ae-subtle">{t("workspace.loading")}</p>
              ) : equity.length < 2 ? (
                <p className="ae-subtle">{t("strategy.detail.noEquity")}</p>
              ) : (
                <>
                  <EquityChart rows={equity} budget={view.budget} label={t("strategy.detail.equity")} />
                  <p className="ae-subtle">
                    {when(equity[0].ts)} – {when(equity[equity.length - 1].ts)} · {t("strategy.detail.equityBase", { value: usdt(view.budget) })}
                  </p>
                </>
              )}
            </Panel>

            {c ? (
              <Panel title={t("strategy.detail.openCycleTitle", { seq: c.seq })}>
                {simNote}
                <FactList
                  rows={[
                    { label: t("strategy.detail.opened"), value: when(c.openedAt) },
                    { label: t("strategy.tail.openLabel"), value: dealDuration(t, Math.max(0, Date.now() - c.openedAt)) },
                    { label: t("strategy.detail.anchor"), value: formatPrice(c.anchorPrice, locale) },
                    { label: t("strategy.preview.avgEntry"), value: c.avgEntry !== null ? formatPrice(c.avgEntry, locale) : NO_VALUE },
                    { label: t("strategy.detail.position"), value: formatNumber(c.signedQty, locale, { maximumSignificantDigits: 6, signDisplay: "exceptZero" }) },
                    { label: t("strategy.detail.notional"), value: usdt(c.notional) },
                    { label: t("strategy.detail.margin"), value: usdt(c.margin) },
                    { label: t("strategy.detail.reserved"), value: usdt(c.reserved) },
                    { label: t("strategy.detail.unrealized"), value: usdt(c.unrealizedQuote, true), tone: pnlToneAttr(c.unrealizedQuote) },
                    { label: t("strategy.detail.fees"), value: usdt(c.feesQuote) },
                    {
                      label: t("strategy.detail.funding"),
                      value: c.fundingUnknown ? `${usdt(c.fundingQuote)} · ${t("strategy.notes.fundingUnknown")}` : usdt(c.fundingQuote),
                      tone: c.fundingUnknown ? "warn" : undefined,
                    },
                    ...(c.soFilled !== null ? [{ label: t("strategy.detail.soFilled"), value: c.soFilled }] : []),
                    ...(c.gridClosingFills !== null ? [{ label: t("strategy.detail.closingFills"), value: c.gridClosingFills }] : []),
                    { label: t("strategy.preview.liqPrice"), value: c.liqPrice !== null ? formatPrice(c.liqPrice, locale) : t("strategy.preview.noLiqAt", { leverage: view.leverage }), tone: c.liqPrice !== null ? "warn" : undefined },
                    { label: t("strategy.detail.maxAdverse"), value: formatSignedPercent(c.maxAdversePct, locale) },
                    ...(c.outOfRange ? [{ label: t("table.state"), value: t("strategy.notes.outOfRange"), tone: "warn" as const }] : []),
                  ]}
                />
                {view.kind === "dca" ? <DealAgeNote side={view.side} ageMs={Date.now() - c.openedAt} /> : null}
              </Panel>
            ) : null}

            <Panel title={t("strategy.detail.stats")} aside={stats ? <span className="ae-muted">{t("strategy.detail.statsN", { n: stats.cycles })}</span> : null}>
              {!stats || (statsBehind && stats.cycles === 0) ? (
                <p className="ae-subtle">{t("workspace.loading")}</p>
              ) : stats.cycles === 0 ? (
                <p className="ae-subtle">{t("strategy.detail.noClosedCycles")}</p>
              ) : (
                <FactList
                  rows={[
                    { label: t("strategy.stats.winRate"), value: stats.winRate !== null ? `${formatNumber(stats.winRate * 100, locale, { maximumFractionDigits: 1 })}%` : NO_VALUE },
                    // A win rate counts closed cycles only: the open one's loss stands next to it.
                    ...(c ? [{ label: t("strategy.stats.withOpen"), value: `${usdt(totalQuote, true)} (${formatSignedPercent(total, locale)})`, info: t("strategy.stats.withOpenInfo"), tone: pnlToneAttr(totalQuote) }] : []),
                    // The loss tail next to the win rate (8 Dec 2026).
                    ...(tail
                      ? [
                          { label: t("strategy.tail.worstLabel"), value: formatSignedPercent(tail.worstAdversePct, locale), info: t("strategy.tail.worstInfo"), tone: tail.worstAdversePct < 0 ? ("down" as const) : undefined },
                          { label: t("strategy.tail.liquidationsLabel"), value: tail.liquidations, tone: tail.liquidations > 0 ? ("down" as const) : undefined },
                          { label: t("strategy.tail.longestLabel"), value: dealDuration(t, tail.longestCycleMs) },
                          { label: t("strategy.tail.openLabel"), value: tail.openSince !== null ? dealDuration(t, Math.max(0, Date.now() - tail.openSince)) : t("backtest.kpi.none") },
                        ]
                      : []),
                    { label: t("strategy.stats.meanCycle"), value: stats.meanCycleReturnPct !== null ? formatSignedPercent(stats.meanCycleReturnPct, locale, 3) : NO_VALUE },
                    { label: t("strategy.stats.medianCycle"), value: stats.medianCycleReturnPct !== null ? formatSignedPercent(stats.medianCycleReturnPct, locale, 3) : NO_VALUE },
                    { label: t("strategy.stats.perDay"), value: stats.returnPerDayOfCapitalPct !== null ? formatSignedPercent(stats.returnPerDayOfCapitalPct, locale, 3) : NO_VALUE },
                    { label: t("strategy.stats.fees"), value: `${formatNumber(stats.feesPctOfBudget, locale, { maximumFractionDigits: 3 })}%` },
                    { label: t("strategy.stats.funding"), value: `${formatNumber(stats.fundingPctOfBudget, locale, { maximumFractionDigits: 3 })}%` },
                    ...(stats.safetyOrdersFilledMean !== null ? [{ label: t("strategy.stats.soMean"), value: formatNumber(stats.safetyOrdersFilledMean, locale, { maximumFractionDigits: 2 }) }] : []),
                    ...(stats.gridClosingFillsPerCycle !== null ? [{ label: t("strategy.stats.closingFills"), value: formatNumber(stats.gridClosingFillsPerCycle, locale, { maximumFractionDigits: 2 }) }] : []),
                    ...Object.entries(stats.exits).map(([k, n]) => ({ label: t("strategy.stats.exit", { reason: t(`strategy.exit.${k}`, { defaultValue: k }) }), value: n })),
                  ]}
                />
              )}
            </Panel>
          </>
        ) : tab === "cycles" ? (
          cycles === null ? (
            <p className="ae-subtle">{t("workspace.loading")}</p>
          ) : cycles.length === 0 ? (
            <EmptyState title={t("strategy.detail.noCycles")} />
          ) : (
            <>
              {simNote}
              <DataTable label={t("strategy.tabs.cycles")} columns={cycleColumns} rows={cycles} rowKey={(r) => String(r.seq)} fresh={freshCycles} compact />
            </>
          )
        ) : tab === "orders" ? (
          orders === null ? (
            <p className="ae-subtle">{t("workspace.loading")}</p>
          ) : orders.length === 0 ? (
            <EmptyState title={t("botDetail.noOrders")} />
          ) : (
            <>
              {simNote}
              <DataTable label={t("strategy.tabs.orders")} columns={orderColumns} rows={orders} rowKey={(o) => o.order.clientId} compact />
            </>
          )
        ) : tab === "fills" ? (
          fills === null ? (
            <p className="ae-subtle">{t("workspace.loading")}</p>
          ) : fills.length === 0 ? (
            <EmptyState title={t("strategy.detail.noFills")} />
          ) : (
            <>
              {simNote}
              <DataTable label={t("strategy.tabs.fills")} columns={fillColumns} rows={fills} rowKey={fillKey} fresh={freshFills} compact />
            </>
          )
        ) : tab === "real" ? (
          <StrategyLiveReport botId={view.id} />
        ) : tab === "settings" ? (
          detail && liveIds.has(view.id) ? (
            // Real money is on: the checks made when it was switched on would
            // not hold after an edit. The form returns once it is back on paper.
            <>
              <p className="ae-banner" data-tone="warn">{t("strategy.errors.liveEditLocked")}</p>
              <StrategyLivePanel view={view} config={detail.config} />
            </>
          ) : detail ? (
            <>
              {saved ? <p className="ae-banner" data-tone="info">{t("strategy.form.saved")}</p> : null}
              <StrategyForm
                key={JSON.stringify(detail.config)}
                draftKey={`bot|${view.id}`}
                kind={view.kind}
                initial={detail.config}
                bot={view}
                preset={presets?.find((p) => p.id === detail.config.presetId) ?? null}
                onSubmit={(cfg) => onSave(cfg)}
                onCancel={() => setTab(null)}
                onPreview={setSummary}
                onDirty={onDirty}
              />
            </>
          ) : (
            <p className="ae-subtle">{t("workspace.loading")}</p>
          )
        ) : ownNotes.length === 0 ? (
          <EmptyState title={t("strategy.detail.noNotes")} />
        ) : (
          <DataTable
            label={t("strategy.tabs.log")}
            columns={noteColumns}
            rows={ownNotes}
            rowKey={(n) => `${n.atMs}:${n.key}:${n.symbol}`}
            compact
          />
        )}
      </Tabs>
      {controls.dialog}
    </PageShell>
  );
}
