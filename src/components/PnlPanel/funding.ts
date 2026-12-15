import type { TradeRecord } from "@/lib/ipc/trades/trades";

/**
 * Funding on a closed trade, as the trade history shows it. Only TradingView
 * and Pine paper closes from 8 Dec 2026 carry it (`record::paper_trade_record`):
 * `fundingPct` is what the hold paid, % of capital (positive = paid), and
 * `fundingMissing` says the funding history could not be read, so 0 was
 * charged. Every other row has neither.
 */
export type TradeFunding =
  | { kind: "none" }
  | { kind: "missing" }
  /** `effectPct` is the effect on the trade's result: paid funding is negative. */
  | { kind: "known"; effectPct: number };

export function tradeFunding(tr: Pick<TradeRecord, "fundingPct" | "fundingMissing">): TradeFunding {
  if (tr.fundingMissing) return { kind: "missing" };
  if (tr.fundingPct != null && Number.isFinite(tr.fundingPct)) return { kind: "known", effectPct: tr.fundingPct === 0 ? 0 : -tr.fundingPct };
  return { kind: "none" };
}

/** The funding column is shown only when a listed trade has funding to report. */
export function anyFunding(trades: Pick<TradeRecord, "fundingPct" | "fundingMissing">[]): boolean {
  return trades.some((tr) => tradeFunding(tr).kind !== "none");
}
