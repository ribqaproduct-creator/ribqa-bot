import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { deriveAlerts, useAlertPrefs, useNow, useVaultAutoLockedAt } from "@/app/alerts";
import { AlertsList } from "@/app/AppShell/AlertsDrawer";
import { dailyLossUsed } from "@/lib/riskReadout";
import { useDeskContext } from "@/app/DeskProvider";
import { Link, navigate } from "@/app/router/router";
import { useAccount } from "@/components/Account/useAccount";
import { joinNotes, useBotFitLine } from "@/components/Desk/MarketTrend";
import { KillSwitchCard, RegimeCard } from "@/components/Desk/Readouts";
import { checklistState } from "@/components/Shell/FirstRunChecklist/checklist";
import { FirstRunChecklist } from "@/components/Shell/FirstRunChecklist/FirstRunChecklist";
import { AnimatedNumber } from "@/components/ui/AnimatedNumber/AnimatedNumber";
import { Button } from "@/components/ui/Button/Button";
import { LiveChip } from "@/components/ui/Chip/Chip";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";
import { KpiGrid } from "@/components/ui/KpiGrid/KpiGrid";
import { KpiTile, Meter } from "@/components/ui/KpiTile/KpiTile";
import { PageShell } from "@/components/ui/PageShell/PageShell";
import { FactList, Panel } from "@/components/ui/Panel/Panel";
import { Section } from "@/components/ui/Section/Section";
import { StatusChip } from "@/components/ui/StatusChip/StatusChip";
import { localeForLanguage } from "@/i18n";
import {
  formatNumber,
  formatPercent,
  formatPnl,
  formatSignedPercent,
  formatTableTime,
  formatUsdt,
  NO_VALUE,
  pnlToneAttr,
} from "@/lib/format";
import type { PnlStats, TradeRecord } from "@/lib/ipc/trades/trades";
import { isActive, openCycleNet, type StrategyBotView, type StrategyKind, type StrategyPnlTotals } from "@/lib/ipc/strategy/strategy";
import { allBotRows, botRowName, type BotRow } from "@/pages/Bots/botRows";
import { ordersOnTestnet, scopeLabelKey } from "@/lib/liveMode";
import { BotStateChip } from "@/pages/Bots/BotsTable";
import { StrategyControls, strategyControlState, useStrategyControls } from "@/pages/Bots/strategy/StrategyControls";
import { DeskBotControls } from "@/pages/Bots/signal/DeskBotControls";
import { useControlNote } from "@/components/BotControls/BotControls";
import { useHiddenIds } from "@/lib/softDelete";
import { marksByPosition, openPnl } from "@/lib/positionMarks";
import { bookBotStats, botMoneyColumns, strategyBotMoney, useSignalBotMoney, type BotMoney } from "@/pages/Bots/botMoney";
import { OpenPositionsPeek } from "./OpenPositionsPeek";
import "@/pages/Bots/bots.css";
import { useStrategyLive } from "@/pages/Bots/strategy/useStrategyLive";
import { isTestnetBuild, type AppInfo } from "@/lib/ipc/app/about";
import { useAppInfo } from "@/pages/Settings/settingsData";

/** One row of the dashboard's bot table: a signal bot or a DCA / Grid bot. */
interface DashBotRow {
  id: string;
  signal?: BotRow;
  bot?: StrategyBotView;
}

const CHECKLIST_KEY = "aleph-edge-setup-dismissed";

/** The Dashboard's money tiles: signal trades plus closed DCA / Grid cycles. */
export interface DeskMoney {
  /** Any closed trade or cycle ever; without one the tiles show a dash. */
  anyResult: boolean;
  hasCycles: boolean;
  /** Null while the signal stats load. */
  realizedToday: number | null;
  netAll: number | null;
}

/**
 * Sums the signal stats and the cycle totals. `cycles` is null where they do
 * not belong (a live build's real-money scope) or have not loaded.
 */
export function deskMoney(stats: PnlStats | null, cycles: StrategyPnlTotals | null): DeskMoney {
  const hasCycles = (cycles?.cycles ?? 0) > 0;
  return {
    anyResult: (stats?.totalTrades ?? 0) > 0 || hasCycles,
    hasCycles,
    realizedToday: stats ? stats.todayPnlQuote + (cycles?.todayQuote ?? 0) : null,
    netAll: stats ? stats.netPnlQuote + (cycles?.netQuote ?? 0) : null,
  };
}

function readDismissed(): boolean {
  try {
    return localStorage.getItem(CHECKLIST_KEY) === "1";
  } catch {
    return false;
  }
}

/**
 * #/dashboard: what is running, what it made or lost, what needs attention.
 * Only numbers the desk reports are shown; a figure the backend does not
 * report yet (floating P&L, equity series) is absent, never estimated.
 */
export function DashboardPage() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const ctx = useDeskContext();
  const { desk, risk, pnl, accountExchange, strategy } = ctx;
  const strategyControls = useStrategyControls();
  const controlNote = useControlNote();
  const fitLine = useBotFitLine();
  const hidden = useHiddenIds();
  const [dismissed, setDismissed] = useState(readDismissed);
  const now = useNow();
  const lockedAt = useVaultAutoLockedAt();
  const { prefs } = useAlertPrefs();
  const { views: strategyLiveViews } = useStrategyLive();
  const alerts = useMemo(
    () => deriveAlerts(ctx, t, lockedAt, now, strategyLiveViews).filter((a) => prefs[a.category]),
    [ctx, t, lockedAt, now, prefs, strategyLiveViews],
  );

  const s = desk.status;
  // Every bot of the book: the signal bots and the TradingView bot.
  const rows = desk.loaded ? allBotRows(s, risk.state?.maxCapitalQuote ?? null) : [];
  const configured = rows.filter((r) => r.config);
  const running = rows.filter((r) => r.running);
  const liveBots = rows.filter((r) => r.live);
  const stats = pnl.stats;
  const balance = risk.state?.balance ?? null;
  // What the daily stop judges: the engine's own scope and limit, not the History scope's.
  const day = ctx.dailyStop?.view ?? null;
  const dayFailed = ctx.dailyStop?.failed === true;
  const capitalInUse = s.openPositions.reduce((n, p) => n + p.capital, 0);
  // DCA / Grid bots (paper only); null until the first strategy list arrives.
  const strategyBots = strategy.bots;
  const { liveIds: strategyLiveIds, viewFor: strategyLiveFor } = useStrategyLive();
  const strategyActive = strategyBots ? strategyBots.filter((b) => isActive(b) && !strategyLiveIds.has(b.id)).length : 0;
  const strategyLiveActive = strategyBots ? strategyBots.filter((b) => isActive(b) && strategyLiveIds.has(b.id)).length : 0;
  const strategyCount = (kind: StrategyKind) => {
    if (!strategyBots) return NO_VALUE;
    const of = strategyBots.filter((b) => b.kind === kind);
    return t("dashboard.runningOf", { running: of.filter(isActive).length, total: of.length });
  };
  const usdt = (n: number) => formatPnl(n, locale).text;
  // DCA / Grid money: closed paper cycles, deleted bots included. Summed with
  // the signal trades only where both are paper money (a live build's real
  // scope stays signal-only; real DCA / Grid results are reported per bot).
  const cycleMoney = !pnl.split || pnl.scope === "simulated" ? (strategy.pnl?.totals ?? null) : null;
  const { anyResult, hasCycles, realizedToday, netAll } = deskMoney(stats, cycleMoney);
  // Notes carry signed figures without the unit (the tile above has it), so they fit.
  const bare = (n: number) => formatPnl(n, locale, { unit: "none" }).text;
  const splitNote = (signal: number, cycles: number) =>
    t("dashboard.kpi.split", { signal: bare(signal), strategy: bare(cycles) });
  // What the notes' "TV/Pine" part sums: every closed or open position the
  // desk books (TradingView, Pine, New trade, retired signal bots' results).
  const splitInfo = t("dashboard.kpi.splitInfo");

  const marks = useMemo(() => marksByPosition(s), [s]);
  // Open P&L (if everything open closed now, fees included): signal
  // positions at the engine's last price plus the DCA / Grid open cycles.
  // Paper scope only, like the cycle money above.
  const paperPositions = s.openPositions.filter((p) => !p.live);
  const signalOpen = openPnl(paperPositions, marks);
  const cycleOpen = (strategyBots ?? []).filter((b) => b.openCycle && !strategyLiveIds.has(b.id));
  const cycleOpenPnl = cycleOpen.reduce((n, b) => n + (b.openCycle ? openCycleNet(b.openCycle) : 0), 0);
  const allPriced = signalOpen.priced === signalOpen.open;
  const openTotal = allPriced ? signalOpen.pnlUsdt + cycleOpenPnl : null;

  const signalMoney = useSignalBotMoney();
  const money = (r: DashBotRow): BotMoney => (r.signal ? signalMoney(r.signal.kind) : strategyBotMoney(r.bot!, strategyLiveFor(r.bot!.id)));

  const botRows: DashBotRow[] = [
    ...configured.map((r) => ({ id: r.id, signal: r })),
    ...(strategyBots ?? []).map((b) => ({ id: b.id, bot: b })),
  ].filter((r) => !hidden.has(r.id));
  const botColumns: DataColumn<DashBotRow>[] = [
    {
      id: "name",
      header: t("table.name"),
      // The state sits under the name: as a column it folded away wherever the
      // controls' labels are long (Turkish, German).
      cell: (r) => {
        const name = r.signal ? botRowName(t, r.signal) : r.bot!.name;
        const st = r.bot ? strategyControlState(t, r.bot, strategyControls.viewFor(r.bot.id)) : null;
        const live = r.signal ? r.signal.live : strategyLiveIds.has(r.bot!.id);
        return (
          <span className="ae-botcell">
            <Link to={`/bots/${r.id}`} className="ae-link ae-namecell__name" title={name}>
              {name}
            </Link>
            <span className="ae-botcell__sub">
              {r.signal ? <BotStateChip row={r.signal} /> : <StatusChip status={st!.kind} label={st!.label} />}
              {live ? <LiveChip /> : null}
            </span>
          </span>
        );
      },
    },
    {
      id: "type",
      header: t("table.type"),
      priority: 2,
      cell: (r) => t(`botsList.type.${r.signal ? r.signal.type : r.bot?.kind}`),
    },
    {
      id: "open",
      header: t("dashboard.col.open"),
      headerTip: t("dashboard.col.openTip"),
      numeric: true,
      priority: 2,
      cell: (r) => money(r).open,
    },
    ...botMoneyColumns<DashBotRow>(t, locale, money),
    {
      id: "record",
      header: t("dashboard.col.record"),
      headerTip: t("dashboard.col.recordTip"),
      priority: 3,
      cell: (r) => {
        if (r.bot) return t("dashboard.cyclesDone", { count: r.bot.cyclesDone });
        const st = r.signal ? bookBotStats(pnl, s, r.signal.kind)?.find((b) => b.botKind === r.signal!.kind)?.stats : undefined;
        if (!st || st.totalTrades === 0) return <span className="ae-subtle">{t("dashboard.recordNone")}</span>;
        const decided = st.wins + st.losses;
        return t("dashboard.record", {
          wins: st.wins,
          losses: st.losses,
          rate: decided > 0 ? formatPercent((st.wins / decided) * 100, locale, 0) : NO_VALUE,
          trades: st.totalTrades,
        });
      },
    },
  ];
  const tradeColumns: DataColumn<TradeRecord>[] = [
    { id: "closed", header: t("table.closedAt"), cell: (tr) => formatTableTime(tr.closedAt, locale) },
    {
      id: "bot",
      header: t("table.bot"),
      priority: 2,
      cell: (tr) => (
        <span className="ae-namecell">
          {t(`bots.kind.${tr.botKind}`, { defaultValue: tr.botKind })}
          {tr.live ? <LiveChip /> : null}
        </span>
      ),
    },
    { id: "symbol", header: t("table.symbol"), cell: (tr) => tr.symbol },
    {
      id: "side",
      header: t("table.side"),
      priority: 2,
      cell: (tr) => t(`signalDesk.direction.${tr.direction === "short" ? "short" : "long"}`),
    },
    {
      id: "pnlPct",
      header: t("table.pnlPct"),
      numeric: true,
      cell: (tr) => formatSignedPercent(tr.pnlPct, locale),
      tone: (tr) => pnlToneAttr(tr.pnlPct),
    },
    {
      id: "pnlUsdt",
      header: t("table.pnlUsdt"),
      numeric: true,
      cell: (tr) => formatPnl(tr.pnlUsdt, locale, { unit: "none" }).text,
      tone: (tr) => pnlToneAttr(tr.pnlUsdt),
    },
    {
      id: "exit",
      header: t("table.exitReason"),
      priority: 3,
      cell: (tr) => t(`pnl.exit.${tr.exitReason}`, { defaultValue: tr.exitReason }),
    },
  ];
  const scopeNote = pnl.split ? t(scopeLabelKey(pnl.scope, ordersOnTestnet(s, desk.loaded))) : t("states.paper");

  const dismiss = () => {
    setDismissed(true);
    try {
      localStorage.setItem(CHECKLIST_KEY, "1");
    } catch {
      /* not remembered */
    }
  };
  // One rule for the checklist and its hide gate: every bot type counts. A
  // hidden checklist comes back only if the desk has no bot at all.
  const checklist = checklistState(strategyBots);
  const showChecklist = !dismissed || (desk.loaded && strategyBots !== null && !checklist.botConfigured);

  const left = (
    <>
      <Panel title={t("dashboard.scope")}>
        <FactList
          rows={[
            { label: t("dashboard.paperRunning"), value: running.filter((r) => !r.live).length + strategyActive },
            {
              label: t("dashboard.liveRunning"),
              value: running.filter((r) => r.live).length + strategyLiveActive,
              tone: liveBots.length || strategyLiveActive ? "danger" : undefined,
            },
          ]}
        />
      </Panel>
      <Panel title={t("nav.groups.bots")}>
        <ul className="ae-list">
          {configured.some((r) => r.type === "signal") ? (
            <li>
              <Link to="/bots" className="ae-link">
                {t("nav.signalBots")}
              </Link>
              <span className="ae-subtle">{t("botState.retired")}</span>
            </li>
          ) : null}
          {(["tradingview", "pine"] as const).map((type) =>
            configured.some((r) => r.type === type) ? (
              <li key={type}>
                <Link to={`/bots/${type}`} className="ae-link">
                  {t(`botsList.type.${type}`)}
                </Link>
                <span className="tabular">
                  {t("dashboard.runningOf", {
                    running: running.filter((r) => r.type === type).length,
                    total: configured.filter((r) => r.type === type).length,
                  })}
                </span>
              </li>
            ) : null,
          )}
          <li>
            <Link to="/bots/dca" className="ae-link">
              {t("nav.dcaBots")}
            </Link>
            <span className="tabular">{strategyCount("dca")}</span>
          </li>
          <li>
            <Link to="/bots/grid" className="ae-link">
              {t("nav.gridBots")}
            </Link>
            <span className="tabular">{strategyCount("grid")}</span>
          </li>
        </ul>
      </Panel>
      <RegimeCard />
    </>
  );

  const right = (
    <>
      <Panel title={t("alerts.title")} aside={<span className="ae-subtle tabular">{alerts.length}</span>}>
        <AlertsList alerts={alerts} />
      </Panel>
      <KillSwitchCard />
      {accountExchange ? <AccountSummary exchangeId={accountExchange} /> : null}
    </>
  );

  return (
    <PageShell
      title={t("nav.dashboard")}
      primary={
        <Button size="sm" onClick={() => navigate("/bots/new")}>
          {t("nav.newBot")}
        </Button>
      }
      left={left}
      leftLabel={t("nav.groups.overview")}
      right={right}
    >
      {showChecklist ? (
        <FirstRunChecklist
          desk={desk}
          strategyBots={strategyBots}
          onDismiss={dismiss}
        />
      ) : null}

      <KpiGrid>
        <KpiTile
          label={t("dashboard.kpi.openPnl")}
          value={
            !desk.loaded || strategyBots === null
              ? null
              : signalOpen.open + cycleOpen.length === 0
                ? NO_VALUE
                : openTotal === null
                  ? NO_VALUE
                  : <AnimatedNumber value={openTotal} format={usdt} />
          }
          tone={openTotal === null || signalOpen.open + cycleOpen.length === 0 ? undefined : pnlToneAttr(openTotal)}
          info={splitInfo}
          note={
            !desk.loaded || strategyBots === null
              ? undefined
              : signalOpen.open + cycleOpen.length === 0
                ? t("dashboard.openPnlNone")
                : !allPriced
                  ? t("positions.pricedOf", { priced: signalOpen.priced, open: signalOpen.open })
                  : t("dashboard.openPnlNote", { signal: bare(signalOpen.pnlUsdt), strategy: bare(cycleOpenPnl) })
          }
        />
        <KpiTile
          label={t("dashboard.kpi.realizedToday")}
          value={stats === null || realizedToday === null ? null : !anyResult ? NO_VALUE : <AnimatedNumber value={realizedToday} format={usdt} />}
          tone={pnlToneAttr(anyResult ? realizedToday : null)}
          info={hasCycles && cycleMoney ? splitInfo : undefined}
          note={
            stats === null
              ? undefined
              : !anyResult
                ? t("dashboard.noTradesToday")
                : hasCycles && cycleMoney
                  ? splitNote(stats.todayPnlQuote, cycleMoney.todayQuote)
                  : t("dashboard.afterFees", { scope: scopeNote })
          }
        />
        <KpiTile
          label={t("dashboard.kpi.netAll")}
          value={stats === null || netAll === null ? null : !anyResult ? NO_VALUE : <AnimatedNumber value={netAll} format={usdt} />}
          tone={pnlToneAttr(anyResult ? netAll : null)}
          info={hasCycles && cycleMoney ? splitInfo : undefined}
          note={
            stats === null
              ? undefined
              : hasCycles && cycleMoney
                ? splitNote(stats.netPnlQuote, cycleMoney.netQuote)
                : t("dashboard.tradesN", { count: stats.totalTrades })
          }
        />
        <KpiTile
          label={t("dashboard.kpi.dailyLossUsed")}
          value={!day ? (dayFailed ? NO_VALUE : null) : day.limit === null ? NO_VALUE : formatPercent(dailyLossUsed(day) * 100, locale, 0)}
          note={
            !day ? (
              dayFailed ? t("safety.dailyStopFailed") : undefined
            ) : day.limit === null ? (
              t("safety.walletPending")
            ) : (
              <>
                <Meter fraction={dailyLossUsed(day)} label={t("dashboard.kpi.dailyLossUsed")} />
                <span>{t(scopeLabelKey(day.scope, ordersOnTestnet(s, desk.loaded)))}</span>
              </>
            )
          }
        />
        <KpiTile
          label={t("dashboard.kpi.capitalInUse")}
          value={desk.loaded ? formatUsdt(capitalInUse, locale, 0) : null}
          note={balance ? t("dashboard.ofBalance", { pct: formatNumber((capitalInUse / balance) * 100, locale, { maximumFractionDigits: 1 }) }) : undefined}
        />
      </KpiGrid>

      <Section
        title={t("dashboard.botPerformance")}
        count={desk.loaded ? botRows.length : undefined}
        aside={
          <Link to="/bots" className="ae-link ae-muted">
            {t("nav.allBots")}
          </Link>
        }
      >
        {desk.loaded && botRows.length === 0 ? (
          <EmptyState
            title={t("dashboard.noBots")}
            actions={
              <Button variant="secondary" size="sm" onClick={() => navigate("/bots/new")}>
                {t("nav.newBot")}
              </Button>
            }
          />
        ) : (
          <DataTable
            label={t("dashboard.botPerformance")}
            columns={botColumns}
            rows={botRows}
            rowKey={(r) => r.id}
            loading={!desk.loaded}
            compact
            rowNote={(r) => joinNotes(controlNote(r.id)?.node, r.bot ? fitLine(r.bot) : null)}
            rowTone={(r) => (controlNote(r.id)?.danger ? "danger" : undefined)}
            // The name links to the bot; the row keeps the same controls as the bot's page.
            actions={(r) =>
              r.signal ? (
                <DeskBotControls row={r.signal} size="xs" showState={false} />
              ) : r.bot ? (
                <StrategyControls view={r.bot} api={strategyControls} size="xs" showState={false} />
              ) : null
            }
          />
        )}
      </Section>

      <OpenPositionsPeek positions={paperPositions} marks={marks} />

      <Section
        title={t("dashboard.recentTrades")}
        count={pnl.trades.length > 0 ? Math.min(10, pnl.trades.length) : undefined}
        aside={
          <Link to="/history" className="ae-link ae-muted">
            {t("nav.history")}
          </Link>
        }
      >
        <DataTable
          label={t("dashboard.recentTrades")}
          columns={tradeColumns}
          rows={pnl.trades.slice(0, 10)}
          rowKey={(tr) => String(tr.id)}
          compact
          empty={<span className="ae-subtle">{t("pnl.noTrades")}</span>}
        />
      </Section>
      {strategyControls.dialog}
    </PageShell>
  );
}

/**
 * The account card's title: the TESTNET build trades on the exchange's demo
 * host, so its account is a demo one, not real money (8 Dec 2026).
 */
export function exchangeAccountTitleKey(info: AppInfo | null): "dashboard.exchangeAccount" | "dashboard.exchangeAccountDemo" {
  return info && isTestnetBuild(info) ? "dashboard.exchangeAccountDemo" : "dashboard.exchangeAccount";
}

/** Read-only slice of the real exchange account (Binance key vaulted). */
function AccountSummary({ exchangeId }: { exchangeId: string }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { vault } = useDeskContext();
  const info = useAppInfo();
  const { account, error, updatedAt } = useAccount(exchangeId, vault.keysLoaded);
  return (
    <Panel
      title={t(exchangeAccountTitleKey(info))}
      tone="live"
      aside={
        <Link to="/positions?tab=exchange" className="ae-link ae-muted">
          {t("positions.tabExchange")}
        </Link>
      }
    >
      {account ? (
        <FactList
          rows={[
            { label: t("account.walletBalance"), value: formatUsdt(account.totalWalletBalance, locale) },
            { label: t("account.positions"), value: account.positions.length },
            { label: t("states.asOf"), value: updatedAt ? formatTableTime(updatedAt, locale) : NO_VALUE },
          ]}
        />
      ) : error ? (
        <p className="ae-error">{error}</p>
      ) : (
        <p className="ae-subtle" role="status">
          {t("account.loading")}
        </p>
      )}
      {account && error ? <p className="ae-error">{error}</p> : null}
    </Panel>
  );
}
