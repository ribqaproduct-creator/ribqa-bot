import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { LiveConfirmDialog } from "@/components/LiveMode/LiveMode";
import type { Fact } from "@/components/ui/Panel/Panel";
import { rawError } from "@/lib/ipc/bridge";
import { armBlockedMessage, armItems, refusalMessage, setControlMessage } from "@/lib/botControl";
import { SIGNAL_BOT_IDS } from "@/app/router/routes";
import { botLiveTerms, botMode, type BotConfig, type BotKind, type LiveTerms } from "@/lib/ipc/bot/bot";
import { exchangeName } from "@/lib/ipc/exchange/exchange";
import { holdsPaper, liveBlockers, liveWordKey, ordersOnTestnet } from "@/lib/liveMode";
import { liveVenueAllowed, ORDER_VENUES, tradeVenues } from "@/lib/venues";
import type { BotLiveControl } from "./ModePanel";

/**
 * Paper / Live for one signal bot: the form's wiring and the typed-LIVE
 * dialog. Start with Live chosen saves the settings, reads the money at risk
 * from Rust (`bot_live_terms`), asks for LIVE, then arms (`bot_set_live`,
 * which re-checks that margin) and starts. `dialogFacts`: kind-specific lines the
 * dialog adds, read from the saved config (the Pine bot's script hash and
 * trigger map).
 */
/** The id a desk bot's links and control line use. */
export function deskBotId(kind: BotKind): string {
  return kind === "tradingview" || kind === "pine" ? kind : SIGNAL_BOT_IDS[kind as keyof typeof SIGNAL_BOT_IDS];
}

/** The page a desk bot's settings and Mode panel are on. */
export function deskBotPath(kind: BotKind): string {
  return `/bots/${deskBotId(kind)}`;
}

export function useSignalLive(
  kind: BotKind,
  dialogFacts?: (saved: BotConfig | null) => Fact[],
): { control: BotLiveControl; dialog: ReactNode; armAndStart: () => Promise<void> } {
  const { t } = useTranslation();
  const { desk, vault, catalog, membership } = useDeskContext();
  const s = desk.status;
  const cfg = s[kind];
  const [terms, setTerms] = useState<LiveTerms | null>(null);
  const [error, setError] = useState<string | null>(null);
  const venue = cfg?.exchangeId ?? "binance";
  const venueName = exchangeName(venue, catalog.exchanges);
  const extra = holdsPaper(s.openPositions, kind) ? [{ key: "liveMode.blockers.paperPositions" }] : [];
  const blockers = liveBlockers({
    accountOk: membership.view.active,
    // The Futures, TradingView and Pine bots trade USDT-M futures.
    futures: (kind === "futures" || kind === "tradingview" || kind === "pine") && (ORDER_VENUES as readonly string[]).includes(venue),
    keyOk: tradeVenues(vault.credentials).includes(venue),
    venueOk: liveVenueAllowed(s.liveVenues, venue),
    venueName,
    tradingBlocked: s.tradingBlocked ?? null,
    extra,
  });

  const botId = deskBotId(kind);
  const path = deskBotPath(kind);
  /** A refusal: in the Mode panel and in the bot's control line. */
  const fail = (raw: string) => {
    const m = refusalMessage(t, raw, path);
    setError(m.text);
    setControlMessage(botId, m);
  };

  /**
   * Start or Resume of a Live bot not armed this session: the arming checks
   * first (each listed with its fix when one fails), then the typed LIVE
   * with the money at risk, then the start. The saved settings are used.
   */
  const armAndStart = async () => {
    setError(null);
    setControlMessage(botId, null);
    const check = armItems(t, {
      accountOk: membership.view.active,
      vaultUnlocked: vault.status.state === "unlocked",
      keyOk: tradeVenues(vault.credentials).includes(venue),
      venueOk: liveVenueAllowed(s.liveVenues, venue),
      venueName,
      tradingBlocked: !!s.tradingBlocked,
      extra: extra.map((b) => ({ text: t(b.key), ok: false, link: { to: "/positions", label: t("botControl.fix.positions") } })),
    });
    if (!check.ready) return setControlMessage(botId, armBlockedMessage(t, check.items));
    try {
      setTerms(await botLiveTerms(kind));
      setControlMessage(botId, { tone: "info", text: t("botControl.armOpen") });
    } catch (e) {
      fail(rawError(e, "liveExchangeCheckFailed"));
    }
  };

  const onStartLive = async (config: BotConfig) => {
    setError(null);
    const saved = await desk.configure(config);
    if (saved) return fail(saved);
    try {
      setTerms(await botLiveTerms(kind));
      setControlMessage(botId, { tone: "info", text: t("botControl.armOpen") });
    } catch (e) {
      fail(rawError(e, "liveExchangeCheckFailed"));
    }
  };

  const confirm = async (typed: string) => {
    if (!terms) return;
    const armed = await desk.setLive(kind, true, typed, terms.marginAtRiskUsdt);
    setTerms(null);
    if (armed) {
      return fail(armed);
    }
    const started = await desk.start(kind);
    if (started) fail(started);
    else setControlMessage(botId, { tone: "ok", text: t("botControl.done.armed") });
  };

  const testnet = ordersOnTestnet(s, desk.loaded);
  const control: BotLiveControl = {
    pilotLeft: (kind === "tradingview" ? s.tradingviewPilotLeft : kind === "pine" ? s.pinePilotLeft : s.pilotLeft) ?? 0,
    onEndPilot: () => desk.endPilot(kind),
    blockers,
    onStartLive: (c) => void onStartLive(c),
    onToPaper: async () => {
      setError(null);
      return desk.setLive(kind, false, "");
    },
    realPositions: s.openPositions.filter((p) => p.botKind === kind && p.live),
    onCloseAndPaper: async () => {
      setError(null);
      return desk.closeLiveAndPaper(kind);
    },
    testnet,
    error,
  };

  const live = botMode(cfg) === "live";
  const dialog = (
    <LiveConfirmDialog
      open={terms !== null}
      title={t(live ? "liveMode.signal.armTitle" : liveWordKey("goLiveTitle", testnet), { bot: t(`bots.kind.${kind}`) })}
      terms={terms}
      extra={dialogFacts?.(cfg ?? null)}
      note={t("liveMode.restartNote")}
      confirmLabel={t(liveWordKey("startLive", testnet))}
      busy={desk.busy}
      onConfirm={(typed) => void confirm(typed)}
      onCancel={() => {
        setTerms(null);
        setControlMessage(botId, null);
      }}
    />
  );
  return { control, dialog, armAndStart };
}
