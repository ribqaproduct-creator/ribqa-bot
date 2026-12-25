import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { BotsSummary } from "./BotsSummary";
import { useDeskContext } from "@/app/DeskProvider";
import { Link, navigate, useRouter } from "@/app/router/router";
import { withQuery } from "@/app/router/routes";
import { Button } from "@/components/ui/Button/Button";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";
import { FilterGroup, listParam, SearchField } from "@/components/ui/FilterPanel/FilterPanel";
import { PageShell } from "@/components/ui/PageShell/PageShell";
import { FactList, Panel } from "@/components/ui/Panel/Panel";
import { Section } from "@/components/ui/Section/Section";
import { localeForLanguage } from "@/i18n";
import { formatUsdt, NO_VALUE } from "@/lib/format";
import { useHiddenIds } from "@/lib/softDelete";
import { exchangeName } from "@/lib/ipc/exchange/exchange";
import { runStateText } from "@/lib/strategyText";
import { allBotRows, botRowName, deletableRows, signalCapitalAllocated, type BotRow, type BotType } from "./botRows";
import { BotsTable, sortRows, type SortState } from "./BotsTable";
import { ALWAYS_SHOWN_STATES, STATE_KEYS, deskStateKey, needsAttention, stateKeyLabel, strategyStateKey } from "./botStateKey";
import { runDeskAction } from "./signal/DeskBotControls";
import { SkeletonRows } from "./SkeletonRows";
import type { StrategyBotView } from "@/lib/ipc/strategy/strategy";
import { StrategyBotsTable } from "./strategy/StrategyBotsTable";
import { useStrategyControls } from "./strategy/StrategyControls";
import { useStrategyLive } from "@/pages/Bots/strategy/useStrategyLive";
import { MarketTrendPanel } from "@/components/Desk/MarketTrend";

const SORT_KEY = "aleph-edge-bots-sort";
/** "Hide retired bots" on All bots, remembered on this device. */
export const HIDE_RETIRED_KEY = "aleph-edge-bots-hide-retired";

export function readHideRetired(): boolean {
  try {
    return localStorage.getItem(HIDE_RETIRED_KEY) === "1";
  } catch {
    return false;
  }
}

function readSort(): SortState | null {
  try {
    const raw = localStorage.getItem(SORT_KEY);
    return raw ? (JSON.parse(raw) as SortState) : null;
  } catch {
    return null;
  }
}

const TYPES: BotType[] = ["signal", "tradingview", "pine", "dca", "grid"];
/** Bots that trade the user's own rules: one section each, once made. */
const USER_TYPES = ["tradingview", "pine"] as const;

/** #/bots: every bot of every type in one table, filters in the URL. */
export function BotsPage() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { desk, risk, catalog, strategy } = useDeskContext();
  const strategyControls = useStrategyControls();
  const { route } = useRouter();
  const q = route.query;
  const [sort, setSortState] = useState<SortState | null>(readSort);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [hideRetired, setHideRetiredState] = useState(readHideRetired);
  const setHideRetired = (on: boolean) => {
    setHideRetiredState(on);
    try {
      if (on) localStorage.setItem(HIDE_RETIRED_KEY, "1");
      else localStorage.removeItem(HIDE_RETIRED_KEY);
    } catch {
      /* not remembered */
    }
  };

  const setSort = (s: SortState | null) => {
    setSortState(s);
    try {
      if (s) localStorage.setItem(SORT_KEY, JSON.stringify(s));
      else localStorage.removeItem(SORT_KEY);
    } catch {
      /* sort not remembered */
    }
  };

  const filters = {
    q: q.get("q") ?? "",
    type: listParam(q.get("type")),
    state: listParam(q.get("state")),
    market: listParam(q.get("market")),
    mode: listParam(q.get("mode")),
    exchange: listParam(q.get("exchange")),
  };
  const setFilter = (name: keyof typeof filters, value: string | string[]) => {
    const next: Record<string, string> = {};
    for (const [k, v] of Object.entries({ ...filters, [name]: value })) {
      next[k] = Array.isArray(v) ? v.join(",") : v;
    }
    navigate(withQuery("/bots", next), { replace: true });
  };
  const anyFilter = Object.values(filters).some((v) => (Array.isArray(v) ? v.length > 0 : v !== ""));

  const all: BotRow[] = useMemo(
    () => (desk.loaded ? allBotRows(desk.status, risk.state?.maxCapitalQuote ?? null) : []),
    [desk.loaded, desk.status, risk.state?.maxCapitalQuote],
  );
  const rows = sortRows(
    all.filter((r) => {
      if (hideRetired && r.retired) return false;
      const name = botRowName(t, r).toLowerCase();
      const needle = filters.q.trim().toLowerCase();
      if (needle && !name.includes(needle) && !r.symbols.some((s) => s.toLowerCase().includes(needle))) return false;
      if (filters.type.length && !filters.type.includes(r.type)) return false;
      if (filters.state.length && !filters.state.includes(deskStateKey(r))) return false;
      if (filters.market.length && !filters.market.includes(r.market)) return false;
      if (filters.mode.length && !filters.mode.includes(r.live ? "live" : "paper")) return false;
      if (filters.exchange.length && !filters.exchange.includes(r.exchangeId ?? "")) return false;
      return true;
    }),
    sort,
  );
  // DCA / Grid instances under the same filters; a bot on real money is "live".
  const { liveIds: strategyLiveIds, viewFor: strategyLiveFor } = useStrategyLive();
  const strategyAll: StrategyBotView[] = strategy.bots ?? [];
  // The same state key as the row's chip and controls (strategyControlState).
  const strategyState = (b: StrategyBotView) => strategyStateKey(b, strategyLiveFor(b.id));
  const strategyRows = strategyAll.filter((b) => {
    const needle = filters.q.trim().toLowerCase();
    if (needle && !b.name.toLowerCase().includes(needle) && !b.symbol.toLowerCase().includes(needle)) return false;
    if (filters.type.length && !filters.type.includes(b.kind)) return false;
    if (filters.state.length && !filters.state.includes(strategyState(b))) return false;
    if (filters.market.length && !filters.market.includes(b.market)) return false;
    if (filters.mode.length && !filters.mode.includes(strategyLiveIds.has(b.id) ? "live" : "paper")) return false;
    if (filters.exchange.length && !filters.exchange.includes(b.exchangeId)) return false;
    return true;
  });
  const exchanges = [
    ...new Set([...all.map((r) => r.exchangeId), ...strategyAll.map((b) => b.exchangeId)].filter((x): x is string => !!x)),
  ];
  const signalRows = rows.filter((r) => r.type === "signal");
  const runningSelected = rows.filter((r) => selected.has(r.id) && r.running);
  const deletableSelected = deletableRows(rows.filter((r) => selected.has(r.id)));
  const retiredCount = all.filter((r) => r.retired).length;
  // "Select all" sits on the retired bots' section and means its rows only.
  const hidden = useHiddenIds();
  const signalIds = signalRows.map((r) => r.id).filter((id) => !hidden.has(id));
  const allSelected = signalIds.length > 0 && signalIds.every((id) => selected.has(id));
  const toggleSignalRows = () => {
    const next = new Set(selected);
    for (const id of signalIds) {
      if (allSelected) next.delete(id);
      else next.add(id);
    }
    setSelected(next);
  };

  const left = (
    <>
      <SearchField label={t("filters.search")} value={filters.q} onChange={(v) => setFilter("q", v)} />
      <FilterGroup
        label={t("filters.type")}
        options={TYPES.map((v) => ({
          value: v,
          // Signal bots were retired: the option says so, and only shows while such bots exist.
          label: v === "signal" ? `${t("botsList.type.signal")} · ${t("botsList.delete.retired")}` : t(`botsList.type.${v}`),
          count: v === "signal" || v === "tradingview" || v === "pine" ? all.filter((r) => r.type === v).length : strategyAll.filter((b) => b.kind === v).length,
        })).filter((o) => o.value !== "signal" || o.count > 0 || filters.type.includes("signal"))}
        selected={filters.type}
        onChange={(v) => setFilter("type", v)}
      />
      <FilterGroup
        label={t("filters.state")}
        options={STATE_KEYS.map((v) => ({
          value: v,
          label: stateKeyLabel(t, v),
          count: all.filter((r) => deskStateKey(r) === v).length + strategyAll.filter((b) => strategyState(b) === v).length,
        })).filter((o) => ALWAYS_SHOWN_STATES.has(o.value) || o.count > 0 || filters.state.includes(o.value))}
        selected={filters.state}
        onChange={(v) => setFilter("state", v)}
      />
      <FilterGroup
        label={t("filters.marketLabel")}
        options={(["spot", "futures"] as const).map((v) => ({ value: v, label: t(`filters.market.${v}`) }))}
        selected={filters.market}
        onChange={(v) => setFilter("market", v)}
      />
      <FilterGroup
        label={t("filters.mode")}
        options={[
          { value: "paper", label: t("states.paper") },
          { value: "live", label: t("states.live") },
        ]}
        selected={filters.mode}
        onChange={(v) => setFilter("mode", v)}
      />
      {exchanges.length > 0 ? (
        <FilterGroup
          label={t("filters.exchange")}
          options={exchanges.map((v) => ({ value: v, label: exchangeName(v, catalog.exchanges) }))}
          selected={filters.exchange}
          onChange={(v) => setFilter("exchange", v)}
        />
      ) : null}
      {retiredCount > 0 ? (
        <label className="ae-checkline">
          <input type="checkbox" checked={hideRetired} onChange={(e) => setHideRetired(e.target.checked)} />
          {t("botsList.hideRetired", { count: retiredCount })}
        </label>
      ) : null}
      {anyFilter ? (
        <Button variant="ghost" size="sm" onClick={() => navigate("/bots", { replace: true })}>
          {t("states.clearFilters")}
        </Button>
      ) : null}
    </>
  );

  const attention = all.filter((r) => r.state === "stoppedByKillSwitch");
  const strategyAttention = strategyAll.filter((b) => needsAttention(strategyState(b)));
  const right = (
    <>
      <MarketTrendPanel />
      {TYPES.map((type) => {
        if (type === "dca" || type === "grid") {
          const of = strategyAll.filter((b) => b.kind === type);
          return (
            <Panel key={type} title={t(`botsList.type.${type}`)}>
              <FactList
                rows={[
                  { label: t("botsList.totals.bots"), value: strategy.bots ? of.length : NO_VALUE },
                  { label: t("botsList.totals.running"), value: strategy.bots ? of.filter((b) => strategyState(b) === "running").length : NO_VALUE },
                  { label: t("strategy.list.openCycles"), value: strategy.bots ? of.filter((b) => b.openCycle).length : NO_VALUE },
                  { label: t("strategy.list.budgetTotal"), value: formatUsdt(of.reduce((sum, b) => sum + b.budget, 0), locale) },
                ]}
              />
            </Panel>
          );
        }
        const of = all.filter((r) => r.type === type);
        if (of.length === 0) return null;
        const cap = signalCapitalAllocated(of);
        const budget = of.reduce((sum, r) => sum + (r.config?.tv?.budgetUsdt ?? r.config?.pine?.budgetUsdt ?? 0), 0);
        return (
          <Panel key={type} title={t(`botsList.type.${type}`)}>
            <FactList
              rows={[
                { label: t("botsList.totals.bots"), value: of.filter((r) => r.config).length },
                { label: t("botsList.totals.running"), value: of.filter((r) => r.running).length },
                { label: t("table.openPositions"), value: of.reduce((n, r) => n + r.openPositions, 0) },
                type === "signal"
                  ? { label: t("botsList.totals.capitalAllocated"), value: formatUsdt(cap, locale) }
                  : { label: t("botsTv.budget"), value: formatUsdt(budget, locale) },
              ]}
            />
          </Panel>
        );
      })}
      <Panel title={t("botsList.attention")}>
        {attention.length === 0 && strategyAttention.length === 0 ? (
          <p className="ae-subtle">{t("botsList.attentionNone")}</p>
        ) : (
          <ul className="ae-list">
            {attention.map((r) => (
              <li key={r.id}>
                <Link to={`/bots/${r.id}`} className="ae-link">
                  {botRowName(t, r)}
                </Link>
                <span className="ae-error">{t(`botState.${r.state}`)}</span>
              </li>
            ))}
            {strategyAttention.map((b) => (
              <li key={b.id}>
                <Link to={`/bots/${b.id}`} className="ae-link">
                  {b.name}
                </Link>
                <span className="ae-error">{strategyState(b) === "halted" ? stateKeyLabel(t, "halted") : runStateText(t, b)}</span>
              </li>
            ))}
          </ul>
        )}
      </Panel>
    </>
  );

  return (
    <PageShell
      title={t("nav.allBots")}
      crumbs={[{ label: t("nav.groups.bots") }]}
      primary={
        <Button size="sm" onClick={() => navigate("/bots/new")}>
          {t("nav.newBot")}
        </Button>
      }
      left={left}
      right={right}
    >
      <BotsSummary scope="all" />
      {!desk.loaded ? (
        <SkeletonRows rows={6} />
      ) : rows.length === 0 && strategyRows.length === 0 ? (
        anyFilter ? (
          <EmptyState
            title={t("botsList.noMatch")}
            actions={
              <Button variant="secondary" size="sm" onClick={() => navigate("/bots", { replace: true })}>
                {t("states.clearFilters")}
              </Button>
            }
          />
        ) : (
          <EmptyState
            title={t("botsList.noBots")}
            actions={
              <>
                <Button size="sm" onClick={() => navigate("/bots/new")}>
                  {t("nav.newBot")}
                </Button>
                <Button variant="secondary" size="sm" onClick={() => navigate("/presets")}>
                  {t("botsList.browsePresets")}
                </Button>
              </>
            }
          />
        )
      ) : (
        <>
          {selected.size > 0 ? (
            <div className="ae-toolbar">
              <span className="ae-muted">{t("botsList.selectedCount", { count: selected.size })}</span>
              <Button
                variant="secondary"
                size="sm"
                disabled={desk.busy || runningSelected.length === 0}
                disabledReason={runningSelected.length === 0 ? t("botsList.bulkStopNone") : undefined}
                onClick={() => {
                  for (const r of runningSelected) void runDeskAction(t, desk, r, "stop", async () => undefined);
                  setSelected(new Set());
                }}
              >
                {t("botsList.bulkStop", { count: runningSelected.length })}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                disabled={desk.busy || deletableSelected.length === 0}
                disabledReason={deletableSelected.length === 0 ? t("botsList.delete.noneSelected") : undefined}
                // One click, with the Undo bar (no typed DELETE): only the
                // bots that can go now are taken; the button says how many.
                onClick={() => {
                  for (const r of deletableSelected) void runDeskAction(t, desk, r, "delete", async () => undefined);
                  setSelected(new Set());
                }}
              >
                {deletableSelected.some((r) => r.live)
                  ? t("botsList.delete.bulkLive", { count: deletableSelected.length, live: deletableSelected.filter((r) => r.live).length })
                  : t("botsList.delete.bulk", { count: deletableSelected.length })}
              </Button>
            </div>
          ) : null}
          {signalRows.length > 0 ? (
            <Section
              title={t("nav.signalBots")}
              count={signalRows.length}
              aside={
                <label className="ae-checkline">
                  <input
                    type="checkbox"
                    checked={allSelected}
                    onChange={toggleSignalRows}
                  />
                  {t("botsList.selectAll")}
                </label>
              }
            >
              <p className="ae-subtle">{t("signalsRetired.line")}</p>
              <BotsTable rows={signalRows} sort={sort} onSort={setSort} selected={selected} onSelect={setSelected} />
            </Section>
          ) : null}
          {USER_TYPES.map((type) => {
            const of = rows.filter((r) => r.type === type);
            return of.length > 0 ? (
              <Section key={type} title={t(`botsList.type.${type}`)} count={of.length}>
                <BotsTable rows={of} selected={selected} onSelect={setSelected} />
              </Section>
            ) : null;
          })}
          {strategyRows.length > 0 ? (
            <Section title={t("strategy.list.section")} count={strategyRows.length}>
              <StrategyBotsTable rows={strategyRows} controls={strategyControls} showType />
            </Section>
          ) : null}
        </>
      )}
      {strategyControls.dialog}
    </PageShell>
  );
}
