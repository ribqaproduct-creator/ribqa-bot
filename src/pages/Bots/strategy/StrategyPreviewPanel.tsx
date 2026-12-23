import { DataTable } from "@/components/ui/DataTable/DataTable";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { FactList, Panel, type Fact } from "@/components/ui/Panel/Panel";
import { localeForLanguage } from "@/i18n";
import { formatNumber, formatPrice } from "@/lib/format";
import type { PreviewDto, StrategyConfig } from "@/lib/ipc/strategy/strategy";
import { configErrorText, strategyErrorText } from "@/lib/strategyText";
import { StopPlanNote } from "./stopPlanLine";

interface Props {
  preview: PreviewDto | null;
  /** Raw error of the preview call (no price, …). */
  error: string | null;
  cfg: StrategyConfig;
  /** Strategy budget still free under the cap (this bot's own reservation added back), or null. */
  available: number | null;
  /**
   * The form's minimum budget (FormPreview.minBudget: the symbol's own
   * smallest order, as the Budget field hint shows it); null while unknown.
   */
  minBudget: number | null;
  /** Backtest page: no budget-cap check, and funding is not part of the history source. */
  backtest?: boolean;
}

const pct = (frac: number, locale: string) => `${formatNumber(frac * 100, locale, { maximumFractionDigits: 3 })}%`;

const usdtText = (v: number, locale: string) => `${formatNumber(v, locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} USDT`;

/** The "Worst case" row of a DCA bot, as Rust computed it; null for a grid (its preview has no such figure). */
export function worstCaseFact(t: TFunction, preview: PreviewDto, locale: string): Fact | null {
  const dca = preview.dca;
  if (!dca) return null;
  return {
    label: t("strategy.preview.worstLoss"),
    value: dca.worstLossQuote === null ? t("strategy.preview.worstOpen") : `${usdtText(dca.worstLossQuote, locale)} · ${t(`strategy.preview.basis.${dca.worstLossBasis}`)}`,
    tone: dca.worstLossQuote === null ? "warn" : "down",
  };
}

/**
 * The derived summary Rust serves for the form (strategy_preview): ladder or
 * grid levels, capital, liquidation, worst case, warnings, fees. Rendered as
 * served; nothing here is recomputed in TypeScript except the budget check.
 */
export function StrategyPreviewPanel({ preview, error, cfg, available, minBudget, backtest }: Props) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const usdt = (v: number) => usdtText(v, locale);
  const px = (v: number | null | undefined) => (v === null || v === undefined ? "—" : formatPrice(v, locale));

  if (!preview) {
    return (
      <Panel title={t("strategy.preview.title")}>
        {error ? <p className="ae-error">{strategyErrorText(t, error)}</p> : <p className="ae-subtle">{t("workspace.loading")}</p>}
      </Panel>
    );
  }

  const worst = worstCaseFact(t, preview, locale);
  const budgetOk = available === null || cfg.budget <= available + 1e-9;
  const head: Fact[] = [
    { label: t("strategy.preview.referencePrice"), value: px(preview.referencePrice) },
    { label: t("strategy.preview.requiredCapital"), value: usdt(preview.requiredCapital) },
    { label: t("strategy.field.budget"), value: usdt(cfg.budget) },
  ];
  if (minBudget !== null) {
    // The Budget field's own figure (symbol minimum included). Below it an
    // order falls under the smallest order the symbol takes; above what is
    // free under the cap, the bot cannot start without the Risk page.
    const short = cfg.budget < minBudget - 1e-9 || (!backtest && available !== null && minBudget > available + 1e-9);
    head.push({ label: t("strategy.preview.minBudget"), value: usdt(minBudget), tone: short ? "danger" : undefined });
  } else if (preview.minBudget !== null) {
    // Still being read: no figure rather than the flat 5 USDT one.
    head.push({ label: t("strategy.preview.minBudget"), value: "—" });
  }
  if (!backtest) {
    head.push({
      label: t("strategy.preview.budgetCheck"),
      value:
        available === null
          ? "—"
          : budgetOk
            ? t("strategy.preview.budgetFits", { available: usdt(available) })
            : t("strategy.preview.budgetExceeds", { need: usdt(cfg.budget), available: usdt(Math.max(0, available)) }),
      tone: budgetOk ? undefined : "danger",
    });
  }

  const c = preview.costs;
  const fees: Fact[] = [
    { label: t("strategy.preview.makerFee"), value: pct(c.maker, locale) },
    { label: t("strategy.preview.takerFee"), value: pct(c.taker, locale) },
    { label: t("strategy.preview.slippage"), value: pct(c.slippage, locale) },
    {
      label: t("strategy.preview.funding"),
      // Backtests charge historical funding too (8 Dec 2026).
      value: t(!c.funding ? "strategy.preview.fundingNone" : "strategy.preview.fundingCharged"),
    },
  ];

  return (
    <>
      <Panel title={t("strategy.preview.title")}>
        {preview.error ? (
          <p className="ae-error" role="alert">
            {configErrorText(t, preview.error.code, minBudget, locale)}
          </p>
        ) : null}
        {preview.warnings.length > 0 ? (
          <ul className="ae-sform__warnings">
            {preview.warnings.map((w) => (
              <li key={w}>{t(`strategy.warnings.${w}`, { defaultValue: w })}</li>
            ))}
          </ul>
        ) : null}
        <FactList rows={head} />
        {preview.stopPlan ? <StopPlanNote t={t} plan={preview.stopPlan} kind={preview.kind} short={cfg.side === "short"} locale={locale} /> : null}
        {preview.liveCostError && !backtest ? (
          <p className="ae-banner" data-tone="warn">
            {t("strategy.preview.liveRefuses", { reason: strategyErrorText(t, preview.liveCostError) })}
          </p>
        ) : null}
      </Panel>

      {preview.dca ? (
        <Panel title={t("strategy.preview.ladder")}>
          <FactList
            rows={[
              { label: t("strategy.preview.coverage"), value: `${formatNumber(preview.dca.maxCoveragePct, locale, { maximumFractionDigits: 2 })}%` },
              { label: t("strategy.preview.lastSoPrice"), value: px(preview.dca.lastSoPrice) },
              { label: t("strategy.preview.totalNotional"), value: usdt(preview.dca.totalNotional) },
              {
                label: t("strategy.preview.tpNet"),
                value: `${formatNumber(preview.dca.tpNetPct, locale, { maximumFractionDigits: 3 })}%`,
                info: t("strategy.preview.tpNetInfo", { min: formatNumber(preview.dca.minTpPct, locale, { maximumFractionDigits: 2 }) }),
                tone: preview.dca.tpNetPct < preview.dca.minTpPct / 2 - 1e-9 ? "danger" : undefined,
              },
              {
                label: t("strategy.preview.tpNetLive"),
                value: `${formatNumber(preview.dca.tpNetLivePct, locale, { maximumFractionDigits: 3 })}%`,
                info: t("strategy.preview.tpNetLiveInfo", { min: formatNumber(preview.dca.liveMinTpPct, locale, { maximumFractionDigits: 2 }) }),
                tone: preview.liveCostError ? "warn" : undefined,
              },
              { label: t("strategy.preview.liqPrice"), value: preview.dca.liqPrice === null ? t("strategy.preview.noLiqAt", { leverage: cfg.leverage }) : px(preview.dca.liqPrice), tone: preview.dca.liqPrice !== null ? "warn" : undefined },
              ...(preview.dca.liqDistancePct !== null
                ? [{ label: t("strategy.preview.liqDistance"), value: `${formatNumber(preview.dca.liqDistancePct, locale, { maximumFractionDigits: 2 })}%` }]
                : []),
              ...(worst ? [worst] : []),
            ]}
          />
        </Panel>
      ) : null}

      {preview.grid ? (
        <Panel title={t("strategy.preview.grid")}>
          <FactList
            rows={[
              { label: t("strategy.preview.range"), value: `${px(preview.grid.lower)} – ${px(preview.grid.upper)}` },
              {
                label: t("strategy.preview.profitPerGrid"),
                value: `${formatNumber(preview.grid.profitPerGridMinPct, locale, { maximumFractionDigits: 3 })}% – ${formatNumber(preview.grid.profitPerGridMaxPct, locale, { maximumFractionDigits: 3 })}%`,
                tone:
                  preview.grid.profitPerGridMinPct < preview.grid.minNetPerGridPct - 1e-9
                    ? "danger"
                    : preview.grid.profitPerGridMinPct < 0.3
                      ? "warn"
                      : undefined,
              },
              {
                label: t("strategy.preview.minNetPerGrid"),
                value: `${formatNumber(preview.grid.minNetPerGridPct, locale, { maximumFractionDigits: 3 })}%`,
                info: t("strategy.preview.minNetPerGridInfo"),
              },
              {
                label: t("strategy.preview.profitPerGridLive"),
                value: `${formatNumber(preview.grid.profitPerGridLiveMinPct, locale, { maximumFractionDigits: 3 })}% – ${formatNumber(preview.grid.profitPerGridLiveMaxPct, locale, { maximumFractionDigits: 3 })}%`,
                info: t("strategy.preview.profitPerGridLiveInfo", { min: formatNumber(preview.grid.liveMinNetPerGridPct, locale, { maximumFractionDigits: 2 }) }),
                tone: preview.liveCostError ? "warn" : undefined,
              },
              { label: t("strategy.preview.ordersNow"), value: t("strategy.preview.buySell", { buy: preview.grid.buyOrders, sell: preview.grid.sellOrders }) },
              { label: t("strategy.preview.qtyPerLevel"), value: formatNumber(preview.grid.qtyPerLevel, locale, { maximumSignificantDigits: 6 }) },
              {
                label: t("strategy.preview.initialBase"),
                value:
                  preview.grid.initialBaseQty > 0
                    ? `${formatNumber(preview.grid.initialBaseQty, locale, { maximumSignificantDigits: 6 })} · ${usdt(preview.grid.initialQuote)}`
                    : "—",
              },
              // Rule L's stop follows the inventory's average entry (see the
              // stop line above), so the band row shows only a band.
              ...(preview.stopPlan && preview.grid.stopLower === null && preview.grid.stopUpper === null ? [] : [{
                label: t("strategy.preview.stopBand"),
                value:
                  preview.grid.stopLower === null && preview.grid.stopUpper === null
                    ? t("strategy.preview.noStop")
                    : `${px(preview.grid.stopLower)} / ${px(preview.grid.stopUpper)}`,
                tone: preview.grid.stopLower === null && preview.grid.stopUpper === null ? ("warn" as const) : undefined,
              }]),
              {
                label: t("strategy.preview.liqBand"),
                value:
                  preview.grid.liqPriceBottom === null && preview.grid.liqPriceTop === null
                    ? t("strategy.preview.noLiqAt", { leverage: cfg.leverage })
                    : `${px(preview.grid.liqPriceBottom)} / ${px(preview.grid.liqPriceTop)}`,
                tone: preview.grid.liqPriceBottom !== null || preview.grid.liqPriceTop !== null ? "warn" : undefined,
              },
            ]}
          />
        </Panel>
      ) : null}

      <Panel title={t("strategy.preview.costs")}>
        <FactList rows={fees} />
      </Panel>
    </>
  );
}

/**
 * The ladder (DCA) or level table (Grid) of the Rust preview, for the center
 * column: the summary rail is too narrow for six numeric columns.
 */
export function StrategyLevelsTable({ preview }: { preview: PreviewDto | null }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const px = (v: number | null | undefined) => (v === null || v === undefined ? "—" : formatPrice(v, locale));
  if (!preview) return null;
  if (preview.dca) {
    const withLiq = preview.dca.rungs.some((r) => r.liqPrice !== null);
    return (
      <Panel title={t("strategy.preview.ladder")}>
        <DataTable
          label={t("strategy.preview.ladder")}
          bare
          compact
          rows={preview.dca.rungs}
          rowKey={(r) => String(r.index)}
          columns={[
            { id: "rung", header: "#", keep: true, cell: (r) => (r.index === 0 ? t("strategy.preview.base") : `SO${r.index}`) },
            { id: "dev", header: t("strategy.preview.deviation"), numeric: true, priority: 2, cell: (r) => `${formatNumber(r.deviationPct, locale, { maximumFractionDigits: 2 })}%` },
            { id: "price", header: t("table.price"), numeric: true, cell: (r) => px(r.price) },
            { id: "notional", header: t("table.notional"), numeric: true, cell: (r) => formatNumber(r.notional, locale, { maximumFractionDigits: 2 }) },
            { id: "avg", header: t("strategy.preview.avgEntry"), numeric: true, priority: 3, cell: (r) => px(r.avgEntry) },
            { id: "tp", header: t("strategy.preview.tpPrice"), numeric: true, priority: 2, cell: (r) => px(r.tpPrice) },
            ...(withLiq
              ? [{ id: "liq", header: t("strategy.preview.liqPrice"), numeric: true, priority: 3 as const, cell: (r: (typeof preview.dca.rungs)[number]) => px(r.liqPrice) }]
              : []),
          ]}
        />
      </Panel>
    );
  }
  if (preview.grid) {
    return (
      <Panel title={t("strategy.preview.grid")}>
        <DataTable
          label={t("strategy.preview.grid")}
          bare
          compact
          rows={[...preview.grid.levels].reverse()}
          rowKey={(l) => String(l.index)}
          columns={[
            { id: "level", header: "#", keep: true, cell: (l) => String(l.index) },
            { id: "price", header: t("table.price"), numeric: true, cell: (l) => px(l.price) },
            {
              id: "side",
              header: t("table.side"),
              cell: (l) => t(`strategy.preview.levelSide.${l.side}`),
              tone: (l) => (l.side === "buy" ? "up" : l.side === "sell" ? "down" : "muted"),
            },
            { id: "notional", header: t("table.notional"), numeric: true, cell: (l) => formatNumber(l.notional, locale, { maximumFractionDigits: 2 }) },
          ]}
        />
      </Panel>
    );
  }
  return null;
}
