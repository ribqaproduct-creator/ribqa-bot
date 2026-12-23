import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { navigate } from "@/app/router/router";
import { BotControlGroup, type ControlButton } from "@/components/BotControls/BotControls";
import type { StatusKind } from "@/components/ui/StatusChip/StatusChip";
import { refusalCode, refusalMessage, setControlMessage, useControlBusy, withControlBusy, type ControlMessage } from "@/lib/botControl";
import type { BotDeskController } from "@/components/BotDesk/useBotDesk";
import { softDelete } from "@/lib/softDelete";
import { botRowName, type BotRow } from "../botRows";
import { deskStateKey } from "../botStateKey";
import { deskBotId, deskBotPath, useSignalLive } from "./useSignalLive";

/** The state a person reads next to a TradingView, Pine or (retired) signal bot's controls. */
export function deskControlState(t: TFunction, row: BotRow): { kind: StatusKind; label: string } {
  // One key decides the state; the All bots State filter counts the same key.
  switch (deskStateKey(row)) {
    case "running":
      return { kind: "running", label: t("botControl.state.running") };
    case "retired":
      return { kind: "stopped", label: t("botState.retired") };
    case "stoppedByKillSwitch":
      return { kind: "killSwitch", label: t("botState.stoppedByKillSwitch") };
    case "notConfigured":
      return { kind: "notConfigured", label: t("botState.notConfigured") };
    case "needsArm":
      return { kind: "needsSetup", label: t("botControl.state.needsArm") };
    case "pausedOpen":
      return { kind: "closingOnly", label: t("botControl.state.pausedOpen") };
    default:
      return { kind: "stopped", label: t("botControl.state.stopped") };
  }
}

export type DeskAction = "start" | "stop" | "close" | "delete";

/** The control buttons of one desk bot, by its state (pure: tests read the labels). */
export function deskButtons(
  t: TFunction,
  row: BotRow,
  run: (a: DeskAction) => void,
  busy: boolean,
  startLabel?: string,
  startBlocked?: string | null,
): ControlButton[] {
  const out: ControlButton[] = [];
  if (row.running) {
    const holds = row.openPositions > 0;
    out.push({
      id: "pause",
      label: t(holds ? "botControl.pause" : "botControl.stop"),
      tip: t(holds ? "botControl.pauseTipDesk" : "botControl.stopTip"),
      variant: "secondary",
      onClick: () => run("stop"),
      disabled: busy,
    });
  } else if (!row.retired) {
    const arm = row.live && !row.armed;
    out.push({
      id: "start",
      label: startLabel ?? t(arm ? "botControl.armAndStart" : "botControl.start"),
      tip: startBlocked ?? t(arm ? "botControl.armTip" : "botControl.startTip"),
      variant: arm || startLabel ? "danger" : "primary",
      onClick: () => run("start"),
      disabled: busy || !!startBlocked,
    });
  }
  if (row.openPositions > 0) {
    out.push({
      id: "stopClose",
      label: t("botControl.stopClosePositions", { count: row.openPositions }),
      tip: t(row.live ? "botControl.stopClosePositionsTipLive" : "botControl.stopClosePositionsTip"),
      variant: "danger",
      onClick: () => run("close"),
      disabled: busy,
    });
  } else if (row.config) {
    out.push({
      id: "delete",
      label: t(row.live ? "botControl.paperAndDelete" : "botControl.delete"),
      tip: t(row.live ? "botControl.paperAndDeleteTip" : "botControl.deleteTip"),
      variant: "ghost",
      onClick: () => run("delete"),
      disabled: busy,
    });
  }
  return out;
}

/**
 * One click per action for a desk bot (owner, 12 Dec 2026). Stop, or
 * Pause new entries while positions are open, is bot_stop (open positions stay managed under their exchange
 * stop); Stop and close positions is bot_stop, then the manual close of each
 * of the bot's own positions (bot_close_position, the Positions page's own
 * close); Delete hides the bot with an Undo and sends bot_delete after the
 * window ("Back to paper and delete" first switches a Live bot off with
 * bot_set_live, which always works with nothing open). Start of a Live bot
 * not armed this session opens its typed LIVE (useSignalLive).
 */
export async function runDeskAction(
  t: TFunction,
  desk: BotDeskController,
  row: BotRow,
  action: DeskAction,
  armAndStart: () => Promise<void>,
  onStart?: () => Promise<string | null | "handled">,
): Promise<void> {
  // The bot stays busy for the whole sequence (stop, then each close).
  return withControlBusy(deskBotId(row.kind), () => deskAction(t, desk, row, action, armAndStart, onStart));
}

async function deskAction(
  t: TFunction,
  desk: BotDeskController,
  row: BotRow,
  action: DeskAction,
  armAndStart: () => Promise<void>,
  onStart?: () => Promise<string | null | "handled">,
): Promise<void> {
  const id = deskBotId(row.kind);
  const say = (m: ControlMessage | null) => setControlMessage(id, m);
  const refused = (raw: string) => say(refusalMessage(t, raw, deskBotPath(row.kind)));
  say(null);
  if (action === "start") {
    // Known before asking Rust (daily stop, settings over the cap, data
    // blocked, not set up): said next to the button with where to fix it.
    const block = row.startBlockKey;
    if (block && block !== "botsList.blocked.liveArm" && !onStart) {
      const to = block === "botsList.blocked.killSwitch" || block === "botsList.blocked.tradingBlocked" ? "/risk" : deskBotPath(row.kind);
      const label = t(to === "/risk" ? "botControl.fix.risk" : "botControl.fix.settings");
      return say({ tone: "error", text: t(block), link: { to, label } });
    }
    if (row.live && !row.armed && !onStart) return armAndStart();
    const err = onStart ? await onStart() : await desk.start(row.kind);
    if (err === "handled") return;
    if (!err) return say({ tone: "ok", text: t("botControl.done.running") });
    if (refusalCode(err) === "liveArmRequired") return armAndStart();
    return refused(err);
  }
  if (action === "stop") {
    const err = await desk.stop(row.kind);
    if (err) return refused(err);
    return say({ tone: "ok", text: t(row.openPositions > 0 ? "botControl.done.pausedDesk" : "botControl.done.stopped") });
  }
  if (action === "close") {
    if (row.running) {
      const err = await desk.stop(row.kind);
      if (err) return refused(err);
    }
    const own = desk.status.openPositions.filter((p) => p.botKind === row.kind);
    const failed: string[] = [];
    for (const p of own) {
      const err = await desk.closePosition(p.signalId, row.kind);
      if (err) failed.push(`${p.symbol}: ${err}`);
    }
    const closed = own.length - failed.length;
    const text = [
      t("botControl.done.closedDesk", { closed, total: own.length }),
      row.live && closed > 0 ? t("botControl.done.closedDeskLive") : "",
    ]
      .filter(Boolean)
      .join(" ");
    return say({ tone: failed.length ? "error" : "ok", text, items: failed.map((f) => ({ text: f })) });
  }
  // Delete. Checked before anything changes, so "Back to paper and delete"
  // never switches a bot to paper only to have the delete refused.
  if (row.openPositions > 0) return say({ tone: "error", text: t("botsList.delete.blockedPositions") });
  const unread = (desk.status.liveUnreadable ?? []).some((k) => k.split(" ")[0] === row.kind);
  if (unread) return refused("deleteCheckFailed");
  const wasRunning = row.running;
  if (wasRunning) {
    const err = await desk.stop(row.kind);
    if (err) return refused(err);
  }
  let switched = false;
  softDelete({
    id,
    name: botRowName(t, row),
    commit: async () => {
      if (row.live) {
        const err = await desk.setLive(row.kind, false, "");
        if (err) return err;
        switched = true;
      }
      const failed = await desk.remove([row.kind]);
      if (!failed.length) return null;
      return switched ? t("botControl.switchedNotDeleted", { reason: failed[0].text }) : failed[0].text;
    },
    restore: async () => {
      // Switched to paper and then refused: it stays stopped on paper.
      if (!wasRunning || switched) return;
      const err = await desk.start(row.kind);
      if (err) refused(err);
    },
  });
  if (window.location.hash.startsWith(`#${deskBotPath(row.kind)}`)) navigate("/bots");
}

/** The controls of one TradingView, Pine or signal bot, on its row or its page. */
export function DeskBotControls({
  row,
  size,
  showState = true,
  onStart,
  startLabel,
  startBlocked,
}: {
  /** Why Start is off on the bot's page (the form cannot be saved); said in its tooltip and the page's banner. */
  startBlocked?: string | null;
  row: BotRow;
  /** The page's own label for Start (Start Live when Live is chosen on the form). */
  startLabel?: string;
  size: "xs" | "sm";
  showState?: boolean;
  /** The bot's own page: Start saves the form first (and opens go-live when Live is chosen). */
  onStart?: () => Promise<string | null | "handled">;
}) {
  const { t } = useTranslation();
  const { desk } = useDeskContext();
  const live = useSignalLive(row.kind);
  const busy = useControlBusy(deskBotId(row.kind));
  return (
    <>
      <BotControlGroup
        size={size}
        showState={showState}
        state={deskControlState(t, row)}
        buttons={deskButtons(t, row, (a) => void runDeskAction(t, desk, row, a, live.armAndStart, onStart), desk.busy || busy, startLabel, startBlocked)}
      />
      {live.dialog}
    </>
  );
}
