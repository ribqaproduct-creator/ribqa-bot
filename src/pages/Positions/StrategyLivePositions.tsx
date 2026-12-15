import { useTranslation } from "react-i18next";
import { Link } from "@/app/router/router";
import { LiveChip } from "@/components/ui/Chip/Chip";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { localeForLanguage } from "@/i18n";
import { formatNumber, formatPrice, formatSignedUsdt, formatTableTime, NO_VALUE, pnlToneAttr } from "@/lib/format";
import type { StrategyBotView, StrategyLiveView } from "@/lib/ipc/strategy/strategy";
import { sideText } from "@/lib/strategyText";

/** A Live DCA / Grid bot's real position, as its mirror last read it. */
export interface StrategyLiveRow {
  view: StrategyLiveView;
  bot: StrategyBotView | null;
}

/** Pure: the Live DCA / Grid bots that hold a real position now. */
export function strategyLiveRows(views: StrategyLiveView[], bots: StrategyBotView[] | null): StrategyLiveRow[] {
  return views.filter((v) => v.realQty !== 0).map((v) => ({ view: v, bot: bots?.find((b) => b.id === v.botId) ?? null }));
}

/**
 * The real positions of Live DCA / Grid bots: quantity, entry and P&L from
 * the exchange account read each pass, and the exchange stop with whether
 * the exchange confirmed its price. Every figure is Rust's
 * (strategy_live_status); a value it does not have shows as "—".
 */
export function StrategyLivePositions({ rows }: { rows: StrategyLiveRow[] }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const columns: DataColumn<StrategyLiveRow>[] = [
    {
      id: "bot",
      header: t("table.bot"),
      cell: (r) => (
        <>
          <Link to={`/bots/${encodeURIComponent(r.view.botId)}`} className="ae-link">
            {r.bot?.name ?? r.view.botId}
          </Link>{" "}
          <LiveChip />
        </>
      ),
    },
    { id: "symbol", header: t("table.symbol"), cell: (r) => r.bot?.symbol ?? r.view.symbol ?? NO_VALUE },
    { id: "side", header: t("table.side"), priority: 2, cell: (r) => sideText(t, r.view.realQty > 0 ? "long" : "short") },
    { id: "qty", header: t("positions.protection.qty"), numeric: true, cell: (r) => formatNumber(Math.abs(r.view.realQty), locale, { maximumFractionDigits: 8 }) },
    { id: "entry", header: t("strategy.live.entry"), numeric: true, cell: (r) => (r.view.entryPrice > 0 ? formatPrice(r.view.entryPrice, locale) : NO_VALUE) },
    {
      id: "unrealized",
      header: t("strategy.live.unrealized"),
      numeric: true,
      cell: (r) => formatSignedUsdt(r.view.unrealizedUsdt, locale),
      tone: (r) => pnlToneAttr(r.view.unrealizedUsdt),
    },
    {
      id: "stop",
      header: t("positions.protection.stop"),
      headerTip: t("strategy.live.stopTip"),
      numeric: true,
      cell: (r) =>
        r.view.stopPrice ? (
          <>
            {formatPrice(r.view.stopPrice, locale)}
            {r.view.stopConfirmed ? null : <span className="ae-subtle"> · {t("strategy.live.stopSent")}</span>}
          </>
        ) : (
          <span className="ae-error">{t("positions.protection.none")}</span>
        ),
    },
    {
      id: "sync",
      header: t("strategy.live.lastSync"),
      priority: 3,
      cell: (r) => (r.view.lastSyncMs > 0 ? <span className="tabular">{formatTableTime(r.view.lastSyncMs, locale)}</span> : NO_VALUE),
    },
  ];
  return <DataTable label={t("positions.liveStrategyPositions")} columns={columns} rows={rows} rowKey={(r) => r.view.botId} compact />;
}
