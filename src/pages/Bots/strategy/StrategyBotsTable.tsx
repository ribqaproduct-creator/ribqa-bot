import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { Link } from "@/app/router/router";
import { useControlNote } from "@/components/BotControls/BotControls";
import { joinNotes, useBotFitLine } from "@/components/Desk/MarketTrend";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { StatusChip } from "@/components/ui/StatusChip/StatusChip";
import { localeForLanguage } from "@/i18n";
import { formatNumber, formatPnl, formatSignedPercent, pnlToneAttr } from "@/lib/format";
import { openCycleNet, type StrategyBotView } from "@/lib/ipc/strategy/strategy";
import { closedCycleLine, lastClosedFor, type LastClosed } from "@/lib/cycleResult";
import { RUN_TONE, sideText } from "@/lib/strategyText";
import { useHiddenIds } from "@/lib/softDelete";
import { LiveChip, PaperChip } from "@/components/ui/Chip/Chip";
import { StrategyControls, strategyControlState, type StrategyControlsApi } from "./StrategyControls";
import { useStrategyLive } from "./useStrategyLive";
import { tailLine, useStrategyTails } from "./tail";
import { strategyBotMoney, totalOf } from "../botMoney";
import "../bots.css";

interface Props {
  rows: StrategyBotView[];
  controls: StrategyControlsApi;
  /** Show the Type column (All bots mixes DCA and Grid). */
  showType?: boolean;
}

/** Total P&L (realized + floating, after fees), % of budget. */
export function totalPnlPct(v: StrategyBotView): number {
  return ((v.equity - v.budget) / v.budget) * 100;
}

/** The same total in USDT: what the % is of. */
export function totalPnlQuote(v: StrategyBotView): number {
  return v.equity - v.budget;
}

/**
 * The bot list's short form of the last closed cycle: "last +0.52 (real)".
 * A Live cycle's figure is the real one; while it syncs it says so.
 */
export function lastCellText(t: TFunction, locale: string, last: LastClosed): string {
  const signed = (n: number) => formatPnl(n, locale, { unit: "none" }).text;
  if (last.real === null) return last.facts.simNet === null ? "" : t("strategy.closed.listLast", { amount: signed(last.facts.simNet) });
  if (last.real.state === "known") return t("strategy.closed.listLast", { amount: `${signed(last.real.cycle.netUsdt)} ${t("strategy.col.realTag")}` });
  return t("strategy.closed.listPending");
}

export function runTone(v: StrategyBotView) {
  if (v.openCycle && !v.acceptingNewCycles && v.runState !== "dead" && v.runState !== "paused") return "paused" as const;
  return RUN_TONE[v.runState];
}

/**
 * DCA / Grid bot rows (paper only; the header's mode chip says so). Every
 * figure is served by Rust. Reference usage of DataTable + StatusChip +
 * formatPnl: low-priority columns fold into the row detail on narrow
 * windows, the row actions stay pinned right.
 */
export function StrategyBotsTable({ rows: all, controls, showType }: Props) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { liveIds, viewFor } = useStrategyLive();
  const { strategy } = useDeskContext();
  const note = useControlNote();
  const fitLine = useBotFitLine();
  // A bot deleted with one click leaves the list at once (Undo brings it back).
  const hidden = useHiddenIds();
  const rows = all.filter((v) => !hidden.has(v.id));
  // A Live bot's list figures are its real money (`strategyBotMoney`); the
  // full-size simulation stays on its own page, labelled as such.
  const real = (v: StrategyBotView) => (liveIds.has(v.id) ? strategyBotMoney(v, viewFor(v.id)) : null);
  const signed = (n: number) => formatPnl(n, locale, { unit: "none" }).text;
  const twoLine = (top: string, under: string) => (
    <span className="ae-twoline">
      <span>{top}</span> <span>{under}</span>
    </span>
  );
  const realMoney = (n: number) => twoLine(signed(n), t("strategy.col.realTag"));
  // Columns the engine only knows from its own full-size simulation.
  const simulated = (v: StrategyBotView, text: string) => (liveIds.has(v.id) ? twoLine(text, t("strategy.col.simTag")) : text);
  // Read again when a deal opens or closes on any row.
  const tails = useStrategyTails(rows.map((v) => `${v.id}:${v.cyclesDone}:${v.openCycle ? 1 : 0}`).join(","));
  const now = Date.now();

  const columns: DataColumn<StrategyBotView>[] = [
    {
      id: "name",
      header: t("table.name"),
      // Two lines: what it is, then mode, pair and side. A Symbol and a Market
      // column cost the width the result needs (owner, 22 Dec 2026).
      cell: (v) => (
        <span className="ae-botcell">
          <Link to={`/bots/${v.id}`} className="ae-link ae-namecell__name" title={v.name}>
            {v.name}
          </Link>
          <span className="ae-botcell__sub">
            {liveIds.has(v.id) ? <LiveChip /> : <PaperChip />}
            <span data-testid="bot-pair">{`${v.symbol} · ${sideText(t, v.side)}${v.leverage > 1 ? ` · ${v.leverage}x` : ""}`}</span>
            {liveIds.has(v.id) && viewFor(v.id)?.enabled && viewFor(v.id)?.armed !== true ? <span>{t("liveMode.header.needsArm")}</span> : null}
          </span>
        </span>
      ),
    },
    ...(showType
      ? [{ id: "type", header: t("table.type"), priority: 3 as const, cell: (v: StrategyBotView) => t(`botsList.type.${v.kind}`) }]
      : []),
    { id: "market", header: t("table.market"), priority: 3, cell: (v) => t(`filters.market.${v.market}`) },
    {
      id: "state",
      header: t("table.state"),
      // Never folded (owner's testnet, 14 Dec 2026: a Live row's wide
      // controls folded State away and left only Name and Symbol).
      keep: true,
      cell: (v) => {
        const st = strategyControlState(t, v, viewFor(v.id));
        return <StatusChip status={st.kind} label={st.label} />;
      },
    },
    {
      id: "budget",
      header: t("strategy.field.budget"),
      numeric: true,
      priority: 3,
      cell: (v) => formatNumber(v.budget, locale, { maximumFractionDigits: 2 }),
    },
    {
      id: "total",
      header: t("dashboard.col.totalClosedOpen"),
      // Owner, 2 Nov 2026: a % next to USDT columns read as a mismatch.
      headerTip: t("strategy.col.totalPnlTip"),
      numeric: true,
      // The result never folds away: it is what the row is read for.
      keep: true,
      cell: (v) => {
        const m = real(v);
        if (m) return realMoney(totalOf(m) ?? 0);
        return twoLine(signed(totalPnlQuote(v)), formatSignedPercent(totalPnlPct(v), locale));
      },
      tone: (v) => {
        const m = real(v);
        return pnlToneAttr(m ? (totalOf(m) ?? 0) : totalPnlPct(v));
      },
    },
    {
      id: "thisCycle",
      header: t("strategy.col.thisCycle"),
      headerTip: t("strategy.col.thisCycleTip"),
      numeric: true,
      priority: 2,
      cell: (v) => {
        const m = real(v);
        if (m) return m.open ? realMoney(m.openPnl ?? 0) : "—";
        return v.openCycle ? signed(openCycleNet(v.openCycle)) : "—";
      },
      tone: (v) => {
        const m = real(v);
        if (m) return m.open ? pnlToneAttr(m.openPnl ?? 0) : undefined;
        return v.openCycle ? pnlToneAttr(openCycleNet(v.openCycle)) : undefined;
      },
    },
    {
      id: "realized",
      header: t("strategy.col.realized"),
      numeric: true,
      priority: 2,
      cell: (v) => {
        const m = real(v);
        return m ? realMoney(m.realized ?? 0) : signed(v.realizedQuote);
      },
      tone: (v) => pnlToneAttr(real(v)?.realized ?? v.realizedQuote),
    },
    {
      id: "drawdown",
      header: t("strategy.col.drawdownShort"),
      headerTip: t("strategy.col.drawdown"),
      detailLabel: t("strategy.col.drawdown"),
      numeric: true,
      priority: 3,
      cell: (v) => simulated(v, `${formatSignedPercent(v.drawdownPct, locale)} / ${formatSignedPercent(v.maxDrawdownPct, locale)}`),
    },
    {
      id: "cycles",
      header: t("strategy.col.cycles"),
      numeric: true,
      priority: 3,
      // The count, then the last closed cycle's result; its full line on hover.
      cell: (v) => {
        const last = lastClosedFor(v.id, liveIds.has(v.id), viewFor(v.id), strategy.pnl?.recent);
        const text = last ? lastCellText(t, locale, last) : "";
        return (
          <>
            {v.cyclesDone}
            {last && text ? (
              <span className="ae-subtle ae-lastcell" title={closedCycleLine(t, locale, last.facts, last.real)}>
                {text}
              </span>
            ) : null}
          </>
        );
      },
    },
    {
      id: "tail",
      header: t("strategy.col.tail"),
      headerTip: t("strategy.col.tailTip"),
      priority: 3,
      cell: (v) => {
        const tail = tails?.get(v.id);
        return tail ? simulated(v, tailLine(t, tail, locale, now)) : "—";
      },
    },
  ];

  return (
    <DataTable
      label={t("nav.groups.bots")}
      columns={columns}
      rows={rows}
      rowKey={(v) => v.id}
      // The control's answer first, then BTC against the bot's side.
      rowNote={(v) => joinNotes(note(v.id)?.node, fitLine(v))}
      rowTone={(v) => (note(v.id)?.danger ? "danger" : undefined)}
      // The name links to the bot; the row keeps the same controls as its page.
      actions={(v) => <StrategyControls view={v} api={controls} size="xs" showState={false} />}
    />
  );
}
