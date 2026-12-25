import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { Link } from "@/app/router/router";
import { useControlNote } from "@/components/BotControls/BotControls";
import { useHiddenIds } from "@/lib/softDelete";
import { DeskBotControls, deskControlState } from "./signal/DeskBotControls";
import { LiveChip, PaperChip } from "@/components/ui/Chip/Chip";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { botMoneyColumns, useSignalBotMoney } from "./botMoney";
import { StatusChip } from "@/components/ui/StatusChip/StatusChip";
import { Tooltip } from "@/components/ui/Tooltip/Tooltip";
import { localeForLanguage } from "@/i18n";
import { exchangeName } from "@/lib/ipc/exchange/exchange";
import { formatUsdt, NO_VALUE } from "@/lib/format";
import { botRowName, rowStatus, type BotRow } from "./botRows";
import "./bots.css";

export type SortKey = "openPositions" | "capital" | "maxPositions";
export interface SortState {
  key: SortKey;
  dir: "asc" | "desc";
}

interface BotsTableProps {
  rows: BotRow[];
  sort?: SortState | null;
  onSort?: (s: SortState | null) => void;
  selected?: Set<string>;
  onSelect?: (next: Set<string>) => void;
}

const SORT_KEYS: SortKey[] = ["openPositions", "capital", "maxPositions"];

/** The bot's state in words (the same words as its controls); a refused state explains itself on hover. */
export function BotStateChip({ row }: { row: BotRow }) {
  const { t } = useTranslation();
  const s = rowStatus(row);
  const st = deskControlState(t, row);
  const chip = <StatusChip status={st.kind} label={st.label} />;
  if (!s.reasonKey) return chip;
  return (
    <Tooltip content={t(s.reasonKey)} focusable>
      {chip}
    </Tooltip>
  );
}

/** The signal bots table of #/bots. */
export function BotsTable({ rows: all, sort, onSort, selected, onSelect }: BotsTableProps) {
  const { t, i18n } = useTranslation();
  const note = useControlNote();
  // A bot deleted with one click leaves the list at once (Undo brings it back).
  const hidden = useHiddenIds();
  const rows = all.filter((r) => !hidden.has(r.id));
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { catalog } = useDeskContext();

  const toggle = (id: string) => {
    if (!onSelect) return;
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    onSelect(next);
  };

  const money = useSignalBotMoney();
  // The TradingView bot's money is a budget plus a max size per alert, not
  // a capital per position: its own table says so.
  const tvOnly = rows.length > 0 && rows.every((r) => r.type === "tradingview" || r.type === "pine");
  const columns: DataColumn<BotRow>[] = [
    ...(onSelect
      ? [
          {
            id: "select",
            header: "",
            width: "1%",
            cell: (row: BotRow) => (
              <input
                type="checkbox"
                aria-label={t("botsList.selectRow", { name: botRowName(t, row) })}
                checked={selected?.has(row.id) ?? false}
                onChange={() => toggle(row.id)}
              />
            ),
          },
        ]
      : []),
    {
      id: "name",
      header: t("table.name"),
      keep: true,
      cell: (row) => (
        <span className="ae-namecell">
          <Link to={`/bots/${row.id}`} className="ae-link ae-namecell__name" title={botRowName(t, row)}>
            {botRowName(t, row)}
          </Link>
          {row.live ? <LiveChip /> : row.config ? <PaperChip /> : null}
        </span>
      ),
    },
    { id: "type", header: t("table.type"), priority: 3, cell: (row) => t(`botsList.type.${row.type}`) },
    { id: "market", header: t("table.market"), priority: 2, cell: (row) => t(`filters.market.${row.market}`) },
    {
      id: "exchange",
      header: t("table.exchange"),
      priority: 3,
      cell: (row) => (row.exchangeId ? exchangeName(row.exchangeId, catalog.exchanges) : NO_VALUE),
    },
    {
      id: "pairs",
      header: t("table.pairs"),
      priority: 3,
      cell: (row) => (row.config ? (row.symbols.length === 0 ? t("botsList.allPairs") : row.symbols.join(", ")) : NO_VALUE),
    },
    { id: "state", header: t("table.state"), keep: true, cell: (row) => <BotStateChip row={row} /> },
    {
      id: "openPositions",
      header: t("table.openPositions"),
      numeric: true,
      sortable: true,
      priority: 2,
      cell: (row) => row.openPositions,
    },
    ...botMoneyColumns<BotRow>(t, locale, (row) => (row.config ? money(row.kind) : null)),
    {
      id: "capital",
      header: tvOnly ? t("botsTv.budget") : t("table.capital"),
      numeric: true,
      sortable: true,
      priority: 2,
      cell: (row) => (row.capital !== null ? formatUsdt(row.capital, locale) : NO_VALUE),
    },
    {
      id: "maxPositions",
      header: t("table.maxPositions"),
      numeric: true,
      sortable: true,
      priority: 3,
      cell: (row) => row.maxPositions ?? NO_VALUE,
    },
    ...(tvOnly
      ? [
          {
            id: "maxSize",
            header: rows.every((r) => r.type === "pine") ? t("botsPine.maxSize") : t("botsTv.maxSize"),
            numeric: true,
            detailOnly: true,
            cell: (row: BotRow) => (row.maxSizeUsdt !== null ? formatUsdt(row.maxSizeUsdt, locale) : NO_VALUE),
          },
        ]
      : []),
  ];

  const onSortColumn = onSort
    ? (id: string) => {
        if (!SORT_KEYS.includes(id as SortKey)) return;
        const key = id as SortKey;
        const on = sort?.key === key;
        onSort(on ? (sort?.dir === "desc" ? { key, dir: "asc" } : null) : { key, dir: "desc" });
      }
    : undefined;

  return (
    <DataTable
      label={t(tvOnly ? `botsList.type.${rows[0].type}` : "nav.signalBots")}
      columns={columns}
      rows={rows}
      rowKey={(row) => row.id}
      isSelected={selected ? (row) => selected.has(row.id) : undefined}
      sort={sort ? { id: sort.key, dir: sort.dir } : null}
      onSort={onSortColumn}
      rowNote={(row) => note(row.id)?.node ?? null}
      rowTone={(row) => (note(row.id)?.danger ? "danger" : undefined)}
      // The name links to the bot; the row keeps the same controls as the bot's page.
      actions={(row) => <DeskBotControls row={row} size="xs" showState={false} />}
    />
  );
}

export function sortRows(rows: BotRow[], sort: SortState | null): BotRow[] {
  if (!sort) return rows;
  const val = (r: BotRow) => (sort.key === "openPositions" ? r.openPositions : sort.key === "capital" ? r.capital ?? -1 : r.maxPositions ?? -1);
  return [...rows].sort((a, b) => (sort.dir === "desc" ? val(b) - val(a) : val(a) - val(b)));
}
