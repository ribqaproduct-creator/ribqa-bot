import type { TFunction } from "i18next";
import i18n from "@/i18n";
import { localizeError } from "@/lib/errorText";
import { closedCycleLine, isLiveCycle, parseClosedNote, realResultFor } from "@/lib/cycleResult";
import { formatNumber, formatPrice, formatTableTime } from "@/lib/format";
import { localeForLanguage } from "@/i18n";
import {
  parseStrategyError,
  type CycleRow,
  type Preset,
  type PresetUniverse,
  type RunState,
  type StrategyBotView,
  type StrategyLiveView,
  type StrategyNote,
  PILOT_STRATEGY_USDT,
} from "@/lib/ipc/strategy/strategy";

/**
 * The Live panel's pilot line. The ratio shows only once the mirror has
 * sized the open cycle; before that the size is set when the cycle opens,
 * so it never reads "100%" for a cycle the pilot will shrink (owner's
 * testnet, 14 Dec 2026: "3 cycles left at 100%", then a 6% cycle).
 */
export function pilotLine(t: TFunction, live: Pick<StrategyLiveView, "pilotCyclesLeft" | "cycleFactor">, locale: string): string {
  if (live.cycleFactor !== null && live.cycleFactor > 0) {
    const pct = live.cycleFactor * 100;
    return t("strategy.live.pilot", {
      count: live.pilotCyclesLeft,
      // One decimal under 10% (0.5%, 6.3%), never a bare "0" or "1%" for a
      // half-percent pilot; whole numbers from 10%.
      pct: formatNumber(pct, locale, pct < 1 ? { maximumSignificantDigits: 1 } : { maximumFractionDigits: pct < 10 ? 1 : 0 }),
    });
  }
  return t("strategy.live.pilotPending", { count: live.pilotCyclesLeft, usdt: formatNumber(PILOT_STRATEGY_USDT, locale) });
}

/**
 * Renders a Rust strategy error ("code" or "code|field") through
 * `strategy.errors.*`. An unknown code falls back to the raw text, so a new
 * Rust code is still visible instead of a generic failure.
 */
export function strategyErrorText(t: TFunction, raw: string): string {
  const { code, field } = parseStrategyError(raw);
  // "budgetCapReached|<field>|<free>|<limit>": the amounts in USDT.
  const [, , free, limit] = raw.split("|");
  if (code === "budgetCapReached" && free !== undefined && limit !== undefined) {
    return t("strategy.errors.budgetCapDetail", { free, limit });
  }
  // "liveOrderBelowMinNotional|<min>|<price>": the symbol's smallest
  // accepted order and the price it was computed at.
  const [, min, price] = raw.split("|");
  if (code === "liveOrderBelowMinNotional" && min !== undefined && price !== undefined) {
    return t("strategy.errors.liveOrderBelowMinAt", { min, price });
  }
  // "paperOrderBelowSymbolMin|<min>|<price>": paper and backtest apply the
  // symbol's own smallest order (lot step, minQty, MIN_NOTIONAL).
  if (code === "paperOrderBelowSymbolMin" && min !== undefined && price !== undefined) {
    return t("strategy.errors.paperOrderBelowSymbolMinAt", { min, price });
  }
  // "liveTpBelowTakerFees|<tp>|<min>" / "liveGridStepBelowTakerFees|<net>|<min>":
  // the Live switch judges both legs at market (taker fee plus slippage).
  if ((code === "liveTpBelowTakerFees" || code === "liveGridStepBelowTakerFees") && min !== undefined && price !== undefined) {
    return t(`strategy.errors.${code}At`, { value: min, min: price });
  }
  // "liveStopPastLiquidation|<leverage>|<highest that works>".
  if (code === "liveStopPastLiquidation" && min !== undefined && price !== undefined) {
    return t("strategy.errors.liveStopPastLiquidation", { lev: min, max: price });
  }
  // "stopMarginPastLiquidation|<field>|<max L>": the largest L at this leverage.
  const [, , maxL] = raw.split("|");
  if (code === "stopMarginPastLiquidation" && maxL !== undefined) {
    return t("strategy.errors.stopMarginPastLiquidationAt", { max: maxL });
  }
  // "code|detail": the detail fills {{detail}} (a minimum, the word to type).
  return t(`strategy.errors.${code}`, { defaultValue: raw, detail: field ?? "" });
}

/** "code|detail" -> `backtest.errors.<code>`, else the strategy validation text. */
export function backtestErrorText(t: TFunction, raw: string): string {
  const [code, ...rest] = raw.split("|");
  const detail = rest.join("|").trim();
  const key = `backtest.errors.${code.trim()}`;
  if (!i18n.exists(key)) return strategyErrorText(t, raw);
  const text = t(key);
  return detail ? `${text} (${detail})` : text;
}

/**
 * A Rust refusal of the config being edited. The min-notional refusal names
 * the budget that passes (`minBudget` from the preview or validation).
 */
export function configErrorText(t: TFunction, raw: string, minBudget: number | null, locale: string): string {
  if (parseStrategyError(raw).code === "budgetBelowMinNotional" && minBudget !== null) {
    return t("strategy.errors.budgetBelowMinNotionalMin", {
      min: formatNumber(minBudget, locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 }),
    });
  }
  return strategyErrorText(t, raw);
}

/** A preset's pair selection as text: "Top 5 …", or "ranked 6 to 15" when it skips the top. */
export function universeText(t: TFunction, u: PresetUniverse): string {
  return t(`strategy.preset.universe.${u.rule}${u.rankFrom > 1 ? "Ranked" : ""}`, {
    n: u.topN,
    from: u.rankFrom,
    days: u.volumeWindowDays,
  });
}

/** The template's name in the user's language; the config name otherwise. */
export function presetName(t: TFunction, p: Preset): string {
  return presetIdName(t, p.id, p.config.name);
}

/** The name of a template known only by its id (a stored bot, a server list). */
export function presetIdName(t: TFunction, id: string, fallback: string = id): string {
  return t(`strategy.preset.names.${id}`, { defaultValue: fallback });
}

/**
 * A closed cycle's own net P&L, USDT: realized (gross) minus fees and
 * funding, as strategy_stats counts it. Never the stored % times today's
 * budget, which misstates every cycle closed before a budget edit. Null for
 * an open cycle.
 */
export function cycleNetQuote(r: Pick<CycleRow, "closedAt" | "realizedQuote" | "feesQuote" | "fundingQuote">): number | null {
  return r.closedAt === null ? null : r.realizedQuote - r.feesQuote - r.fundingQuote;
}

/** What a note line needs to know about the bot's real money (Live DCA / Grid). */
export interface NoteLiveContext {
  /** The bot is on real money now. */
  liveNow: boolean;
  live: StrategyLiveView | null;
  now?: number;
}

/**
 * A note line: `strategy.notes.<key>`. A closed cycle names its exit and
 * result (`@/lib/cycleResult`): for a Live bot the real one first, from
 * `live`; without `live` the bot is read as Paper.
 * A cycle that fails to open notes the Rust refusal code itself
 * (driver.rs `Err(code) => notes.push((code, None))`: ladderExceedsBudget,
 * gridBadRange, …), so a key missing under notes is read under
 * `strategy.errors.*` before falling back to the raw code.
 */
export function strategyNoteText(t: TFunction, n: Pick<StrategyNote, "key" | "detail"> & { atMs?: number }, ctx?: NoteLiveContext): string {
  if (n.key === "cycleClosed" && n.detail) {
    const facts = parseClosedNote({ detail: n.detail, atMs: n.atMs ?? 0 });
    if (facts) {
      const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
      const live = ctx && isLiveCycle(ctx.liveNow, ctx.live, facts.seq) ? realResultFor(ctx.live, facts.seq, facts.closedAt, ctx.now ?? Date.now()) : null;
      return closedCycleLine(t, locale, facts, live);
    }
    return t("strategy.notes.cycleClosed", { reason: t(`strategy.exit.${n.detail}`, { defaultValue: n.detail }) });
  }
  // A live bot halted with a real position: "<qty> <symbol>".
  if (n.key === "liveHaltedPositionOpen") {
    return t("strategy.notes.liveHaltedPositionOpen", { position: n.detail ?? "" });
  }
  // Paper below the symbol's own minimum order: "<min USDT>".
  if (n.key === "symbolMinimumNotMet") {
    return t("strategy.notes.symbolMinimumNotMet", { min: n.detail ?? "?" });
  }
  // Start: what the bot waits for. firstBar: "<ms>" of the first check;
  // priceCross: "<price>|<up|down>".
  if (n.key === "waitingFirstBar" && n.detail) {
    const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
    return t("strategy.notes.waitingFirstBar", { time: formatTableTime(Number(n.detail), locale) });
  }
  if (n.key === "waitingPriceCross" && n.detail) {
    const [price, dir] = n.detail.split("|");
    const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
    return t(dir === "down" ? "strategy.notes.waitingPriceCrossDown" : "strategy.notes.waitingPriceCrossUp", {
      price: formatPrice(Number(price), locale),
    });
  }
  // A bot kept Stopped after a restart: the Start check it failed.
  if (n.key === "resumeRefused") {
    return t("strategy.notes.resumeRefused", { reason: n.detail ? strategyErrorText(t, n.detail) : "" });
  }
  const text = i18n.exists(`strategy.notes.${n.key}`)
    ? t(`strategy.notes.${n.key}`, { reason: "" })
    : t(`strategy.errors.${n.key}`, { defaultValue: n.key });
  return n.detail && (n.key === "storeReadFailed" || n.key === "storeWriteFailed")
    ? `${text} (${localizeError(n.detail)})`
    : text;
}

/**
 * A bot that never ran: no cycle closed or open, and not accepting new ones.
 * New DCA / Grid bots are created stopped, so their first action is Start;
 * Resume is for a bot that ran and was paused.
 */
export function neverStarted(v: Pick<StrategyBotView, "acceptingNewCycles" | "cyclesDone" | "openCycle">): boolean {
  return !v.acceptingNewCycles && v.cyclesDone === 0 && v.openCycle === null;
}

export const RUN_TONE: Record<RunState, "running" | "waiting" | "paused" | "stopped" | "error"> = {
  inCycle: "running",
  armed: "waiting",
  paused: "paused",
  stopped: "stopped",
  dead: "error",
};

/**
 * The state label a person reads. A stopped bot still managing its open
 * cycle is "Paused: no new entries", not "In cycle", because Pause was
 * pressed and no new cycle will open.
 */
export function runStateText(t: TFunction, v: StrategyBotView): string {
  if (v.runState === "dead") {
    return v.deadReason
      ? t("strategy.state.deadReason", { reason: t(`strategy.exit.${v.deadReason}`, { defaultValue: v.deadReason }) })
      : t("strategy.state.dead");
  }
  if (v.runState === "paused" && v.pauseReason) {
    return t("strategy.state.pausedReason", { reason: t(`strategy.notes.${v.pauseReason}`, { defaultValue: v.pauseReason }) });
  }
  // Same words as the bot's control chip (strategyControlState), 13 Dec 2026.
  if (v.openCycle && !v.acceptingNewCycles) return t("botControl.state.pausedOpen");
  if (v.runState === "stopped" && v.stopPause) return t("strategy.state.stoppedAfterStop");
  return t(`strategy.state.${v.runState}`);
}

export function sideText(t: TFunction, side: string): string {
  return t(`strategy.side.${side}`, { defaultValue: side });
}

/**
 * What an Armed bot with no cycle waits for (Rust driver::waiting): the
 * next 1-minute bar close it checks at, a price cross, or the pause after
 * a cycle. Null when the bot is not waiting.
 */
export function waitingText(t: TFunction, w: StrategyBotView["waiting"], locale: string): string | null {
  if (!w) return null;
  const time = formatTableTime(w.atMs, locale);
  if (w.reason === "priceCross" && w.price !== null) {
    return t(w.direction === "down" ? "strategy.waiting.priceCrossDown" : "strategy.waiting.priceCrossUp", {
      price: formatPrice(w.price, locale),
      time,
    });
  }
  return t(w.reason === "cooldown" ? "strategy.waiting.cooldown" : "strategy.waiting.nextBar", { time });
}
