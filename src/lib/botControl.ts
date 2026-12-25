import { useSyncExternalStore } from "react";
import type { TFunction } from "i18next";
import i18n from "@/i18n";
import { KEYS_PATH } from "@/app/router/routes";
import { localizeError } from "@/lib/errorText";
import { strategyErrorText } from "@/lib/strategyText";

/**
 * Start, pause, resume and stop for every bot type (DCA, Grid, TradingView,
 * Pine) say what happened next to the control that was clicked: a state
 * change, or a line that says why not and where it is fixed. Never a toast
 * that fades, never nothing (owner, 12 Dec 2026: "they try twice, it does
 * not work, they uninstall").
 */

export interface ControlLink {
  to: string;
  label: string;
  /** Needs a ribqa.com account: shown as Sign in while signed out. */
  account?: true;
}

/** One line under a bot's controls; `items` lists what blocks an action, each with its fix. */
export interface ControlMessage {
  tone: "error" | "ok" | "info";
  text: string;
  link?: ControlLink;
  items?: { text: string; ok?: boolean; link?: ControlLink }[];
  /** One follow-up action on the line itself (Undo after a one-click create). */
  undo?: { label: string; run: () => Promise<void> };
}

/** The code of a Rust refusal ("code" or "code|detail|…"). */
export function refusalCode(raw: string): string {
  return raw.split("|")[0].trim();
}

const EXCHANGE_PATH = "/positions?tab=exchange";
const PREFLIGHT_PATH = "/risk?s=preflight";

/** Where a refusal is fixed, by code. `botPath`: the bot's own page (its settings tab for a setting). */
export function refusalFix(t: TFunction, code: string, botPath: string | null): ControlLink | undefined {
  switch (code) {
    case "liveVaultLocked":
    case "liveNeedsTradeKey":
    case "liveNeedsVerifiedKey":
      return { to: KEYS_PATH, label: t("botControl.fix.keys") };
    case "liveVenueNotDryRun":
      return { to: PREFLIGHT_PATH, label: t("botControl.fix.preflight") };
    case "liveHaltedStart":
    case "liveCloseFirst":
    case "liveSymbolBusy":
    case "liveKeyReplacedHeld":
    case "deleteOpenPositions":
    case "deleteExchangeOrders":
      return { to: EXCHANGE_PATH, label: t("botControl.fix.exchange") };
    case "portfolioDdTripped":
    case "botDailyLossTripped":
    case "budgetCapReached":
    case "riskConfigUnreadable":
      return { to: "/risk", label: t("botControl.fix.risk") };
    case "symbolBusy":
      return { to: "/bots", label: t("botControl.fix.allBots") };
    case "membershipInactive":
      return { to: "/account", label: t("botControl.fix.account"), account: true };
    case "liveArmRequired":
      return botPath ? { to: botPath, label: t("botControl.fix.arm") } : undefined;
    case "paperOrderBelowSymbolMin":
    case "liveOrderBelowMinNotional":
    case "liveStopPastLiquidation":
    case "botCapitalAboveCap":
    case "botNotConfigured":
    case "budgetBelowMinNotional":
      return botPath ? { to: settingsPath(botPath), label: t("botControl.fix.settings") } : undefined;
    default:
      return undefined;
  }
}

function settingsPath(botPath: string): string {
  // The TradingView and Pine bots keep their settings on their own page.
  return botPath.startsWith("/bots/sb_") ? `${botPath}?tab=settings` : botPath;
}

/**
 * The sentence for a refused start, pause, resume or stop: the
 * `strategy.errors.*` text (with its figures), else `errors.*`, else the
 * code itself named in a sentence, so a new Rust code is never a blank.
 */
export function refusalText(t: TFunction, raw: string): string {
  const code = refusalCode(raw);
  // Already a sentence (a localized rejection from configure or setLive).
  if (/\s/.test(code)) return raw;
  if (i18n.exists(`strategy.errors.${code}`)) return strategyErrorText(t, raw);
  const text = localizeError(raw);
  return text !== raw ? text : t("botControl.unknownRefusal", { code: raw });
}

/** A refusal as the line under the control. */
export function refusalMessage(t: TFunction, raw: string, botPath: string | null): ControlMessage {
  return { tone: "error", text: refusalText(t, raw), link: refusalFix(t, refusalCode(raw), botPath) };
}

/**
 * Every code a start, pause, resume, stop or delete of a bot can come back
 * with (bot/strategy/commands.rs, bot/strategy_live.rs start_refusal, bot/mod.rs
 * start, data_health::trading_blocked, bot/delete.rs). The test checks each
 * one reads as a sentence.
 */
export const REFUSAL_CODES = [
  "botUnknown",
  "botDead",
  "portfolioDdTripped",
  "membershipInactive",
  "liveHaltedStart",
  "liveVenueNotDryRun",
  "liveVaultLocked",
  "liveArmRequired",
  "riskConfigUnreadable",
  "storeOpenFailed",
  "storeSchemaNewer|2",
  "appDataDirUnavailable",
  "paperOrderBelowSymbolMin|92.66|92660.1",
  "symbolBusy",
  "budgetCapReached|budget|120|200",
  "closeModeUnsupported",
  "priceUnavailable",
  "liveEditLocked",
  "cycleOpenLocked",
  "signalsRetired",
  "botDailyLossTripped",
  "botNotConfigured",
  "botCapitalAboveCap|100",
  "liveKeyReplacedHeld",
  "liveNeedsTradeKey",
  "liveNeedsVerifiedKey",
  "botSaveFirst",
  "storeWriteFailed",
  "storeReadFailed",
  "deleteCheckFailed",
  "deleteRunning",
  "deleteOpenPositions",
  "deleteEntryInFlight",
  "deleteExchangeOrders",
  "positionNotFound",
  "closeNotConfirmed",
] as const;

/** What arming a Live bot for this session checks before the typed LIVE (strategy_arm_live, bot_set_live). */
export interface ArmReadiness {
  /** Signed in with an active account (Rust `bot::account_gate`). */
  accountOk: boolean;
  vaultUnlocked: boolean;
  /** A verified trade-only key for the bot's exchange is in the vault. */
  keyOk: boolean;
  /** The exchange passed its test-network run (real money allowed there). */
  venueOk: boolean;
  venueName: string;
  /** Risk settings or local data unreadable. */
  tradingBlocked: boolean;
  /** Kind-specific checks (the bot stopped itself, a passphrase, a stop). */
  extra?: { text: string; ok: boolean; link?: ControlLink }[];
}

/** The arming checks as a list (the "Live requirements" style): each with its state and its fix. */
export function armItems(t: TFunction, r: ArmReadiness): { ready: boolean; items: NonNullable<ControlMessage["items"]> } {
  const items: NonNullable<ControlMessage["items"]> = [
    { text: t("botControl.req.account"), ok: r.accountOk, link: { to: "/account", label: t("botControl.fix.account"), account: true } },
    { text: t("botControl.req.vault"), ok: r.vaultUnlocked, link: { to: KEYS_PATH, label: t("botControl.fix.unlock") } },
    { text: t("botControl.req.key", { exchange: r.venueName }), ok: r.vaultUnlocked && r.keyOk, link: { to: KEYS_PATH, label: t("botControl.fix.keys") } },
    { text: t("botControl.req.venue", { exchange: r.venueName }), ok: r.venueOk, link: { to: PREFLIGHT_PATH, label: t("botControl.fix.preflight") } },
    { text: t("botControl.req.data"), ok: !r.tradingBlocked, link: { to: "/risk", label: t("botControl.fix.risk") } },
    ...(r.extra ?? []),
  ];
  return { ready: items.every((i) => i.ok), items };
}

/** The line shown when arming cannot start: what blocks it, every check listed. */
export function armBlockedMessage(t: TFunction, items: NonNullable<ControlMessage["items"]>): ControlMessage {
  return { tone: "error", text: t("botControl.armBlocked"), items };
}

// ------------------------------------------------------------ message store

/** The last message per bot id, app-wide: a row and the bot's page show the same line. */
let messages = new Map<string, ControlMessage>();
const listeners = new Set<() => void>();

function publish(next: Map<string, ControlMessage>) {
  messages = next;
  listeners.forEach((l) => l());
}

export function setControlMessage(botId: string, m: ControlMessage | null) {
  const next = new Map(messages);
  if (m) next.set(botId, m);
  else next.delete(botId);
  publish(next);
}

export function controlMessage(botId: string): ControlMessage | null {
  return messages.get(botId) ?? null;
}

/** Test seam. */
export function clearControlMessages() {
  publish(new Map());
}

export function useControlMessages(): Map<string, ControlMessage> {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => messages,
  );
}

/*
 * Busy per bot (a Set, not one slot): a control sequence such as Stop and
 * close positions (stop, then one close per position) holds its bot busy
 * from the first call to the last, so a second click cannot start a second
 * run and its line always reports the first run's result.
 */
let busy: ReadonlySet<string> = new Set();
const busyListeners = new Set<() => void>();

function publishBusy(next: Set<string>) {
  busy = next;
  busyListeners.forEach((l) => l());
}

export function isControlBusy(botId: string): boolean {
  return busy.has(botId);
}

/** Runs `fn` with the bot marked busy; a call while it is busy does nothing. */
export async function withControlBusy(botId: string, fn: () => Promise<void>): Promise<void> {
  if (busy.has(botId)) return;
  publishBusy(new Set([...busy, botId]));
  try {
    await fn();
  } finally {
    const next = new Set(busy);
    next.delete(botId);
    publishBusy(next);
  }
}

export function useControlBusy(botId: string): boolean {
  return useSyncExternalStore(
    (l) => {
      busyListeners.add(l);
      return () => busyListeners.delete(l);
    },
    () => busy.has(botId),
  );
}
