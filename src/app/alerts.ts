/**
 * In-app alerts, derived in TS from state the desk already polls (bot_status,
 * the health snapshot, trades_list, strategy_list, strategy_pnl) plus the vault
 * auto-lock event. Nothing here is
 * invented: an alert exists only while its source says so.
 */

import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import type { TFunction } from "i18next";
import type { DeskContextValue } from "./DeskProvider";
import { BUDGET_REASONS, groupSkips, isBotFailure, skipParams } from "@/lib/skipNotes";
import { crossedChecks } from "@/lib/riskView";
import { closedToday as cyclesClosedToday, closedTodayParts } from "@/lib/cycleResult";
import i18n, { localeForLanguage } from "@/i18n";
import type { TradeRecord } from "@/lib/ipc/trades/trades";
import type { StrategyLiveView } from "@/lib/ipc/strategy/strategy";

export const ALERT_CATEGORIES = [
  "killSwitch",
  "botError",
  "budget",
  "stopLoss",
  "dealClosed",
  "vaultAutoLock",
  "serverDown",
  "regime",
  "portfolioRisk",
] as const;
export type AlertCategory = (typeof ALERT_CATEGORIES)[number];

export interface DeskAlert {
  key: string;
  category: AlertCategory;
  severity: "danger" | "warn" | "info";
  title: string;
  detail?: string;
  count?: number;
  /** The title already names `count` ("Trades this app did not make: 3"), so no "×3" after it. */
  countInTitle?: boolean;
  /** When the source event happened (UNIX ms), if known. */
  at?: number;
  /** Which money the newest event was: History opens on that scope, where its row is. */
  scope?: "real" | "simulated";
}

/** The page an alert opens (route path and its nav label), or null. */
export function alertTarget(a: Pick<DeskAlert, "key" | "category" | "scope">): { to: string; labelKey: string } | null {
  if (a.key.startsWith("strategyDead:")) return { to: "/bots", labelKey: "nav.allBots" };
  switch (a.category) {
    case "killSwitch":
    case "portfolioRisk":
      return { to: "/risk", labelKey: "nav.risk" };
    case "stopLoss":
    case "dealClosed":
      return { to: a.scope ? `/history?scope=${a.scope}` : "/history", labelKey: "nav.history" };
    case "budget":
    case "botError":
      return { to: "/bots", labelKey: "nav.allBots" };
    case "regime":
      return { to: "/before-you-trade", labelKey: "nav.beforeYouTrade" };
    default:
      return null;
  }
}

/**
 * What makes an alert new to the reader: its key and count. A count that
 * grows (cycles closed today 9 -> 10) is new; the same alert held is not.
 */
export const alertSignature = (a: Pick<DeskAlert, "key" | "count">) => `${a.key}:${a.count ?? 1}`;

/* ---- Vault auto-lock: the gate takes over, so the time is kept for after unlock. ---- */

let autoLockedAt: number | null = null;
const autoLockListeners = new Set<() => void>();

export function recordVaultAutoLock(at: number) {
  autoLockedAt = at;
  autoLockListeners.forEach((l) => l());
}

export function useVaultAutoLockedAt(): number | null {
  return useSyncExternalStore(
    (l) => {
      autoLockListeners.add(l);
      return () => autoLockListeners.delete(l);
    },
    () => autoLockedAt,
  );
}

function utcDayStart(now: number): number {
  const d = new Date(now);
  return Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate());
}

const newestScope = (trades: TradeRecord[]): "real" | "simulated" =>
  trades.reduce((a, b) => (b.closedAt > a.closedAt ? b : a)).live ? "real" : "simulated";

/** DCA / Grid exits that a protective level forced (strategy.exit.*). */
const CYCLE_STOP_EXITS = new Set<string>(["sl", "liq", "stop", "ddstop", "portfolioDd", "dailyStop"]);

/** Current alerts, newest first, at most 20. */
/**
 * `live`: the DCA / Grid real-money views (useStrategyLive). The closed
 * cycles alert counts a Live bot's cycles from them, with the real result;
 * strategy_pnl leaves Live bots out.
 */
export function deriveAlerts(
  ctx: DeskContextValue,
  t: TFunction,
  lockedAt: number | null,
  now = Date.now(),
  live: StrategyLiveView[] = [],
): DeskAlert[] {
  const out: DeskAlert[] = [];
  const s = ctx.desk.status;

  if (ctx.desk.loaded && s.killSwitchTripped) {
    out.push({
      key: "killSwitch",
      category: "killSwitch",
      severity: "danger",
      title: t("alerts.killSwitch"),
      detail: ctx.risk.state
        ? t("alerts.killSwitchDetail", { pct: ctx.risk.state.effectiveDailyLossPct })
        : undefined,
    });
  }
  // Fills this app did not make: a leaked key, or the user trading by hand.
  const foreign = ctx.foreignFill?.liveBuild ? ctx.foreignFill.alarms : [];
  if (foreign.length > 0) {
    const latest = foreign[foreign.length - 1];
    out.push({
      key: "foreignTrades",
      category: "killSwitch",
      severity: "danger",
      title: t("alerts.foreignTrades", { count: foreign.length }),
      detail: [...new Set(foreign.map((f) => f.symbol))].join(", "),
      count: foreign.length,
      countInTitle: true,
      at: latest.detectedMs,
    });
  }
  if (ctx.strategy.risk?.tripped) {
    out.push({
      key: "strategyBreaker",
      category: "killSwitch",
      severity: "danger",
      title: t("alerts.strategyBreaker"),
      detail: t("alerts.strategyBreakerDetail", { pct: ctx.strategy.risk.portfolioDdPct }),
    });
  }
  // The server's /health failed (unknown until the first answer never alerts).
  if (ctx.health?.server.level === "down") {
    out.push({ key: "serverDown", category: "serverDown", severity: "warn", title: t("alerts.serverDown") });
  }
  // Portfolio risk view: a threshold crossed (danger), while it holds.
  for (const { book, check } of crossedChecks(ctx.riskView?.snapshot ?? null)) {
    out.push({
      key: `portfolioRisk:${book}:${check.key}`,
      category: "portfolioRisk",
      severity: "danger",
      title: t(`alerts.portfolioRisk.${check.key}`, {
        value: Math.round(check.value ?? 0),
        threshold: check.threshold,
      }),
      detail: t(book === "real" ? "alerts.portfolioRisk.real" : "alerts.portfolioRisk.paper"),
      at: check.sinceMs ?? undefined,
    });
  }
  if (ctx.desk.loaded && s.btcRegime === "break") {
    out.push({ key: "btcBreak", category: "regime", severity: "warn", title: t("alerts.btcBreak") });
  }

  for (const g of groupSkips(s.recentSkips)) {
    const failure = isBotFailure(g.reason);
    const budget = BUDGET_REASONS.has(g.reason);
    if (!failure && !budget) continue;
    out.push({
      key: `skip:${g.reason}`,
      category: failure ? "botError" : "budget",
      severity: failure ? "danger" : "warn",
      title: t(`bots.skipReasons.${g.reason}`, skipParams(g.latest)),
      detail: g.latest.symbol,
      count: g.count,
      at: g.latest.atMs,
    });
  }

  const today = utcDayStart(now);
  const closedToday = ctx.pnl.trades.filter((tr) => tr.closedAt >= today);
  const slToday = closedToday.filter((tr) => tr.exitReason === "sl");
  if (slToday.length > 0) {
    out.push({
      key: "stopLoss",
      category: "stopLoss",
      severity: "warn",
      title: t("alerts.stopLossToday", { count: slToday.length }),
      count: slToday.length,
      countInTitle: true,
      at: Math.max(...slToday.map((tr) => tr.closedAt)),
      scope: newestScope(slToday),
    });
  }
  if (closedToday.length > 0) {
    out.push({
      key: "dealClosed",
      category: "dealClosed",
      severity: "info",
      title: t("alerts.closedToday", { count: closedToday.length }),
      count: closedToday.length,
      countInTitle: true,
      at: Math.max(...closedToday.map((tr) => tr.closedAt)),
      scope: newestScope(closedToday),
    });
  }
  // DCA / Grid (paper): cycles closed today, those a stop closed, and bots a
  // stop or liquidation ended. They write no trade rows, so the alerts above
  // never saw them.
  const cyclesToday = (ctx.strategy.pnl?.recent ?? []).filter((c) => c.closedAt >= today);
  const stoppedToday = cyclesToday.filter((c) => c.exitReason !== null && CYCLE_STOP_EXITS.has(c.exitReason));
  if (stoppedToday.length > 0) {
    out.push({
      key: "cycleStop",
      category: "stopLoss",
      severity: stoppedToday.some((c) => c.exitReason === "liq") ? "danger" : "warn",
      title: t("alerts.cycleStopsToday", { count: stoppedToday.length }),
      count: stoppedToday.length,
      countInTitle: true,
      at: Math.max(...stoppedToday.map((c) => c.closedAt)),
      scope: "simulated",
    });
  }
  // With what they made: Paper (simulated) and Live (real) apart, never summed.
  const liveIds = new Set(live.filter((v) => v.enabled || v.realQty !== 0).map((v) => v.botId));
  const closedSummary = cyclesClosedToday(ctx.strategy.pnl?.recent, live, liveIds, now);
  const totals = ctx.strategy.pnl?.totals;
  // The paper totals cover every cycle of the day (the recent list is capped).
  if (totals) closedSummary.paper = { count: totals.todayCycles, net: totals.todayQuote };
  const closedCycles = closedSummary.paper.count + closedSummary.live.count + closedSummary.live.pending;
  if (closedCycles > 0) {
    const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
    out.push({
      key: "cycleClosed",
      category: "dealClosed",
      severity: "info",
      title: t("alerts.cyclesClosedToday", { count: closedCycles }),
      detail: closedTodayParts(t, locale, closedSummary).join(" · "),
      count: closedCycles,
      countInTitle: true,
      scope: closedSummary.latest?.real ? "real" : "simulated",
      at: closedSummary.latest?.facts.closedAt ?? (cyclesToday.length > 0 ? Math.max(...cyclesToday.map((c) => c.closedAt)) : undefined),
    });
  }
  for (const b of ctx.strategy.bots ?? []) {
    if (b.runState !== "dead") continue;
    out.push({
      key: `strategyDead:${b.id}`,
      category: "botError",
      severity: "danger",
      title: t("alerts.strategyDead", { name: b.name }),
      detail: b.deadReason ? t(`strategy.exit.${b.deadReason}`, { defaultValue: b.deadReason }) : undefined,
    });
  }

  if (lockedAt !== null) {
    out.push({ key: "vaultAutoLock", category: "vaultAutoLock", severity: "info", title: t("alerts.vaultAutoLocked"), at: lockedAt });
  }

  const rank = { danger: 0, warn: 1, info: 2 } as const;
  return out.sort((a, b) => rank[a.severity] - rank[b.severity] || (b.at ?? now) - (a.at ?? now)).slice(0, 20);
}

/* ---- Which categories the user wants to see (Settings > Notifications). ---- */

const PREFS_KEY = "aleph-edge-notify";
type Prefs = Record<AlertCategory, boolean>;
const ALL_ON = Object.fromEntries(ALERT_CATEGORIES.map((c) => [c, true])) as Prefs;

let prefs: Prefs = ALL_ON;
let storageBlocked = false;
try {
  const raw = localStorage.getItem(PREFS_KEY);
  if (raw) prefs = { ...ALL_ON, ...(JSON.parse(raw) as Partial<Prefs>) };
} catch {
  storageBlocked = true;
}
const prefListeners = new Set<() => void>();

export function useAlertPrefs(): {
  prefs: Prefs;
  storageBlocked: boolean;
  setPref: (c: AlertCategory, on: boolean) => void;
} {
  const current = useSyncExternalStore(
    (l) => {
      prefListeners.add(l);
      return () => prefListeners.delete(l);
    },
    () => prefs,
  );
  const [blocked, setBlocked] = useState(storageBlocked);
  const setPref = useCallback((c: AlertCategory, on: boolean) => {
    prefs = { ...prefs, [c]: on };
    try {
      localStorage.setItem(PREFS_KEY, JSON.stringify(prefs));
    } catch {
      storageBlocked = true;
      setBlocked(true);
    }
    prefListeners.forEach((l) => l());
  }, []);
  return { prefs: current, storageBlocked: blocked, setPref };
}

/** Re-renders every `ms` so ages and "today" stay current. */
export function useNow(ms = 30_000): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), ms);
    return () => window.clearInterval(id);
  }, [ms]);
  return now;
}
