import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { Link, navigate, useQueryParam, useRouter } from "@/app/router/router";
import { KEYS_PATH, withQuery } from "@/app/router/routes";
import { AccountPanel } from "@/components/Account/AccountPanel/AccountPanel";
import { LiveChip } from "@/components/ui/Chip/Chip";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";
import { FilterGroup, listParam, SearchField } from "@/components/ui/FilterPanel/FilterPanel";
import { PageShell } from "@/components/ui/PageShell/PageShell";
import { LiveUnreadableNotice } from "@/components/LiveMode/DataNotices";
import { FactList, Panel } from "@/components/ui/Panel/Panel";
import { Section } from "@/components/ui/Section/Section";
import { Tabs } from "@/components/ui/Tabs/Tabs";
import { Button } from "@/components/ui/Button/Button";
import { AnimatedNumber } from "@/components/ui/AnimatedNumber/AnimatedNumber";
import { localeForLanguage } from "@/i18n";
import { formatPercent, formatPnl, formatUsdt, NO_VALUE, pnlToneAttr } from "@/lib/format";
import { ALL_KINDS } from "@/lib/ipc/bot/bot";
import { useArrivals } from "@/lib/motionHooks";
import { closedCycleLine, closedToday, closedTodayParts } from "@/lib/cycleResult";
import { marksByPosition, openPnl } from "@/lib/positionMarks";
import { SkeletonRows } from "@/pages/Bots/SkeletonRows";
import { NewTradeForm, NewTradePreview, useNewTrade } from "./NewTrade";
import { PaperCloseAll } from "./PaperCloseAll";
import { PositionsTable } from "./PositionsTable";
import { StrategyCyclesTable } from "./StrategyCyclesTable";
import { ExchangeOrders } from "./ExchangeOrders";
import { StrategyLivePositions, strategyLiveRows } from "./StrategyLivePositions";
import { useStrategyLive } from "@/pages/Bots/strategy/useStrategyLive";
import "./Positions.css";

const KINDS = ALL_KINDS;

/**
 * #/positions: everything open, paper and real strictly apart. The real
 * exchange account (and its real close orders) lives only on the Exchange
 * tab, inside a red zone; the Paper tab never shows a real-order control.
 */
export function PositionsPage() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { desk, risk, strategy } = useDeskContext();
  const [tabParam, setTab] = useQueryParam("tab");
  const tab = tabParam === "exchange" ? "exchange" : "paper";
  const { route } = useRouter();
  const kind = listParam(route.query.get("kind"));
  const side = listParam(route.query.get("side"));
  const sym = route.query.get("q") ?? "";
  // "New trade" open: its terms take the left panel, its preview the center.
  const newTrade = tab === "paper" && route.query.get("new") === "1";
  const set = (patch: Record<string, string>) =>
    navigate(
      withQuery("/positions", {
        tab: tab === "exchange" ? "exchange" : "",
        kind: kind.join(","),
        side: side.join(","),
        q: sym,
        new: newTrade ? "1" : "",
        ...patch,
      }),
      { replace: true },
    );
  const trade = useNewTrade(desk.status, newTrade);

  // Paper only: a LIVE bot's positions are real and show on the Exchange tab.
  const all = desk.status.openPositions.filter((p) => !p.live);
  const livePositions = desk.status.openPositions.filter((p) => p.live);
  // Live DCA / Grid bots holding a real position (their mirror's last read).
  const { views: liveViews, liveIds: strategyLiveIds } = useStrategyLive();
  const strategyLive = strategyLiveRows(liveViews, strategy.bots);
  const rows = all.filter(
    (p) =>
      (!kind.length || kind.includes(p.botKind)) &&
      (!side.length || side.includes(p.direction)) &&
      (!sym || p.symbol.toLowerCase().includes(sym.trim().toLowerCase())),
  );
  // DCA / Grid bots holding a cycle (paper only). The bot filter names signal
  // bot kinds, so a set bot filter leaves these out.
  const needle = sym.trim().toLowerCase();
  const cycleBots = (strategy.bots ?? []).filter(
    (b) =>
      b.openCycle !== null &&
      !kind.length &&
      (!side.length || side.includes(b.side)) &&
      (!needle || b.symbol.toLowerCase().includes(needle) || b.name.toLowerCase().includes(needle)),
  );
  // A position or cycle that opened since the page loaded slides into its
  // table. Keys come from the unfiltered desk, so a filter is never an event.
  const freshPositions = useArrivals(desk.loaded ? desk.status.openPositions.map((p) => `${p.botKind}:${p.signalId}`) : null);
  const cycleKey = (b: { id: string; openCycle: { openedAt: number } | null }) => `${b.id}${b.openCycle?.openedAt ?? ""}`;
  const freshCycleKeys = useArrivals(strategy.bots ? strategy.bots.filter((b) => b.openCycle !== null).map(cycleKey) : null);
  const freshCycles = new Set((strategy.bots ?? []).filter((b) => freshCycleKeys.has(cycleKey(b))).map((b) => b.id));
  const notional = rows.reduce((n, p) => n + (p.notionalUsdt > 0 ? p.notionalUsdt : 0), 0);
  const capital = rows.reduce((n, p) => n + p.capital, 0);
  const balance = risk.state?.balance ?? null;
  const open = openPnl(rows, marksByPosition(desk.status));
  // Paper money only, like the Dashboard: a Live bot's cycle is simulated at
  // full size here, and its real P&L is on the Exchange tab (counted once).
  const paperCycleBots = cycleBots.filter((b) => !strategyLiveIds.has(b.id));
  const cyclesPnl = paperCycleBots.reduce((n, b) => n + (b.openCycle?.unrealizedQuote ?? 0), 0);
  // A cycle that closes leaves the table: what closed today, and the newest
  // one's result, stay under it (owner's testnet, 14 Dec 2026). Paper and
  // Live apart; a Live cycle counts with its real result only.
  const today = closedToday(strategy.pnl?.recent, liveViews, strategyLiveIds);
  const todayParts = closedTodayParts(t, locale, today);
  const latest = today.latest;
  const latestBot = latest
    ? (strategy.bots?.find((b) => b.id === latest.botId)?.name ??
      strategy.pnl?.recent.find((r) => r.botId === latest.botId)?.botName ??
      latest.botId)
    : null;
  const pnlRow = (label: string, v: number | null) => ({
    label,
    // Counts to the new figure when a mark or a fill moves it.
    value: v === null ? NO_VALUE : <AnimatedNumber value={v} format={(n) => formatPnl(n, locale).text} />,
    tone: v === null ? undefined : (pnlToneAttr(v) as "up" | "down" | undefined),
  });

  const paperLeft = (
    <>
      <SearchField label={t("filters.symbol")} value={sym} onChange={(v) => set({ q: v })} />
      <FilterGroup
        label={t("filters.bot")}
        options={KINDS.map((k) => ({ value: k, label: t(`bots.kind.${k}`), count: all.filter((p) => p.botKind === k).length }))}
        selected={kind}
        onChange={(v) => set({ kind: v.join(",") })}
      />
      <FilterGroup
        label={t("filters.direction")}
        options={(["long", "short"] as const).map((d) => ({ value: d, label: t(`signalDesk.direction.${d}`) }))}
        selected={side}
        onChange={(v) => set({ side: v.join(",") })}
      />
    </>
  );

  const paperRight = (
    <Panel title={t("positions.totals")}>
      <FactList
        rows={[
          { label: t("table.openPositions"), value: rows.length },
          { label: t("positions.strategyCycles"), value: strategy.bots === null ? NO_VALUE : cycleBots.length },
          pnlRow(t("positions.openPnlPositions"), open.priced > 0 ? open.pnlUsdt : rows.length ? null : 0),
          pnlRow(t("positions.openPnlCycles"), paperCycleBots.length ? cyclesPnl : 0),
          pnlRow(t("positions.openPnlTotal"), open.priced < open.open ? null : open.pnlUsdt + cyclesPnl),
          { label: t("positions.notional"), value: formatUsdt(notional, locale, 0) },
          { label: t("positions.capitalInUse"), value: formatUsdt(capital, locale) },
          {
            label: t("positions.exposure"),
            value: balance ? formatPercent((capital / balance) * 100, locale, 1) : NO_VALUE,
          },
        ]}
      />
      <p className="ae-subtle">
        {open.priced < open.open ? `${t("positions.pricedOf", { priced: open.priced, open: open.open })} ` : ""}
        {t("positions.mark.pnlTip")}
        {paperCycleBots.length < cycleBots.length ? ` ${t("positions.liveCyclesApart")}` : ""}
      </p>
    </Panel>
  );

  return (
    <PageShell
      title={t("nav.positions")}
      crumbs={[{ label: t("nav.groups.portfolio") }]}
      left={tab === "paper" ? (newTrade ? <NewTradeForm ctl={trade} status={desk.status} /> : paperLeft) : undefined}
      leftLabel={tab === "paper" && newTrade ? t("positions.newTrade.title") : undefined}
      leftOpen={tab === "paper" && newTrade}
      right={tab === "paper" ? paperRight : undefined}
    >
      <LiveUnreadableNotice />
      <Tabs
        label={t("nav.positions")}
        value={tab}
        onChange={(v) => setTab(v === "paper" ? null : v)}
        tabs={[
          { id: "paper", label: t("positions.tabPaper") },
          {
            id: "exchange",
            label: (
              <span className="ae-postab">
                {t("table.exchange")}
                <LiveChip />
              </span>
            ),
          },
        ]}
      >
        {tab === "paper" ? (
          !desk.loaded ? (
            <SkeletonRows rows={4} />
          ) : (
            <>
              <div className="ae-toolbar ae-positions__emergency">
                {/* New trade opens on a saved Futures or Spot bot's book; a desk
                    without one (signal bots were retired) has no New trade. */}
                {newTrade || (desk.status.futures === null && desk.status.spot === null) ? null : (
                  <Button variant="secondary" size="sm" onClick={() => set({ new: "1" })}>
                    {t("positions.newTrade.button")}
                  </Button>
                )}
                <PaperCloseAll />
              </div>
              {newTrade ? <NewTradePreview ctl={trade} status={desk.status} onClose={() => set({ new: "" })} /> : null}
              <Section title={t("table.openPositions")} count={rows.length}>
                <PositionsTable positions={rows} showBot onClose={desk.closePosition} fresh={freshPositions} />
              </Section>
              <Section title={t("positions.strategyCycles")} count={strategy.bots === null ? undefined : cycleBots.length}>
                {strategy.bots === null ? <SkeletonRows rows={2} /> : <StrategyCyclesTable bots={cycleBots} fresh={freshCycles} />}
                {todayParts.length > 0 ? (
                  <div className="ae-closedtoday" data-testid="closed-today">
                    <p>
                      <span className="ae-closedtoday__title">{t("strategy.closed.todayTitle")}</span> {todayParts.join(" · ")}{" "}
                      <Link to="/history" className="ae-link">
                        {t("nav.history")}
                      </Link>
                    </p>
                    {latest && latestBot ? (
                      <p className="ae-subtle">{t("strategy.closed.latest", { bot: latestBot, line: closedCycleLine(t, locale, latest.facts, latest.real) })}</p>
                    ) : null}
                  </div>
                ) : null}
              </Section>
            </>
          )
        ) : (
          <>
            {/* The bots' own real positions with their levels and exchange
                orders; the account below is the exchange's raw view. */}
            <Section title={t("positions.liveBotPositions")} count={livePositions.length + strategyLive.length}>
              {strategyLive.length > 0 ? <StrategyLivePositions rows={strategyLive} /> : null}
              {livePositions.length > 0 || strategyLive.length === 0 ? (
                <PositionsTable positions={livePositions} showBot emptyKey="positions.noLiveBot" onClose={desk.closePosition} fresh={freshPositions} />
              ) : null}
            </Section>
            <ExchangeAccounts />
          </>
        )}
      </Tabs>
    </PageShell>
  );
}

function ExchangeAccounts() {
  const { t } = useTranslation();
  const { accountExchanges } = useDeskContext();
  return accountExchanges.length === 0 ? (
    <EmptyState
      title={t("positions.noKey")}
      actions={
        <Link to={KEYS_PATH} className="ae-link">
          {t("settings.tabs.keys")}
        </Link>
      }
    />
  ) : (
    <Panel tone="live" title={t("positions.realZone")}>
      {accountExchanges.map((id) => (
        <div key={id}>
          <AccountPanel exchangeId={id} />
          {id === "binance" ? (
            <ExchangeOrders exchangeId={id} />
          ) : (
            <p className="ae-subtle">{t("positions.orders.binanceOnly")}</p>
          )}
        </div>
      ))}
    </Panel>
  );
}
