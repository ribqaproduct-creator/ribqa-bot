/**
 * What a closed DCA / Grid cycle earned or lost, in words (owner's testnet,
 * 14 Dec 2026: a Live cycle closed at take profit and nothing said what it
 * earned). One source for the Log line, the bot's State panel, the bot list,
 * Positions and the alert.
 *
 * A Paper bot's result is its simulated cycle after the simulated fees and
 * funding. A Live bot's result is the real one, from the fills the mirror
 * recorded on the exchange (strategy_live.rs `real_cycles`) with the fee
 * estimated at the 0.05% taker rate; the full-size simulation follows it,
 * marked as the app's estimate. Simulated money is never shown as real, and
 * a real result that has not been read yet says so.
 */
import type { TFunction } from "i18next";
import { formatPnl, formatSignedPercent, formatTableTime, NO_VALUE } from "@/lib/format";
import type { ClosedCycleRow, RealCycle, StrategyBotView, StrategyKind, StrategyLiveView, StrategyNote, StrategySide } from "@/lib/ipc/strategy/strategy";
import { utcDayStart } from "@/lib/tradeStats";

/**
 * After a Live cycle's simulated close the mirror still has to send the
 * close and read it back. Until then (and while a real position of the
 * cycle is still open) the real result is "pending sync"; past this, a
 * cycle with no real fill at all never had a real order.
 */
export const REAL_SYNC_GRACE_MS = 10 * 60_000;

/** One closed cycle as the UI needs it. */
export interface ClosedCycleFacts {
  seq: number;
  /** Exit reason code (`strategy.exit.*`), null when not recorded. */
  reason: string | null;
  closedAt: number;
  /** The simulated cycle's net result (USDT) and its % of the bot's budget. */
  simNet: number | null;
  simPct: number | null;
}

/** The real side of a Live cycle. */
export type RealResult = { state: "known"; cycle: RealCycle } | { state: "pending" } | { state: "none" };

const num = (s: string | undefined): number | null => {
  if (s === undefined || s.trim() === "") return null;
  const n = Number(s);
  return Number.isFinite(n) ? n : null;
};

/**
 * A `cycleClosed` note's detail: `reason|seq|net|pct` (Rust
 * walk::closed_note_detail). A note from before 0.4.0 carries the reason
 * alone: null, and the caller keeps the plain line.
 */
export function parseClosedNote(n: Pick<StrategyNote, "detail" | "atMs">): ClosedCycleFacts | null {
  const parts = (n.detail ?? "").split("|");
  if (parts.length < 4) return null;
  const seq = num(parts[1]);
  if (seq === null) return null;
  return { seq, reason: parts[0] || null, closedAt: n.atMs, simNet: num(parts[2]), simPct: num(parts[3]) };
}

/** The facts of a closed-cycle row (strategy_pnl). */
export function rowFacts(r: ClosedCycleRow): ClosedCycleFacts {
  return { seq: r.seq, reason: r.exitReason, closedAt: r.closedAt, simNet: r.pnlQuote, simPct: r.pnlPctBudget };
}

/** The mirror's record of cycle `seq`, if it sent any order for it. */
export function realCycleOf(live: StrategyLiveView | null | undefined, seq: number): RealCycle | null {
  return live?.cycles?.find((c) => c.seq === seq) ?? null;
}

/**
 * Whether cycle `seq` of a bot is a Live cycle: the bot is on real money
 * now, or the mirror recorded a real fill for that cycle (a bot switched
 * back to Paper keeps its real history).
 */
export function isLiveCycle(liveNow: boolean, live: StrategyLiveView | null | undefined, seq: number): boolean {
  return liveNow || realCycleOf(live, seq) !== null;
}

/** The real result of a Live cycle that closed at `closedAt` (see REAL_SYNC_GRACE_MS). */
export function realResultFor(live: StrategyLiveView | null | undefined, seq: number, closedAt: number, now: number): RealResult {
  const c = realCycleOf(live, seq);
  if (c?.closed) return { state: "known", cycle: c };
  if (c || now - closedAt < REAL_SYNC_GRACE_MS) return { state: "pending" };
  return { state: "none" };
}

const money = (v: number | null, locale: string) => (v === null ? NO_VALUE : formatPnl(v, locale).text);

/**
 * The result part of a closed cycle's line. `real` null: a Paper bot. For a
 * Live bot the real figure comes first and the simulation is named as the
 * app's full-size estimate.
 */
export function cycleResultText(t: TFunction, locale: string, f: ClosedCycleFacts, real: RealResult | null): string {
  const sim = money(f.simNet, locale);
  if (real === null) {
    return f.simPct === null
      ? t("strategy.closed.paperNoPct", { amount: sim })
      : t("strategy.closed.paper", { amount: sim, pct: formatSignedPercent(f.simPct, locale) });
  }
  if (real.state === "known") return t(real.cycle.feesReal ? "strategy.closed.liveSettled" : "strategy.closed.live", { amount: money(real.cycle.netUsdt, locale), sim });
  if (real.state === "pending") return t("strategy.closed.livePending", { sim });
  return t("strategy.closed.liveNone", { sim });
}

/** "Cycle #3 closed (Take profit): +0.52 USDT (real), fees estimated · …" */
export function closedCycleLine(t: TFunction, locale: string, f: ClosedCycleFacts, real: RealResult | null): string {
  const result = cycleResultText(t, locale, f, real);
  return f.reason
    ? t("strategy.closed.line", { seq: f.seq, reason: t(`strategy.exit.${f.reason}`, { defaultValue: f.reason }), result })
    : t("strategy.closed.lineNoReason", { seq: f.seq, result });
}

/** "#3 · Take profit · 14:02": the row's when and why. */
export function closedCycleMeta(t: TFunction, locale: string, f: ClosedCycleFacts, now = Date.now()): string {
  return t("strategy.closed.rowMeta", {
    seq: f.seq,
    reason: f.reason ? t(`strategy.exit.${f.reason}`, { defaultValue: f.reason }) : NO_VALUE,
    time: formatTableTime(f.closedAt, locale, now),
  });
}

/** The figure that sets a result's colour: the real one for a Live cycle, null while unknown. */
export function resultTone(f: ClosedCycleFacts, real: RealResult | null): number | null {
  if (real === null) return f.simNet;
  return real.state === "known" ? real.cycle.netUsdt : null;
}

/** A Live cycle's facts from the mirror's record (its simulated close), or null while the simulation still runs it. */
export function liveFacts(c: RealCycle): ClosedCycleFacts | null {
  if (!c.sim) return null;
  return { seq: c.seq, reason: c.sim.exitReason, closedAt: c.sim.closedAt, simNet: c.sim.netUsdt, simPct: c.sim.pctBudget };
}

/** The real side of a mirrored cycle whose simulation closed: known once its real fills net to zero. */
export function liveResult(c: RealCycle): RealResult {
  return c.closed ? { state: "known", cycle: c } : { state: "pending" };
}

export interface LastClosed {
  facts: ClosedCycleFacts;
  /** Null: a Paper cycle. */
  real: RealResult | null;
}

/**
 * A bot's newest closed cycle. Live: the newest mirrored cycle whose
 * simulation closed, from the mirror's record (`strategy_pnl` leaves Live
 * bots out). Paper: the desk's recent list (newest first), without the
 * cycles the mirror traded. A bot on Paper again shows whichever is newer.
 */
export function lastClosedFor(
  botId: string,
  liveNow: boolean,
  live: StrategyLiveView | null | undefined,
  recent: ClosedCycleRow[] | null | undefined,
): LastClosed | null {
  const mirrored = (live?.cycles ?? []).filter((c) => c.sim !== null).sort((a, b) => b.seq - a.seq)[0];
  const liveLast: LastClosed | null = mirrored ? { facts: liveFacts(mirrored)!, real: liveResult(mirrored) } : null;
  // A bot back on Paper: its newer paper cycle wins over an older Live one.
  const row = liveNow ? undefined : recent?.find((r) => r.botId === botId && !realCycleOf(live, r.seq));
  const paperLast: LastClosed | null = row ? { facts: rowFacts(row), real: null } : null;
  if (liveLast && paperLast) return paperLast.facts.closedAt > liveLast.facts.closedAt ? paperLast : liveLast;
  return liveLast ?? paperLast;
}

/** One closed cycle as History lists it: a paper one, or a Live one with its real result. */
export interface HistoryCycle {
  botId: string;
  botName: string;
  /** Null for a real cycle whose bot has no record left. */
  kind: StrategyKind | null;
  symbol: string;
  side: StrategySide | null;
  seq: number;
  closedAt: number;
  exitReason: string | null;
  /** Net result, USDT; null while the exchange result of a Live cycle is not read yet. */
  net: number | null;
  real: boolean;
  /** The bot was deleted; its history stays. */
  archived: boolean;
}

export const paperHistoryCycle = (c: ClosedCycleRow): HistoryCycle => ({ ...c, net: c.pnlQuote, real: false });

/**
 * Every closed Live cycle the mirror reports, newest first. A cycle counts
 * as closed once its simulation closed (a grid's real fills net to zero in
 * the middle of a cycle too); its result is the real fills' net, or null
 * until the exchange close is read back. Never the simulated figure.
 */
export function realHistoryCycles(views: StrategyLiveView[], bots: StrategyBotView[] | null): HistoryCycle[] {
  return views
    .flatMap((v) => {
      const bot = bots?.find((b) => b.id === v.botId);
      return (v.cycles ?? []).flatMap((c): HistoryCycle[] => {
        const facts = liveFacts(c);
        if (!facts) return [];
        return [
          {
            botId: v.botId,
            botName: bot?.name ?? v.label?.name ?? v.botId,
            kind: bot?.kind ?? v.label?.kind ?? null,
            symbol: v.symbol ?? bot?.symbol ?? NO_VALUE,
            side: bot?.side ?? v.label?.side ?? null,
            seq: c.seq,
            closedAt: facts.closedAt,
            exitReason: facts.reason,
            net: c.closed ? c.netUsdt : null,
            real: true,
            archived: bots !== null && !bot,
          },
        ];
      });
    })
    .sort((a, b) => b.closedAt - a.closedAt);
}

/** What a list of closed cycles adds up to; a result still syncing is counted, not summed. */
export function cycleTotals(rows: HistoryCycle[], dayStart: number): { cycles: number; net: number; today: number; pending: number } {
  return rows.reduce(
    (n, c) => ({
      cycles: n.cycles + 1,
      net: n.net + (c.net ?? 0),
      today: n.today + (c.closedAt >= dayStart ? (c.net ?? 0) : 0),
      pending: n.pending + (c.net === null ? 1 : 0),
    }),
    { cycles: 0, net: 0, today: 0, pending: 0 },
  );
}

export interface ClosedTodaySummary {
  /** Paper bots: count and simulated net. */
  paper: { count: number; net: number };
  /** Live bots: cycles whose real result is known, their real net; and those still syncing. */
  live: { count: number; net: number; pending: number; settled: boolean };
  /** The newest cycle closed today. */
  latest: (LastClosed & { botId: string }) | null;
}

/**
 * Cycles closed since the UTC day start, Paper and Live apart. Paper: the
 * desk's recent list (a live build leaves Live bots out of it; any row of a
 * Live bot is skipped here too). Live: the mirror's record, by the
 * simulated close time; its simulated figure is never added to either sum,
 * its real result is, once read.
 */
export function closedToday(
  recent: ClosedCycleRow[] | null | undefined,
  views: StrategyLiveView[],
  liveIds: ReadonlySet<string>,
  now = Date.now(),
): ClosedTodaySummary {
  const today = utcDayStart(now);
  const out: ClosedTodaySummary = { paper: { count: 0, net: 0 }, live: { count: 0, net: 0, pending: 0, settled: true }, latest: null };
  const consider = (botId: string, l: LastClosed) => {
    if (out.latest === null || l.facts.closedAt > out.latest.facts.closedAt) out.latest = { ...l, botId };
  };
  for (const r of recent ?? []) {
    if (r.closedAt < today) continue;
    const view = views.find((v) => v.botId === r.botId);
    if (isLiveCycle(liveIds.has(r.botId), view, r.seq)) continue;
    out.paper.count += 1;
    out.paper.net += r.pnlQuote;
    consider(r.botId, { facts: rowFacts(r), real: null });
  }
  for (const v of views) {
    for (const c of v.cycles ?? []) {
      const facts = liveFacts(c);
      if (!facts || facts.closedAt < today) continue;
      const real = liveResult(c);
      if (real.state === "known") {
        out.live.count += 1;
        out.live.net += real.cycle.netUsdt;
        out.live.settled &&= real.cycle.feesReal === true;
      } else {
        out.live.pending += 1;
      }
      consider(v.botId, { facts, real });
    }
  }
  return out;
}

/** The summary's parts in words: Paper, Live and still syncing, each only when present. */
export function closedTodayParts(t: TFunction, locale: string, s: ClosedTodaySummary): string[] {
  const parts: string[] = [];
  if (s.paper.count > 0) parts.push(t("strategy.closed.todayPaper", { count: s.paper.count, amount: money(s.paper.net, locale) }));
  if (s.live.count > 0) parts.push(t(s.live.settled ? "strategy.closed.todayLiveSettled" : "strategy.closed.todayLive", { count: s.live.count, amount: money(s.live.net, locale) }));
  if (s.live.pending > 0) parts.push(t("strategy.closed.todayPending", { count: s.live.pending }));
  return parts;
}
