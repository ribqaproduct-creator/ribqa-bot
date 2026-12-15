/**
 * The motion policy: one store that every animated moment asks before it
 * moves. Three inputs decide it:
 *
 * - the in-app setting (Settings, General, Motion: Full / Reduced / Off),
 *   stored in localStorage, default Full;
 * - the OS `prefers-reduced-motion: reduce`, which always wins and means Off;
 * - whether the window can be seen (`document.visibilityState`): nothing
 *   animates while it is hidden, minimised or in the tray.
 *
 * Levels:
 * - "full": event moments (a fill row arriving, a P/L count, a curve drawing
 *   in) and UI transitions run.
 * - "reduced": no event moments; UI transitions keep their opacity and
 *   colour fades but lose slides and scales.
 * - "off": nothing moves; every element shows its final state at once.
 *
 * The store sets `data-motion` on <html>, so CSS gates its keyframes on
 * `:root[data-motion="full"]`, and `useMotion()` (motionHooks.ts) reads it in
 * React. Nothing here polls: it listens to the media query, the
 * visibilitychange event and its own setter.
 */

export type MotionPref = "full" | "reduced" | "off";
export type MotionLevel = MotionPref;

export const MOTION_PREFS: readonly MotionPref[] = ["full", "reduced", "off"];
export const MOTION_STORAGE_KEY = "ribqa-motion";
const REDUCE_QUERY = "(prefers-reduced-motion: reduce)";

function isPref(v: unknown): v is MotionPref {
  return v === "full" || v === "reduced" || v === "off";
}

export function readMotionPref(): MotionPref {
  try {
    const v = localStorage.getItem(MOTION_STORAGE_KEY);
    if (isPref(v)) return v;
  } catch {
    /* storage unavailable: the default */
  }
  return "full";
}

/** The OS asks to reduce motion, or there is no way to ask: both mean stay still. */
function osReduce(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return true;
  return window.matchMedia(REDUCE_QUERY).matches;
}

/** The level that applies: the OS reduce preference always means Off. */
export function effectiveMotion(pref: MotionPref, osReducesMotion: boolean): MotionLevel {
  return osReducesMotion ? "off" : pref;
}

function docVisible(): boolean {
  return typeof document === "undefined" || document.visibilityState !== "hidden";
}

let pref: MotionPref | null = null;
let reduceOs = false;
let wired = false;
let version = 0;
const subs = new Set<() => void>();

function notify() {
  version += 1;
  syncDocument();
  for (const f of subs) f();
}

function wire() {
  if (wired) return;
  wired = true;
  pref = readMotionPref();
  reduceOs = osReduce();
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    const mq = window.matchMedia(REDUCE_QUERY);
    mq.addEventListener?.("change", () => {
      reduceOs = mq.matches;
      notify();
    });
  }
  if (typeof document !== "undefined") {
    document.addEventListener("visibilitychange", notify);
  }
}

function syncDocument() {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  const level = motionStore.level();
  if (root.dataset.motion !== level) root.dataset.motion = level;
}

export const motionStore = {
  /** The user's setting (not the effective level). */
  pref(): MotionPref {
    wire();
    return pref as MotionPref;
  },
  setPref(next: MotionPref) {
    wire();
    if (next === pref) return;
    pref = next;
    try {
      localStorage.setItem(MOTION_STORAGE_KEY, next);
    } catch {
      /* not persisted; still applies for this session */
    }
    notify();
  },
  /** The OS asks for reduced motion (then the setting cannot raise it). */
  osReduces(): boolean {
    wire();
    return reduceOs;
  },
  level(): MotionLevel {
    wire();
    return effectiveMotion(pref as MotionPref, reduceOs);
  },
  visible(): boolean {
    return docVisible();
  },
  /** An event moment may run now: Full, and the window can be seen. */
  canAnimate(): boolean {
    return motionStore.level() === "full" && docVisible();
  },
  version(): number {
    wire();
    return version;
  },
  subscribe(cb: () => void): () => void {
    wire();
    subs.add(cb);
    return () => {
      subs.delete(cb);
    };
  },
  /** Writes `data-motion` on <html> now (main.tsx calls it before the first render). */
  syncDocument,
};

/** Tests only: forget the cached inputs so the next read starts over. */
export function resetMotionStore() {
  pref = null;
  reduceOs = false;
  wired = false;
  version = 0;
  subs.clear();
}

/* ------------------------------------------------------------------ */
/* Count-to-value                                                       */
/* ------------------------------------------------------------------ */

/** cubic-bezier(x1, y1, x2, y2) as a function of progress 0..1 (Newton + bisection). */
export function cubicBezierEase(x1: number, y1: number, x2: number, y2: number): (t: number) => number {
  const bx = (t: number) => 3 * x1 * t * (1 - t) ** 2 + 3 * x2 * t ** 2 * (1 - t) + t ** 3;
  const by = (t: number) => 3 * y1 * t * (1 - t) ** 2 + 3 * y2 * t ** 2 * (1 - t) + t ** 3;
  const dbx = (t: number) => 3 * x1 * (1 - t) ** 2 + 6 * (x2 - x1) * t * (1 - t) + 3 * (1 - x2) * t ** 2;
  return (x: number) => {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    let t = x;
    for (let i = 0; i < 6; i++) {
      const d = dbx(t);
      if (Math.abs(d) < 1e-6) break;
      t -= (bx(t) - x) / d;
    }
    if (t < 0 || t > 1 || Math.abs(bx(t) - x) > 1e-4) {
      let lo = 0;
      let hi = 1;
      t = x;
      for (let i = 0; i < 30; i++) {
        if (bx(t) < x) lo = t;
        else hi = t;
        t = (lo + hi) / 2;
      }
    }
    return by(t);
  };
}

/** --ease-out in tokens.css. */
export const easeOut = cubicBezierEase(0.23, 1, 0.32, 1);

/** The value `progress` (0..1) of the way from `from` to `to`, eased. */
export function tweenValue(from: number, to: number, progress: number, ease: (t: number) => number = easeOut): number {
  const p = Math.min(1, Math.max(0, progress));
  if (p >= 1) return to;
  return from + (to - from) * ease(p);
}

export interface CountOptions {
  from: number;
  to: number;
  /** Milliseconds; short (the P/L tick is 450 ms). */
  duration?: number;
  ease?: (t: number) => number;
  onUpdate: (value: number) => void;
  /** Injected in tests. */
  raf?: (cb: FrameRequestCallback) => number;
  caf?: (id: number) => void;
  now?: () => number;
}

/**
 * Counts a number from `from` to `to` on animation frames and returns a
 * cancel function. Without motion (Reduced, Off, OS reduce, a hidden
 * window, no change, or a non-finite value) it calls `onUpdate(to)` once,
 * at once, and schedules nothing. If the window is hidden mid-count, the
 * final value is written at once and the count stops.
 */
export function countTo({
  from,
  to,
  duration = 450,
  ease = easeOut,
  onUpdate,
  raf = typeof requestAnimationFrame === "function" ? requestAnimationFrame : undefined,
  caf = typeof cancelAnimationFrame === "function" ? cancelAnimationFrame : undefined,
  now = () => performance.now(),
}: CountOptions): () => void {
  if (!raf || from === to || !Number.isFinite(from) || !Number.isFinite(to) || duration <= 0 || !motionStore.canAnimate()) {
    onUpdate(to);
    return () => undefined;
  }
  const start = now();
  let id = 0;
  let done = false;
  const finish = () => {
    if (done) return;
    done = true;
    if (id && caf) caf(id);
    if (typeof document !== "undefined") document.removeEventListener("visibilitychange", onVis);
  };
  const onVis = () => {
    if (document.visibilityState === "hidden") {
      onUpdate(to);
      finish();
    }
  };
  if (typeof document !== "undefined") document.addEventListener("visibilitychange", onVis);
  const frame = () => {
    if (done) return;
    const p = (now() - start) / duration;
    onUpdate(tweenValue(from, to, p, ease));
    if (p >= 1) finish();
    else id = raf(frame);
  };
  id = raf(frame);
  return finish;
}

/* ------------------------------------------------------------------ */
/* Web Animations                                                       */
/* ------------------------------------------------------------------ */

/**
 * `el.animate(keyframes, options)` when an event moment may run, else
 * nothing (null): the element keeps its CSS, which is always the final
 * state. A running animation is finished at once if the window is hidden.
 */
export function playMotion(
  el: Element | null | undefined,
  keyframes: Keyframe[] | PropertyIndexedKeyframes,
  options: KeyframeAnimationOptions,
): Animation | null {
  if (!el || typeof (el as HTMLElement).animate !== "function" || !motionStore.canAnimate()) return null;
  const anim = (el as HTMLElement).animate(keyframes, options);
  const onVis = () => {
    if (document.visibilityState === "hidden") {
      try {
        anim.finish();
      } catch {
        anim.cancel();
      }
    }
  };
  document.addEventListener("visibilitychange", onVis);
  const off = () => document.removeEventListener("visibilitychange", onVis);
  anim.finished?.then(off, off);
  return anim;
}

/* ------------------------------------------------------------------ */
/* Arrivals                                                             */
/* ------------------------------------------------------------------ */

/**
 * Keys in `next` that `seen` has not had, added to `seen`. The first call
 * (seen === null) is the baseline: what is on screen when a list loads is
 * not an event, so nothing arrives.
 */
export function diffArrivals(seen: Set<string> | null, next: readonly string[]): { seen: Set<string>; arrived: string[] } {
  if (seen === null) return { seen: new Set(next), arrived: [] };
  const arrived: string[] = [];
  for (const k of next) {
    if (!seen.has(k)) {
      arrived.push(k);
      seen.add(k);
    }
  }
  return { seen, arrived };
}
