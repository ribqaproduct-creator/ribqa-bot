import { useTranslation } from "react-i18next";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { Panel } from "@/components/ui/Panel/Panel";
import type { ExchangeInfo, OrderView, VenueLive } from "@/lib/ipc/exchange/exchange";
import { useExchangeCatalog } from "@/lib/ipc/exchange/useExchangeCatalog";
import { DryRunCell, DryRunReportView, useVenueDryRun } from "./VenueDryRun";
import "./VenueTable.css";

type Row = ExchangeInfo & { venue: NonNullable<ExchangeInfo["venue"]> };

export const LIVE_LABEL: Record<VenueLive, string> = {
  verified: "venues.live.verified",
  notVerified: "venues.live.notVerified",
  paperOnly: "venues.live.paperOnly",
  noTestNetwork: "venues.live.noTestNetwork",
  notInRelease: "venues.live.notInRelease",
};

const TRIGGER_LABEL: Record<OrderView["trigger"], string> = {
  last: "venues.trigger.last",
  mark: "venues.trigger.mark",
};

/**
 * The 14 venues and how far each is: margin coin, prices, account read (a
 * key the vault verifies as trade-only), order path, stop trigger, test
 * network, live. Order venues and price-data / paper venues come from Rust's
 * capability table (`exchange/venue/caps.rs`) through the catalog, so
 * nothing here can claim more than the code does.
 */
export function VenueTable() {
  const { t } = useTranslation();
  const catalog = useExchangeCatalog(t("common.exchangeListFailed"));
  const rows = (catalog.exchanges ?? []).filter((x): x is Row => Boolean(x.venue));
  const dry = useVenueDryRun();
  const yes = t("venues.yes");
  const no = t("venues.no");
  const columns: DataColumn<Row>[] = [
    {
      id: "venue",
      header: t("venues.col.venue"),
      headerTip: t("venues.tip.margin"),
      cell: (r) => (
        <span className="ae-venues__name">
          {r.name}
          <span className="ae-venues__margin">{r.venue.margin}</span>
        </span>
      ),
      keep: true,
    },
    { id: "prices", header: t("venues.col.prices"), cell: (r) => (r.supportsFutures ? yes : no), priority: 3 },
    {
      id: "account",
      header: t("venues.col.account"),
      headerTip: t("venues.tip.account"),
      cell: (r) => (r.venue.orders ? yes : no),
      tone: (r) => (r.venue.orders ? undefined : "muted"),
    },
    {
      id: "orders",
      header: t("venues.col.orders"),
      headerTip: t("venues.tip.orders"),
      cell: (r) => (r.venue.orders ? t("venues.built") : no),
      tone: (r) => (r.venue.orders ? undefined : "muted"),
      priority: 2,
    },
    {
      id: "trigger",
      header: t("venues.col.trigger"),
      headerTip: t("venues.tip.trigger"),
      cell: (r) => (r.venue.orders ? t(TRIGGER_LABEL[r.venue.orders.trigger]) : "–"),
      tone: (r) => (r.venue.orders ? undefined : "muted"),
      priority: 2,
    },
    { id: "testnet", header: t("venues.col.testnet"), cell: (r) => (r.venue.orders?.testnet ? yes : no), priority: 2 },
    {
      id: "live",
      header: t("venues.col.live"),
      cell: (r) => t(LIVE_LABEL[r.venue.live]),
      tone: (r) => (r.venue.live === "verified" ? "up" : r.venue.live === "notVerified" ? undefined : "muted"),
      keep: true,
      wrap: true,
    },
  ];
  // TESTNET build only: the nine-step check on the venue's test network.
  // Binance passed with its own harness; paper venues have no order path.
  if (dry.available) {
    columns.push({
      id: "check",
      header: t("venues.col.check"),
      headerTip: t("venues.tip.check"),
      cell: (r) =>
        r.venue.orders && r.id !== "binance" ? (
          <DryRunCell venue={r.id} report={dry.reports[r.id]} running={dry.running === r.id} busy={dry.running !== null} onRun={dry.run} />
        ) : null,
      keep: true,
    });
  }
  const reported = rows.filter((r) => dry.reports[r.id]);
  return (
    <Panel title={t("venues.title")}>
      <DataTable label={t("venues.title")} columns={columns} rows={rows} rowKey={(r) => r.id} loading={catalog.exchanges === null && !catalog.error} bare compact />
      {dry.error ? (
        <p className="ae-venues__error" role="alert">
          {rows.find((r) => r.id === dry.error?.venue)?.name ?? dry.error.venue}: {dry.error.text}
        </p>
      ) : null}
      {reported.map((r) => (
        <DryRunReportView key={r.id} name={r.name} report={dry.reports[r.id]} />
      ))}
      <p className="ae-subtle ae-venues__note">
        {t("venues.note", { total: rows.length, orders: rows.filter((r) => r.venue.orders).length, paper: rows.filter((r) => !r.venue.orders).length })}
      </p>
    </Panel>
  );
}
