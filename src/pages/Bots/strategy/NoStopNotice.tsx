import { useState } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/Button/Button";
import { localeForLanguage } from "@/i18n";
import { setControlMessage } from "@/lib/botControl";
import { formatNumber, formatPrice } from "@/lib/format";
import { errorMessage } from "@/lib/ipc/bridge";
import { strategyApplyStop, type ApplyStopView, type StrategyConfig } from "@/lib/ipc/strategy/strategy";
import { strategyErrorText } from "@/lib/strategyText";

/** Rust `stop_rule::DEFAULT_STOP_MARGIN_PCT`: the templates' stop since 0.4.0. */
export const TEMPLATE_STOP_MARGIN_PCT = 20;

const on = (v: number | null | undefined) => v !== null && v !== undefined && v > 0;

/** No stop-loss exit can end a cycle (Rust `stop_rule::has_stop_loss`). */
export function hasNoStopLoss(cfg: StrategyConfig): boolean {
  const p = cfg.params;
  return p.kind === "dca" ? !on(p.slPct) && !on(p.stopMarginPct) : !on(p.stopOutPct) && !on(p.stopMarginPct);
}

/** The result line of "Use this stop", in the bot's control line. */
export function appliedStopText(t: TFunction, v: ApplyStopView, locale: string): string {
  const pct = (n: number) => formatNumber(n, locale, { maximumFractionDigits: 2 });
  const vars = { dist: pct(v.distancePct), margin: pct(v.marginLossPct), lev: v.leverage };
  if (v.appliedToOpen && v.price !== null) {
    return t(v.side < 0 ? "strategy.noStop.doneOpenShort" : "strategy.noStop.doneOpenLong", { ...vars, price: formatPrice(v.price, locale) });
  }
  return t("strategy.noStop.doneNext", vars);
}

/** A refusal of "Use this stop", in words ("stopPricePast|<price>" names the level). */
export function applyStopErrorText(t: TFunction, raw: string, locale: string): string {
  const [code, price] = raw.split("|");
  if (code === "stopPricePast" && price !== undefined) {
    return t("strategy.errors.stopPricePast", { price: formatPrice(Number(price), locale) });
  }
  return strategyErrorText(t, raw);
}

/**
 * A bot saved without any stop-loss keeps running that way (nothing is
 * applied for it). One line says so, and one click adds the templates'
 * stop (`strategy_apply_stop`): also with a cycle open, where it applies to
 * that cycle at once, and on real money, where the exchange stop follows on
 * the next pass. The result goes to the bot's control line; a refusal
 * stays here, in words.
 */
export function NoStopNotice({
  botId,
  config,
  apply = strategyApplyStop,
  onApplied,
}: {
  botId: string;
  config: StrategyConfig | null;
  apply?: (id: string) => Promise<ApplyStopView>;
  onApplied: () => Promise<void> | void;
}) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  if (!config || !hasNoStopLoss(config)) return null;
  const use = async () => {
    setBusy(true);
    setError(null);
    try {
      const v = await apply(botId);
      setControlMessage(botId, { tone: "ok", text: appliedStopText(t, v, locale) });
      await onApplied();
    } catch (e) {
      setError(applyStopErrorText(t, errorMessage(e, "botUnknown"), locale));
    } finally {
      setBusy(false);
    }
  };
  return (
    <p className="ae-banner" data-tone="warn" role="status">
      {t("strategy.noStop.text")}{" "}
      <Button size="sm" variant="secondary" disabled={busy} onClick={() => void use()}>
        {t("strategy.noStop.use")}
      </Button>
      {error ? (
        <span className="ae-error" data-testid="no-stop-error">
          {" "}
          {error}
        </span>
      ) : null}
    </p>
  );
}
