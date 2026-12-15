import { useEffect, useRef, type CSSProperties } from "react";
import { useMotion } from "@/lib/motionHooks";
import "./LensMark.css";

/**
 * How the mark moves.
 * - "signature": the ring draws, the dot appears, then small dots around the
 *   ring pulse once in sequence (~1.2 s). Runs once per mount, never loops.
 * - "running": a slow, subtle pulse of the dot. Only while at least one bot
 *   is actually running; the caller decides that from real bot state.
 * - "static": no motion.
 */
export type LensMarkAnimation = "signature" | "running" | "static";

interface LensMarkProps {
  /** Rendered width and height in CSS px. */
  size?: number;
  animate?: LensMarkAnimation;
  /** Accessible name. Without it the mark is decorative (aria-hidden). */
  label?: string;
}

/** The signature plays once per launch, not on every mount of a loading screen. */
let signaturePlayed = false;

/** Tests only. */
export function resetLensSignature() {
  signaturePlayed = false;
}

// The ring is a 300° arc (gap at the bottom) on a 48 grid: centre 24, radius 17.
const RING = "M15.5 38.72A17 17 0 1 1 32.5 38.72";
// Signature dots sit just outside the ring, spread along the arc from the
// left end (120°) clockwise over the top to the right end (60°).
const SEQ_DOTS = [0, 1, 2, 3, 4].map((i) => {
  const deg = 120 + (300 * (i + 0.5)) / 5;
  const rad = (deg * Math.PI) / 180;
  return { cx: +(24 + 21.5 * Math.cos(rad)).toFixed(2), cy: +(24 + 21.5 * Math.sin(rad)).toFixed(2) };
});

/**
 * The ribqa bot "Lens" mark: an open ring around a dot. Colours come from the
 * brand tokens --lens-ring and --lens-dot (tokens.css, per theme), falling
 * back to --text and --accent. prefers-reduced-motion always renders it static.
 */
export function LensMark({ size = 20, animate = "static", label }: LensMarkProps) {
  // Motion Full and a visible window, else the finished mark (motionPolicy.ts:
  // the in-app setting, the OS reduce preference, document visibility).
  const motion = useMotion();
  // Decided on the first render of this mount and kept, so a re-render
  // mid-signature does not cut it short.
  const firstSignature = useRef<boolean | null>(null);
  if (firstSignature.current === null) firstSignature.current = !signaturePlayed;
  const wantsSignature = animate === "signature" && firstSignature.current;
  useEffect(() => {
    if (wantsSignature && motion.animate) signaturePlayed = true;
  }, [wantsSignature, motion.animate]);
  const asked: LensMarkAnimation = animate === "signature" && !wantsSignature ? "static" : animate;
  const mode: LensMarkAnimation = motion.animate ? asked : "static";

  return (
    <svg
      className="lens-mark"
      data-animate={mode}
      width={size}
      height={size}
      viewBox="0 0 48 48"
      fill="none"
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
    >
      <path className="lens-mark__ring" d={RING} pathLength={1} strokeWidth={4} strokeLinecap="round" />
      <circle className="lens-mark__dot" cx={24} cy={24} r={5.5} />
      {mode === "signature"
        ? SEQ_DOTS.map((d, i) => (
            <circle
              key={i}
              className="lens-mark__seq"
              cx={d.cx}
              cy={d.cy}
              r={1.25}
              style={{ "--i": i } as CSSProperties}
            />
          ))
        : null}
    </svg>
  );
}
