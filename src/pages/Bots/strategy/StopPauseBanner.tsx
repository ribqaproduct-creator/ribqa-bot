import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/Button/Button";
import { localeForLanguage } from "@/i18n";
import { formatPrice, formatSignedUsdt, formatTableTime } from "@/lib/format";
import type { StopPause, StrategyBotView } from "@/lib/ipc/strategy/strategy";

/**
 * The line for a bot a stop-loss exit paused (owner decision 13 Dec 2026):
 * which cycle stopped, at what price, when, and its net result.
 */
export function stopPauseText(t: TFunction, p: StopPause, locale: string): string {
  const args = {
    seq: p.seq,
    time: formatTableTime(p.atMs, locale),
    pnl: p.pnlQuote === null ? t("strategy.stopPause.pending") : formatSignedUsdt(p.pnlQuote, locale),
    exit: t(`strategy.exit.${p.exit}`, { defaultValue: p.exit }),
  };
  return p.price !== null
    ? t("strategy.stopPause.banner", { ...args, price: formatPrice(p.price, locale) })
    : t("strategy.stopPause.bannerNoPrice", args);
}

/**
 * Shown on the bot page while a stop-loss pause holds the bot. Resume runs
 * the bot's own Start / Resume control (same per-bot busy, and a Live bot
 * not armed this session goes through the typed-LIVE arming first, so the
 * label says "Arm and resume" then).
 */
export function StopPauseBanner({
  view,
  busy,
  arm = false,
  onResume,
}: {
  view: StrategyBotView;
  busy: boolean;
  arm?: boolean;
  onResume: () => void;
}) {
  const { t, i18n } = useTranslation();
  const p = view.stopPause;
  if (!p || view.runState !== "stopped") return null;
  return (
    <p className="ae-banner" data-tone="warn" role="status">
      {stopPauseText(t, p, localeForLanguage(i18n.resolvedLanguage ?? "en"))}{" "}
      <Button size="sm" variant={arm ? "danger" : "primary"} disabled={busy} onClick={onResume}>
        {t(arm ? "botControl.armAndResume" : "botControl.resume")}
      </Button>
    </p>
  );
}
