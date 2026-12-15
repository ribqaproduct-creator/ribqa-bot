import { useLayoutEffect, useRef } from "react";
import { playMotion } from "@/lib/motionPolicy";

/** How long the curve takes to draw in when a backtest result arrives. */
export const EQUITY_DRAW_MS = 700;

/**
 * Bar-close equity over time, budget as the dashed base line. Inline SVG,
 * shared by the bot detail and the backtest report (styles in StrategyForm.css).
 *
 * `drawKey`: when it is set and changes (a backtest run's result arrived),
 * the curve draws in from left to right once. The bot detail passes none:
 * a 10 s reload is not an event. The reveal is a clip-path wipe, not a
 * stroke-dashoffset: the line uses `vector-effect: non-scaling-stroke`,
 * under which dash lengths are measured on screen, not in path units.
 */
export function EquityChart({
  rows,
  budget,
  label,
  drawKey,
}: {
  rows: { ts: number; equity: number }[];
  budget: number;
  label: string;
  drawKey?: string;
}) {
  const lineRef = useRef<SVGPolylineElement>(null);
  const enough = rows.length >= 2;
  useLayoutEffect(() => {
    if (!drawKey || !enough) return;
    const anim = playMotion(lineRef.current, [{ clipPath: "inset(0 100% 0 0)" }, { clipPath: "inset(0 0 0 0)" }], {
      duration: EQUITY_DRAW_MS,
      easing: "cubic-bezier(0.23, 1, 0.32, 1)",
    });
    return () => anim?.cancel();
  }, [drawKey, enough]);

  if (!enough) return null;
  const xs = rows.map((r) => r.ts);
  const ys = rows.map((r) => r.equity);
  const x0 = xs[0];
  const x1 = xs[xs.length - 1];
  const lo = Math.min(budget, ...ys);
  const hi = Math.max(budget, ...ys);
  const span = hi - lo || 1;
  const X = (v: number) => ((v - x0) / (x1 - x0 || 1)) * 100;
  const Y = (v: number) => 100 - ((v - lo) / span) * 100;
  const pts = rows.map((r) => `${X(r.ts).toFixed(3)},${Y(r.equity).toFixed(3)}`).join(" ");
  return (
    <svg className="ae-equity" viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label={label}>
      <line className="ae-equity__base" x1="0" x2="100" y1={Y(budget)} y2={Y(budget)} />
      <polyline ref={lineRef} className="ae-equity__line" points={pts} />
    </svg>
  );
}
