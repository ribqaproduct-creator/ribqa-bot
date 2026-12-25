import { useState } from "react";
import { useTranslation } from "react-i18next";
import { BotsSummary } from "./BotsSummary";
import { useDeskContext } from "@/app/DeskProvider";
import { navigate } from "@/app/router/router";
import { Button } from "@/components/ui/Button/Button";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";
import { PageShell } from "@/components/ui/PageShell/PageShell";
import { FactList, Panel } from "@/components/ui/Panel/Panel";
import { localeForLanguage } from "@/i18n";
import { formatSignedUsdt, formatUsdt, NO_VALUE, pnlToneAttr } from "@/lib/format";
import { isActive, strategyExportCsv, type StrategyKind } from "@/lib/ipc/strategy/strategy";
import { strategyErrorText } from "@/lib/strategyText";
import { SkeletonRows } from "./SkeletonRows";
import { StrategyBotsTable } from "./strategy/StrategyBotsTable";
import { StrategyRiskPanel } from "./strategy/StrategyRiskPanel";
import { useStrategyLive } from "./strategy/useStrategyLive";
import { strategyBotMoney, totalOf, withTag } from "./botMoney";
import { useStrategyControls } from "./strategy/StrategyControls";
import { MarketTrendPanel } from "@/components/Desk/MarketTrend";
import { MODE_LINE_KEY } from "./BotNewPage";

/**
 * #/bots/dca and #/bots/grid. PAPER ONLY. Rows come from Rust's
 * strategy_list; every number is the engine's own accounting.
 */
export function StrategyBotsPage({ kind }: { kind: StrategyKind }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { strategy } = useDeskContext();
  const controls = useStrategyControls();
  const [exported, setExported] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  const newPath = `/bots/${kind}/new`;
  const rows = strategy.bots?.filter((b) => b.kind === kind) ?? null;

  const exportCsv = async () => {
    try {
      const p = await strategyExportCsv();
      setExported(`${p.cyclesPath} · ${p.fillsPath}`);
      setExportError(null);
    } catch (e) {
      setExportError(strategyErrorText(t, String(e)));
    }
  };

  // Real and simulated results apart: a Live bot counts with its real money,
  // never with the full-size simulation its cycles are decided on.
  const { liveIds, viewFor } = useStrategyLive();
  const live = rows?.filter((b) => liveIds.has(b.id)) ?? [];
  const paper = rows?.filter((b) => !liveIds.has(b.id)) ?? [];
  const realTotal = live.reduce((s, b) => s + (totalOf(strategyBotMoney(b, viewFor(b.id))) ?? 0), 0);
  const paperTotal = paper.reduce((s, b) => s + (b.equity - b.budget), 0);
  const right = (
    <>
      <MarketTrendPanel />
      <Panel title={t(`botsList.${kind}.facts`)}>
        <FactList
          rows={[
            { label: t("botsList.totals.bots"), value: rows ? rows.length : NO_VALUE },
            { label: t("botsList.totals.running"), value: rows ? rows.filter(isActive).length : NO_VALUE },
            { label: t("strategy.list.openCycles"), value: rows ? rows.filter((b) => b.openCycle).length : NO_VALUE },
            { label: t("strategy.list.budgetTotal"), value: rows ? formatUsdt(rows.reduce((s, b) => s + b.budget, 0), locale) : NO_VALUE },
            ...(live.length > 0
              ? [
                  {
                    label: withTag(t("dashboard.col.totalClosedOpen"), t("strategy.col.realTag")),
                    value: formatSignedUsdt(realTotal, locale),
                    tone: pnlToneAttr(realTotal),
                  },
                ]
              : []),
            ...(live.length === 0 || paper.length > 0
              ? [
                  {
                    label: live.length > 0 ? withTag(t("dashboard.col.totalClosedOpen"), t("strategy.col.paperTag")) : t("dashboard.col.totalClosedOpen"),
                    value: rows ? formatSignedUsdt(paperTotal, locale) : NO_VALUE,
                    tone: rows ? pnlToneAttr(paperTotal) : undefined,
                  },
                ]
              : []),
            { label: t("botsList.liveOrders"), value: t(MODE_LINE_KEY) },
          ]}
        />
      </Panel>
      <StrategyRiskPanel />
    </>
  );

  return (
    <PageShell
      title={t(kind === "dca" ? "nav.dcaBots" : "nav.gridBots")}
      crumbs={[{ label: t("nav.groups.bots"), to: "/bots" }]}
      secondary={
        <>
          <Button variant="secondary" size="sm" onClick={() => navigate(`/presets?type=${kind}`)}>
            {t(`botsList.${kind}.presets`)}
          </Button>
          {rows && rows.length > 0 ? (
            <Button variant="secondary" size="sm" onClick={() => void exportCsv()}>
              {t("pnl.exportCsv")}
            </Button>
          ) : null}
        </>
      }
      primary={
        <Button size="sm" onClick={() => navigate(newPath)}>
          {t(`botsList.${kind}.new`)}
        </Button>
      }
      right={right}
    >
      {strategy.loadError ? (
        <p className="ae-banner" data-tone="danger" role="alert">
          {strategyErrorText(t, strategy.loadError)}
        </p>
      ) : null}
      <BotsSummary scope={kind} />
      {rows === null ? (
        strategy.loadError ? null : <SkeletonRows rows={4} />
      ) : rows.length === 0 ? (
        <EmptyState
          title={t(`botsList.${kind}.empty`)}
          detail={t("strategy.live.listLine")}
          actions={
            <Button variant="secondary" size="sm" onClick={() => navigate(`/presets?type=${kind}`)}>
              {t(`botsList.${kind}.presets`)}
            </Button>
          }
        />
      ) : (
        <>
          {exported ? <p className="ae-muted">{t("pnl.exportedTo", { path: exported })}</p> : null}
          {exportError ? <p className="ae-error">{exportError}</p> : null}
          <StrategyBotsTable rows={rows} controls={controls} />
        </>
      )}
      {controls.dialog}
    </PageShell>
  );
}
