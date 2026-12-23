import { useState, type ReactNode } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { navigate } from "@/app/router/router";
import { BotControlGroup, type ControlButton } from "@/components/BotControls/BotControls";
import { LiveConfirmDialog } from "@/components/LiveMode/LiveMode";
import type { StatusKind } from "@/components/ui/StatusChip/StatusChip";
import { localeForLanguage } from "@/i18n";
import { armBlockedMessage, armItems, refusalCode, refusalMessage, setControlMessage, useControlBusy, withControlBusy, type ControlMessage } from "@/lib/botControl";
import { formatPnl, formatPrice } from "@/lib/format";
import type { LiveTerms } from "@/lib/ipc/bot/bot";
import { rawError } from "@/lib/ipc/bridge";
import { exchangeName } from "@/lib/ipc/exchange/exchange";
import {
  isActive,
  strategyArmLive,
  strategyCycles,
  strategyDetail,
  strategyLiveTerms,
  strategySetLive,
  strategyStart,
  type StrategyBotView,
  type StrategyLiveView,
} from "@/lib/ipc/strategy/strategy";
import { KEY_RESET_HALT } from "@/lib/keyReset";
import { cycleNetQuote, neverStarted, runStateText } from "@/lib/strategyText";
import { softDelete } from "@/lib/softDelete";
import { liveVenueAllowed, tradeVenues } from "@/lib/venues";
import { isLiveView, useStrategyLive } from "./useStrategyLive";
import { strategyStateKey } from "../botStateKey";

export type StrategyControlAction = "start" | "stop" | "close" | "archive";

/**
 * The state a person reads next to a DCA / Grid bot's controls. Pause
 * keeps an open cycle (its take profit and exchange stop stay), so a
 * stopped bot with a cycle is "Paused: no new entries", one without is
 * "Stopped"; a bot a stop-loss exit paused reads "Paused after stop-loss";
 * a Live bot not armed this session says it needs arming.
 */
export function strategyControlState(t: TFunction, v: StrategyBotView, live: StrategyLiveView | null): { kind: StatusKind; label: string } {
  // One key decides the state; the All bots State filter counts the same key.
  switch (strategyStateKey(v, live)) {
    case "ended":
      return { kind: "dead", label: runStateText(t, v) };
    case "halted":
      return { kind: "error", label: t("botControl.state.halted") };
    case "paused":
      return { kind: "paused", label: runStateText(t, v) };
    case "running":
      return { kind: "running", label: `${t("botControl.state.running")} · ${t(`strategy.state.${v.runState === "inCycle" ? "inCycle" : "armed"}`)}` };
    // A stop-loss exit paused it (13 Dec 2026): nothing opens until Resume,
    // which arms a Live bot first when needed (the button says so). Amber,
    // like the other states that wait for the user.
    case "pausedAfterStop":
      return { kind: "needsSetup", label: t("strategy.state.stoppedAfterStop") };
    case "needsArm":
      return { kind: "needsSetup", label: t("botControl.state.needsArm") };
    case "pausedOpen":
      return { kind: "closingOnly", label: t("botControl.state.pausedOpen") };
    default:
      return { kind: "stopped", label: t("botControl.state.stopped") };
  }
}

/** A Live bot that is switched on but not armed this session: Start / Resume arms it first. */
export function needsArming(live: StrategyLiveView | null): boolean {
  return !!live && live.enabled && live.armed !== true && !live.halted;
}

/**
 * One-click start, stop (pause while a cycle is open), resume, stop-and-close and delete for DCA / Grid
 * bots (owner, 12 Dec 2026). No dialog, except the typed LIVE that arms a
 * Live bot for the session: a Start / Resume of an unarmed Live bot goes
 * straight into that arming (same terms, same checks as the Real money
 * panel's "Arm with LIVE"), then resumes. Every outcome lands in the bot's
 * control line (`setControlMessage`), next to the controls.
 */
export function useStrategyControls() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { strategy, desk, vault, catalog, membership } = useDeskContext();
  const { viewFor, liveIds, setViews } = useStrategyLive();
  const [arming, setArming] = useState<{ bot: StrategyBotView; terms: LiveTerms } | null>(null);
  const [armBusy, setArmBusy] = useState(false);

  const path = (b: StrategyBotView) => `/bots/${b.id}`;
  const say = (b: StrategyBotView, m: ControlMessage | null) => setControlMessage(b.id, m);
  const refused = (b: StrategyBotView, raw: string) => say(b, refusalMessage(t, raw, path(b)));

  /** The arming checks for a bot (strategy_arm_live and strategy_live::start_refusal). */
  const readiness = (live: StrategyLiveView) => {
    const venue = live.venue;
    const venueName = exchangeName(venue, catalog.exchanges);
    return armItems(t, {
      accountOk: membership.view.active,
      vaultUnlocked: vault.status.state === "unlocked",
      keyOk: tradeVenues(vault.credentials).includes(venue),
      venueOk: liveVenueAllowed(desk.status.liveVenues, venue),
      venueName,
      tradingBlocked: !!desk.status.tradingBlocked,
      extra:
        live.halted === KEY_RESET_HALT
          ? [{ text: t("strategy.errors.liveKeyReplacedHeld"), ok: false, link: { to: "/positions?tab=exchange", label: t("botControl.fix.exchange") } }]
          : [],
    });
  };

  const started = (b: StrategyBotView, armedNow: boolean) =>
    say(b, { tone: "ok", text: t(armedNow ? "botControl.done.armed" : "botControl.done.running") });

  /** Opens the typed-LIVE arming for `b`, or lists what blocks it. */
  const arm = async (b: StrategyBotView) => {
    const live = viewFor(b.id);
    if (!live) return refused(b, "botNotLive");
    const check = readiness(live);
    if (!check.ready) return say(b, armBlockedMessage(t, check.items));
    try {
      const { config } = await strategyDetail(b.id);
      setArming({ bot: b, terms: await strategyLiveTerms(config, live.venue) });
      say(b, { tone: "info", text: t("botControl.armOpen") });
    } catch (e) {
      refused(b, rawError(e, "liveExchangeCheckFailed"));
    }
  };

  /** The typed LIVE was confirmed: arm (Rust re-checks the word and the margin), then resume. */
  const confirmArm = async (typed: string) => {
    if (!arming) return;
    const { bot, terms } = arming;
    setArmBusy(true);
    try {
      setViews(await strategyArmLive(bot.id, typed, terms.marginAtRiskUsdt));
    } catch (e) {
      setArmBusy(false);
      setArming(null);
      return refused(bot, rawError(e, "liveExchangeCheckFailed"));
    }
    setArmBusy(false);
    setArming(null);
    const err = await strategy.act(bot.id, "start");
    if (err) refused(bot, err);
    else started(bot, true);
  };

  const closedLine = async (b: StrategyBotView, real: boolean): Promise<ControlMessage> => {
    const seq = b.openCycle?.seq;
    let net: number | null = null;
    // A Live bot's cycle net is the app's full-size simulation, not the
    // exchange result (that comes with the exchange sync), so it is not said
    // as the outcome of a real close.
    if (!real) {
      try {
        const last = (await strategyCycles(b.id, 5)).find((c) => c.seq === seq);
        net = last ? cycleNetQuote(last) : null;
      } catch {
        /* the line goes without the figure */
      }
    }
    const parts = [
      t("botControl.done.closed", {
        seq: seq ?? "",
        price: b.markPrice !== null ? formatPrice(b.markPrice, locale) : "—",
      }),
    ];
    if (net !== null) parts.push(t("botControl.done.closedNet", { pnl: formatPnl(net, locale).text }));
    if (real) parts.push(t("botControl.done.closedLive"));
    return { tone: "ok", text: parts.join(" ") };
  };

  // Busy per bot for the whole action, so two bots can act at once and one bot never twice.
  const run = (b: StrategyBotView, action: StrategyControlAction) => withControlBusy(b.id, () => runOne(b, action));
  const runOne = async (b: StrategyBotView, action: StrategyControlAction) => {
    say(b, null);
    const live = viewFor(b.id);
    if (action === "start") {
      if (needsArming(live)) return arm(b);
      const err = await strategy.act(b.id, "start");
      if (!err) return started(b, false);
      // Disarmed between the poll and the click (Stop all live, a restart): arm now.
      if (refusalCode(err) === "liveArmRequired") return arm(b);
      return refused(b, err);
    }
    if (action === "stop") {
      const err = await strategy.act(b.id, "stop");
      if (err) return refused(b, err);
      // A cycle can open between the last poll and the click: read it back,
      // so "Stopped" is never said over one that is still managed.
      const cycle = b.openCycle ?? (await strategyDetail(b.id).then((d) => d.view.openCycle).catch(() => null));
      return say(b, { tone: "ok", text: t(cycle ? "botControl.done.paused" : "botControl.done.stopped") });
    }
    if (action === "close") {
      const real = liveIds.has(b.id);
      const err = await strategy.act(b.id, "close");
      if (err) return refused(b, err);
      return say(b, await closedLine(b, real));
    }
    // Delete: one click, Undo in the app-wide bar. A bot with an open
    // cycle has no Delete (its Stop and close position comes first).
    const wasActive = isActive(b);
    const real = isLiveView(live);
    // Checked before anything changes, so "Back to paper and delete" never
    // switches a bot to paper only to have the delete refused: real money
    // still held waits for the exchange position to close, an open cycle for
    // Stop and close position.
    if (live && live.realQty !== 0) return refused(b, "liveCloseFirst");
    if (b.openCycle) return say(b, { tone: "error", text: t("botControl.deleteOpenCycle") });
    if (wasActive) {
      // Paused at once, so nothing opens during the undo window.
      const err = await strategy.act(b.id, "stop");
      if (err) return refused(b, err);
    }
    let switched = false;
    const reason = (raw: string) => {
      const text = refusalMessage(t, raw, null).text;
      return switched ? t("botControl.switchedNotDeleted", { reason: text }) : text;
    };
    softDelete({
      id: b.id,
      name: b.name,
      commit: async () => {
        try {
          // Read again after the window: archiving a bot that runs again or
          // opened a cycle would close that cycle at market.
          const now = (await strategyDetail(b.id)).view;
          if (isActive(now) || now.openCycle) return t("botControl.deleteStillActive");
          // "Back to paper and delete": the existing switch, then the delete.
          if (real) {
            setViews(await strategySetLive(b.id, false, ""));
            switched = true;
          }
          const err = await strategy.act(b.id, "archive");
          return err ? reason(err) : null;
        } catch (e) {
          return reason(rawError(e, "botUnknown"));
        }
      },
      restore: async () => {
        // Switched to paper and then refused: it stays stopped on paper and
        // the line says so; it is never restarted there.
        if (!wasActive || switched) return;
        try {
          await strategyStart(b.id);
        } catch (e) {
          refused(b, rawError(e, "botUnknown"));
        }
        await strategy.refresh();
      },
    });
    if (window.location.hash.startsWith(`#/bots/${b.id}`)) navigate(`/bots/${b.kind}`);
  };

  const dialog: ReactNode = (
    <LiveConfirmDialog
      open={arming !== null}
      title={t("liveMode.strategy.armTitle", { name: arming?.bot.name ?? "" })}
      terms={arming?.terms ?? null}
      note={t("liveMode.restartNote")}
      confirmLabel={t(arming && neverStarted(arming.bot) ? "botControl.armAndStart" : "botControl.armAndResume")}
      busy={armBusy}
      onConfirm={(typed) => void confirmArm(typed)}
      onCancel={() => {
        if (arming) say(arming.bot, null);
        setArming(null);
      }}
    />
  );

  return { run, dialog, busyId: strategy.busyId, viewFor, liveIds };
}

export type StrategyControlsApi = ReturnType<typeof useStrategyControls>;

/** The control buttons of one DCA / Grid bot, by its state (pure: tests read the labels). */
export function strategyButtons(
  t: TFunction,
  v: StrategyBotView,
  live: StrategyLiveView | null,
  run: (a: StrategyControlAction) => void,
  busy: boolean,
): ControlButton[] {
  const out: ControlButton[] = [];
  if (v.runState === "dead") {
    // An ended bot only leaves the desk (Clone runs it again).
  } else if (isActive(v)) {
    // Nothing open: there is nothing to keep managing, so the button reads
    // Stop. With a cycle or real money open, the same command keeps it.
    const holds = v.openCycle !== null || (live !== null && live.realQty !== 0);
    out.push({
      id: "pause",
      label: t(holds ? "botControl.pause" : "botControl.stop"),
      tip: t(holds ? "botControl.pauseTip" : "botControl.stopTip"),
      variant: "secondary",
      onClick: () => run("stop"),
      disabled: busy,
    });
  } else {
    const first = neverStarted(v);
    const arm = needsArming(live);
    out.push({
      id: "start",
      label: t(arm ? (first ? "botControl.armAndStart" : "botControl.armAndResume") : first ? "botControl.start" : "botControl.resume"),
      tip: t(arm ? "botControl.armTip" : "botControl.startTip"),
      variant: "primary",
      onClick: () => run("start"),
      disabled: busy,
    });
  }
  if (v.openCycle) {
    const held = live?.halted === KEY_RESET_HALT;
    out.push({
      id: "stopClose",
      label: t(held ? "botControl.stopCloseHeld" : "botControl.stopClose"),
      tip: t(held ? "strategy.confirm.close.bodyHeld" : isLiveView(live) ? "botControl.stopCloseTipLive" : "botControl.stopCloseTip"),
      variant: "danger",
      onClick: () => run("close"),
      disabled: busy,
    });
  } else {
    const real = isLiveView(live);
    out.push({
      id: "delete",
      label: t(real ? "botControl.paperAndDelete" : "botControl.delete"),
      tip: t(real ? "botControl.paperAndDeleteTip" : "botControl.deleteTip"),
      variant: "ghost",
      onClick: () => run("archive"),
      disabled: busy,
    });
  }
  return out;
}

/** The controls of one DCA / Grid bot, on its row or its page. */
export function StrategyControls({
  view,
  api,
  size,
  showState = true,
}: {
  view: StrategyBotView;
  api: StrategyControlsApi;
  size: "xs" | "sm";
  showState?: boolean;
}) {
  const { t } = useTranslation();
  const live = api.viewFor(view.id);
  const busy = useControlBusy(view.id);
  return (
    <BotControlGroup
      size={size}
      showState={showState}
      state={strategyControlState(t, view, live)}
      buttons={strategyButtons(t, view, live, (a) => void api.run(view, a), busy)}
    />
  );
}
