/**
 * Signal types (mirror src-tauri/src/signal/model.rs). Signals were retired on
 * 3 Nov 2026 and since 0.3.24 the desk no longer connects the signal stream;
 * the types remain because positions, trades and New trade still carry
 * them. `Signal` is the JSON object of one stream event, field for field
 * (snake_case, as Rust passed the backend's JSON through).
 */

export type SignalDirection = "long" | "short";
/** Known values as of this writing — the wire field itself accepts any string the engine sends. */
export type SignalMode = "smc_only" | "ind_only" | "hybrid";

export interface ConfluenceItem {
  source: string;
  score: number;
  weighted: number;
}

export interface Signal {
  id: string;
  symbol: string;
  timeframe?: string;
  /** "spot" | "futures": the Binance market it was published on. Absent on older payloads. */
  market_type?: string | null;
  direction: SignalDirection;
  mode: string;
  entry: number;
  tp: number[];
  sl: number;
  confidence: number;
  regime?: string;
  confluence: ConfluenceItem[];
  /** Most-specific matched confluence combo ("stophunt_snap", …); what the bots' combo filter matches. */
  combo?: string | null;
  rr: number;
  investment_score?: number;
  expires_at: string;
  created_at: string;
  /** True when this signal replaced an earlier, regenerated one. */
  regenerated?: boolean;
  regenerated_at?: string;
  /** Snake_case: mirrors the Rust engine's management-plan struct, not a shape we designed. */
  management_plan?: {
    breakeven_at_r: number | null;
    partial_at_r: number | null;
    partial_fraction: number | null;
  } | null;
  /** Opaque debugging/telemetry payload; not rendered anywhere in the UI. */
  instrumentation?: Record<string, unknown> | null;
}
