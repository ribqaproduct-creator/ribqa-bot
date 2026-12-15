import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "@/app/router/router";
import { Button } from "@/components/ui/Button/Button";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";
import { Section } from "@/components/ui/Section/Section";
import { localeForLanguage } from "@/i18n";
import { formatNumber, formatPrice, formatTableTime, NO_VALUE } from "@/lib/format";
import { errorMessage } from "@/lib/ipc/bridge";
import { exchangeOpenOrders, type ExchangeOpenOrder } from "@/lib/ipc/exchange/exchange";
import { localizeError } from "@/lib/errorText";

/** Re-read while the tab is open; each read is two account-wide calls. */
const POLL_MS = 30_000;

/**
 * The exchange's own resting orders, both books (regular and conditional /
 * algo), read-only: whether a stop exists is read from the exchange, not
 * from the app's record. Each order names the bot holding its id, or says
 * no bot of this app does.
 */
export function ExchangeOrders({ exchangeId }: { exchangeId: string }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const [orders, setOrders] = useState<ExchangeOpenOrder[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [at, setAt] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    setBusy(true);
    try {
      setOrders(await exchangeOpenOrders(exchangeId));
      setError(null);
      setAt(Date.now());
    } catch (e) {
      setError(localizeError(errorMessage(e, "binanceUnreachable")));
    } finally {
      setBusy(false);
    }
  }, [exchangeId]);

  useEffect(() => {
    void load();
    const id = window.setInterval(() => void load(), POLL_MS);
    return () => window.clearInterval(id);
  }, [load]);

  const num = (v: number | null) => (v === null ? NO_VALUE : formatPrice(v, locale));
  const columns: DataColumn<ExchangeOpenOrder>[] = [
    { id: "symbol", header: t("table.symbol"), cell: (o) => o.symbol },
    { id: "side", header: t("table.side"), cell: (o) => t(`foreignFill.side.${o.side.toLowerCase()}`, { defaultValue: o.side }) },
    {
      id: "type",
      header: t("positions.orders.type"),
      cell: (o) => (
        <>
          {o.orderType}
          {o.algo ? <span className="ae-subtle"> · {t("positions.orders.conditional")}</span> : null}
        </>
      ),
    },
    { id: "trigger", header: t("positions.orders.trigger"), numeric: true, cell: (o) => num(o.trigger) },
    { id: "price", header: t("positions.orders.price"), numeric: true, priority: 2, cell: (o) => num(o.price) },
    {
      id: "qty",
      header: t("positions.orders.qty"),
      numeric: true,
      cell: (o) => (o.closePosition ? t("positions.orders.closePosition") : o.qty !== null ? formatNumber(o.qty, locale, { maximumFractionDigits: 8 }) : NO_VALUE),
    },
    {
      id: "bot",
      header: t("table.bot"),
      cell: (o) =>
        o.owner ? (
          <>
            {o.owner.signal ? (
              t(`bots.kind.${o.owner.botId}`, { defaultValue: o.owner.botName })
            ) : (
              <Link to={`/bots/${encodeURIComponent(o.owner.botId)}`} className="ae-link">
                {o.owner.botName}
              </Link>
            )}
            <span className="ae-subtle"> · {t(`positions.orders.role.${o.owner.role}`)}</span>
          </>
        ) : (
          <span className="ae-subtle">{t("positions.orders.notFromApp")}</span>
        ),
    },
    { id: "id", header: t("positions.orders.id"), priority: 3, cell: (o) => <span className="tabular">{o.id}</span> },
  ];

  return (
    <Section
      level={3}
      title={t("positions.orders.title")}
      count={orders?.length}
      aside={
        <Button variant="secondary" size="xs" disabled={busy} onClick={() => void load()}>
          {t("positions.orders.refresh")}
        </Button>
      }
    >
      {error ? (
        <p className="ae-error" role="alert">
          {orders ? `${t("account.stale")} ` : ""}
          {error}
        </p>
      ) : null}
      {orders === null ? (
        error ? null : <p className="ae-subtle" role="status">{t("account.loading")}</p>
      ) : (
        <DataTable
          label={t("positions.orders.title")}
          columns={columns}
          rows={orders}
          rowKey={(o) => `${o.algo ? "a" : "o"}${o.id}`}
          compact
          empty={<EmptyState title={t("positions.orders.none")} />}
        />
      )}
      {at !== null ? (
        <p className="ae-subtle">
          {t("positions.orders.note")} {t("account.lastUpdated", { time: formatTableTime(at, locale) })}
        </p>
      ) : null}
    </Section>
  );
}
