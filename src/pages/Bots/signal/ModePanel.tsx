import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "@/app/router/router";
import { useDeskContext } from "@/app/DeskProvider";
import { CLOSE_WORD } from "@/components/Account/AccountPanel/AccountPanel";
import { AccountAction } from "@/components/Membership/SignInLine/SignInLine";
import { ModePicker } from "@/components/LiveMode/LiveMode";
import { Button } from "@/components/ui/Button/Button";
import { LiveChip, PaperChip } from "@/components/ui/Chip/Chip";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog/ConfirmDialog";
import { Panel } from "@/components/ui/Panel/Panel";
import { localeForLanguage } from "@/i18n";
import { formatNumber } from "@/lib/format";
import { botMode, PILOT_NOTIONAL_USDT, type BotConfig, type OpenPosition, type TradeMode } from "@/lib/ipc/bot/bot";
import { isKeyResetHeld } from "@/lib/keyReset";
import type { Blocker } from "@/lib/liveMode";

/** Paper / Live wiring for one position bot: the TradingView and Pine bots (every bot shows its mode). */
export interface BotLiveControl {
  /** Real entries left in the pilot (0 = full size). */
  pilotLeft: number;
  onEndPilot: () => Promise<string | null>;
  /** Why Live cannot be chosen now (empty = it can). */
  blockers: Blocker[];
  /** Saves `config`, shows the money at risk and the typed LIVE, then starts. */
  onStartLive: (config: BotConfig) => void;
  /** Back to Paper: disarms and stops; Paper once no real position is held ("Switch later"). */
  onToPaper: () => Promise<string | null>;
  /** This bot's open real positions (the Paper switch lists them). */
  realPositions: OpenPosition[];
  /** "Close positions and switch": reduce-only closes of `realPositions`, then Paper. */
  onCloseAndPaper: () => Promise<string | null>;
  /** Orders go to the Binance testnet: say "testnet", never "real money". */
  testnet: boolean;
  /** The last real-money refusal, shown in the Mode panel. */
  error?: string | null;
}

/**
 * The bot's mode: Paper or Live, chosen here. Paper is the default and Live
 * is never pre-selected. Choosing Live does nothing by itself: Start then
 * saves the settings, shows the money at risk and asks for the typed LIVE
 * (`onStartLive`). A Live bot comes back stopped after every restart and
 * asks for LIVE again. Back to Paper stops the bot; it becomes Paper once it
 * holds no real position. Rust re-checks every condition; its refusal is
 * shown as-is.
 */
export function ModePanel({
  config,
  chosen,
  onChoose,
  busy,
  live,
}: {
  config: BotConfig | null;
  chosen: TradeMode;
  onChoose: (m: TradeMode) => void;
  busy: boolean;
  live: BotLiveControl;
}) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const saved = botMode(config);
  const armed = config?.live === true;
  const [toPaper, setToPaper] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const shown = live.error ?? error;

  const pick = (m: TradeMode) => {
    setError(null);
    if (m === "paper" && saved === "live") setToPaper(true);
    else onChoose(m);
  };

  const confirmPaper = async () => {
    const err = await live.onToPaper();
    setToPaper(false);
    if (err) setError(err);
    else onChoose("paper");
  };

  // Real positions open: name them, and offer to close them first.
  const held = live.realPositions;
  const resetAt = useDeskContext().desk.status.vaultResetLiveAt;
  const anyKeyResetHeld = held.some((p) => isKeyResetHeld(p, resetAt));
  const closeAndSwitch = async () => {
    const err = await live.onCloseAndPaper();
    setToPaper(false);
    if (err) setError(err);
    else onChoose("paper");
  };

  const note =
    saved === "live" && armed
      ? live.pilotLeft > 0
        ? t("bots.live.pilot", { count: live.pilotLeft, cap: formatNumber(PILOT_NOTIONAL_USDT, locale) })
        : t("liveMode.signal.armed")
      : saved === "live"
        ? t("liveMode.signal.needsArm")
        : t("liveMode.signal.chooseLive");

  return (
    <Panel title={t("liveMode.label")} tone={chosen === "live" ? "live" : "default"} aside={saved === "live" ? <LiveChip /> : <PaperChip />}>
      <ModePicker
        value={chosen}
        onChange={pick}
        // A Live bot keeps Live selectable: Start checks its arm.
        blockers={saved === "live" ? [] : live.blockers}
        disabled={busy}
        liveNote={note}
      />
      {saved === "live" && !armed && live.blockers.length > 0 ? (
        <ul className="ae-livemode__blockers">
          {live.blockers.map((b) => (
            <li key={b.key}>
              {t(b.key, b.params)}
              {b.account ? (
                <>
                  {" "}
                  <AccountAction />
                </>
              ) : null}
            </li>
          ))}
        </ul>
      ) : null}
      <div className="ae-toolbar">
        {saved === "live" && armed && live.pilotLeft > 0 ? (
          <Button variant="ghost" size="xs" disabled={busy} onClick={() => void live.onEndPilot().then((e) => e && setError(e))}>
            {t("bots.live.endPilot")}
          </Button>
        ) : null}
        <Link to="/risk?s=preflight" className="ae-link">
          {t("preflight.title")}
        </Link>
      </div>
      {shown ? (
        <p className="ae-sfield__error" role="alert">
          {shown}
        </p>
      ) : null}
      <ConfirmDialog
        open={toPaper && held.length === 0}
        danger
        title={t("liveMode.signal.toPaperTitle")}
        body={<p>{t("liveMode.signal.toPaperBody")}</p>}
        confirmLabel={t("bots.live.switchOff")}
        busy={busy}
        onConfirm={() => void confirmPaper()}
        onCancel={() => setToPaper(false)}
      />
      <ConfirmDialog
        open={toPaper && held.length > 0}
        live
        danger
        title={t("liveMode.signal.toPaperTitle")}
        body={
          <>
            <p>{t("liveMode.signal.toPaperHeld", { count: held.length })}</p>
            <ul className="ae-livemode__held">
              {held.map((p) => (
                <li key={p.signalId} className="tabular">
                  {t("liveMode.signal.heldLine", {
                    symbol: p.symbol,
                    side: t(`signalDesk.direction.${p.direction === "short" ? "short" : "long"}`),
                    qty: formatNumber(p.qty, locale, { maximumFractionDigits: 8 }),
                    entry: formatNumber(p.entry, locale, { maximumFractionDigits: 8 }),
                  })}
                  {isKeyResetHeld(p, resetAt) ? ` · ${t("positions.keyResetChip")}` : null}
                </li>
              ))}
            </ul>
            <p>{t("liveMode.signal.closeAndSwitchNote")}</p>
            {anyKeyResetHeld ? <p className="ae-error">{t("liveMode.signal.closeAndSwitchHeld")}</p> : null}
          </>
        }
        word={CLOSE_WORD}
        confirmLabel={t("liveMode.signal.closeAndSwitch")}
        alternative={{ label: t("liveMode.signal.switchLater"), onSelect: () => void confirmPaper() }}
        busy={busy}
        onConfirm={() => void closeAndSwitch()}
        onCancel={() => setToPaper(false)}
      />
    </Panel>
  );
}
