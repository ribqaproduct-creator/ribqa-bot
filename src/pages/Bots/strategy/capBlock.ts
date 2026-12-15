import type { TFunction } from "i18next";
import { formatNumber } from "@/lib/format";
import type { StrategyBotView, StrategyRiskView } from "@/lib/ipc/strategy/strategy";

/**
 * The DCA/Grid budget cap as it stands for a new bot (8 Dec 2026, owner's
 * TESTNET report "Create and start never becomes active"): the cap, what
 * the bots that hold a reservation take, what is left, and which bots those
 * are. Rust reserves the budget of a running bot or one with an open cycle
 * (`StrategyManager::reserved_budget`).
 */
export interface CapBlock {
  cap: number;
  reserved: number;
  /** Free under the cap now, never below 0. */
  free: number;
  budget: number;
  /** The bots holding the reservation, largest budget first, then by name. */
  bots: { name: string; budget: number }[];
  /** No budget the cap allows clears the form's minimum. */
  minAboveFree: boolean;
  /** Create (stopped) is still allowed: the budget is within the cap itself. */
  saveAllowed: boolean;
}

/**
 * The block above the New bot form, or null when the cap does not stop a
 * start. Null too while the risk settings or the bot list are unread.
 */
export function capBlock(
  risk: StrategyRiskView | null,
  bots: StrategyBotView[] | null,
  budget: number,
  minBudget: number | null,
): CapBlock | null {
  if (!risk || !bots) return null;
  const cap = (risk.balance * risk.budgetCapPct) / 100;
  const free = Math.max(0, cap - risk.reservedBudget);
  const startBlocked = budget > free + 1e-9;
  const minAboveFree = minBudget !== null && minBudget > free + 1e-9;
  if (!startBlocked && !minAboveFree) return null;
  const holders = bots
    .filter((b) => b.acceptingNewCycles || b.openCycle !== null)
    .map((b) => ({ name: b.name, budget: b.budget }))
    .sort((a, b) => b.budget - a.budget || a.name.localeCompare(b.name));
  return { cap, reserved: risk.reservedBudget, free, budget, bots: holders, minAboveFree, saveAllowed: budget <= cap + 1e-9 };
}

const whole = (v: number, locale: string) => formatNumber(v, locale, { maximumFractionDigits: 2 });

/**
 * The block's two text lines: who holds the cap, then the free amount
 * against this bot's budget. The minimum budget is a line of its own
 * (`minimumLine`), never folded into these.
 */
export function capBlockLines(t: TFunction, b: CapBlock, locale: string): { headline: string; facts: string } {
  const reached = b.free <= 0.005;
  const list = b.bots.map((x) => `${x.name} ${whole(x.budget, locale)}`).join(", ");
  const params = { reserved: whole(b.reserved, locale), cap: whole(b.cap, locale), count: b.bots.length, bots: list };
  const headline =
    b.bots.length === 0
      ? t("strategy.capBlock.none", { cap: whole(b.cap, locale) })
      : t(`strategy.capBlock.${reached ? "reached" : "partial"}${b.bots.length === 1 ? "One" : ""}`, params);
  const facts = t("strategy.capBlock.facts", { free: whole(b.free, locale), budget: whole(b.budget, locale) });
  return { headline, facts };
}
