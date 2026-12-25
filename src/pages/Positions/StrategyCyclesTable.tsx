import { useTranslation } from "react-i18next";
import { Link } from "@/app/router/router";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";
import { localeForLanguage } from "@/i18n";
import { formatPrice, formatSignedUsdt, formatTableTime, formatUsdt, NO_VALUE, pnlToneAttr } from "@/lib/format";
import { openCycleNet, type StrategyBotView } from "@/lib/ipc/strategy/strategy";
import { sideText } from "@/lib/strategyText";
import { LiveChip } from "@/components/ui/Chip/Chip";
import { useStrategyLive } from "@/pages/Bots/strategy/useStrategyLive";
import { realCycle } from "@/pages/Bots/botMoney";

/**
 * Open DCA / Grid cycles, one row per bot holding a cycle. A bot on real
 * money carries the LIVE chip: its cycle is mirrored on the exchange, and
 * its entry, notional and P&L are the real position's (strategy_live_status),
 * with the full-size simulated figure on a second line. While the pilot runs
 * the two differ by the pilot ratio (owner's testnet, 14 Dec 2026: 52 USDT
 * real, 878 USDT simulated). A paper bot's figures are its own view.
 */
export function StrategyCyclesTable({ bots, fresh }: { bots: StrategyBotView[]; fresh?: ReadonlySet<string> }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const rows = bots.filter((b) => b.openCycle !== null);
  const { liveIds, viewFor } = useStrategyLive();
  const real = (b: StrategyBotView) => (liveIds.has(b.id) ? realCycle(viewFor(b.id)) : null);
  const simLine = (text: string) => <span className="ae-subtle ae-cyclesim">{t("strategy.col.simFull", { value: text, tag: t("strategy.col.simTag") })}</span>;
  const columns: DataColumn<StrategyBotView>[] = [
    {
      id: "bot",
      header: t("table.bot"),
      cell: (b) => (
        <>
          <Link to={`/bots/${encodeURIComponent(b.id)}`} className="ae-link">
            {b.name}
          </Link>
          {liveIds.has(b.id) ? <> <LiveChip /></> : null}
        </>
      ),
    },
    { id: "type", header: t("table.type"), priority: 2, cell: (b) => t(`botsList.type.${b.kind}`) },
    { id: "symbol", header: t("table.symbol"), cell: (b) => b.symbol },
    { id: "side", header: t("table.side"), priority: 2, cell: (b) => sideText(t, b.side) },
    {
      id: "avgEntry",
      header: t("strategy.preview.avgEntry"),
      numeric: true,
      cell: (b) => {
        const r = real(b);
        const sim = b.openCycle!.avgEntry !== null ? formatPrice(b.openCycle!.avgEntry, locale) : NO_VALUE;
        return r ? (r.entry !== null ? formatPrice(r.entry, locale) : NO_VALUE) : sim;
      },
    },
    {
      id: "notional",
      header: t("table.notional"),
      numeric: true,
      priority: 3,
      cell: (b) => {
        const r = real(b);
        const sim = formatUsdt(b.openCycle!.notional, locale);
        return r ? (
          <>
            {formatUsdt(r.notional, locale)}
            {simLine(sim)}
          </>
        ) : (
          sim
        );
      },
    },
    {
      id: "unrealized",
      header: t("strategy.col.thisCycle"),
      headerTip: t("strategy.col.thisCycleTip"),
      numeric: true,
      cell: (b) => {
        const r = real(b);
        const sim = formatSignedUsdt(openCycleNet(b.openCycle!), locale);
        return r ? (
          <>
            {formatSignedUsdt(r.pnl, locale)}
            {simLine(sim)}
          </>
        ) : (
          sim
        );
      },
      tone: (b) => pnlToneAttr(real(b)?.pnl ?? openCycleNet(b.openCycle!)),
    },
    {
      id: "opened",
      header: t("strategy.detail.opened"),
      priority: 2,
      cell: (b) => <span className="tabular">{formatTableTime(b.openCycle!.openedAt, locale)}</span>,
    },
  ];
  return (
    <DataTable
      label={t("positions.strategyCycles")}
      columns={columns}
      rows={rows}
      rowKey={(b) => b.id}
      fresh={fresh}
      empty={<EmptyState title={t("positions.noStrategyCycles")} />}
    />
  );
}
