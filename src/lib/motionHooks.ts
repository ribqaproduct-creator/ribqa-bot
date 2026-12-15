import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { countTo, diffArrivals, motionStore, type MotionLevel, type MotionPref } from "./motionPolicy";

export interface MotionState {
  /** The user's setting. */
  pref: MotionPref;
  /** What applies (the OS reduce preference turns it Off). */
  level: MotionLevel;
  /** The OS asks for reduced motion. */
  osReduces: boolean;
  /** The window can be seen. */
  visible: boolean;
  /** An event moment may run now (Full and visible). */
  animate: boolean;
  setPref: (p: MotionPref) => void;
}

/** The one hook every animated moment reads. */
export function useMotion(): MotionState {
  useSyncExternalStore(motionStore.subscribe, motionStore.version, motionStore.version);
  const level = motionStore.level();
  const visible = motionStore.visible();
  return {
    pref: motionStore.pref(),
    level,
    osReduces: motionStore.osReduces(),
    visible,
    animate: level === "full" && visible,
    setPref: motionStore.setPref,
  };
}

/** How long a new row stays marked (the CSS moment runs 900 ms). */
export const ARRIVAL_MS = 1000;
const NONE: ReadonlySet<string> = new Set();

/**
 * The keys that just arrived in a real list (a fill, a closed trade, a new
 * cycle): keys not seen since this hook mounted. Pass the unfiltered source
 * (null while it loads), so a filter change never looks like an arrival.
 * The first list is the baseline. With motion off or the window hidden the
 * keys are still recorded but nothing is marked.
 */
export function useArrivals(keys: readonly string[] | null): ReadonlySet<string> {
  const seen = useRef<Set<string> | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const [fresh, setFresh] = useState<ReadonlySet<string>>(NONE);
  const sig = keys === null ? null : keys.join("\u0001");

  useLayoutEffect(() => {
    if (keys === null) return;
    const { seen: next, arrived } = diffArrivals(seen.current, keys);
    seen.current = next;
    if (arrived.length === 0 || !motionStore.canAnimate()) return;
    setFresh(new Set(arrived));
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setFresh(NONE), ARRIVAL_MS);
    // `sig` stands for the content of `keys`.
  }, [sig]);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  return fresh;
}

/**
 * A number shown as it counts to its new value (P/L after a fill or a
 * closed cycle). The first value is shown as is; only changes count.
 */
export function useCountTo(value: number, duration = 450): number {
  const [shown, setShown] = useState(value);
  const live = useRef(value);
  useEffect(() => {
    const cancel = countTo({
      from: live.current,
      to: value,
      duration,
      onUpdate: (v) => {
        live.current = v;
        setShown(v);
      },
    });
    return () => {
      cancel();
    };
  }, [value, duration]);
  return shown;
}

/**
 * Counts real changes of `value` after mount that happened while an event
 * moment could run (0 until the first). Use it as a React key to replay a
 * one-off CSS moment, e.g. a status chip when a bot starts or stops.
 */
export function useChangeCount(value: unknown): number {
  const prev = useRef(value);
  const [n, setN] = useState(0);
  useLayoutEffect(() => {
    if (Object.is(prev.current, value)) return;
    prev.current = value;
    if (motionStore.canAnimate()) setN((c) => c + 1);
  }, [value]);
  return n;
}
