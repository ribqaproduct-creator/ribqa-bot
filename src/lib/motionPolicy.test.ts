// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  countTo,
  cubicBezierEase,
  diffArrivals,
  easeOut,
  effectiveMotion,
  MOTION_STORAGE_KEY,
  motionStore,
  playMotion,
  resetMotionStore,
  tweenValue,
} from "./motionPolicy";

let visibility: DocumentVisibilityState = "visible";

function osReduces(reduce: boolean) {
  vi.stubGlobal(
    "matchMedia",
    (query: string) =>
      ({
        matches: query.includes("reduce") ? reduce : false,
        media: query,
        addEventListener: () => undefined,
        removeEventListener: () => undefined,
      }) as unknown as MediaQueryList,
  );
}

function setVisibility(v: DocumentVisibilityState) {
  visibility = v;
  document.dispatchEvent(new Event("visibilitychange"));
}

/** A frame clock the test advances by hand. */
function fakeFrames() {
  let t = 0;
  const queue = new Map<number, FrameRequestCallback>();
  let next = 1;
  const raf = vi.fn((cb: FrameRequestCallback) => {
    queue.set(next, cb);
    return next++;
  });
  const caf = vi.fn((id: number) => void queue.delete(id));
  const step = (ms: number) => {
    t += ms;
    const due = [...queue.values()];
    queue.clear();
    for (const cb of due) cb(t);
  };
  return { raf, caf, now: () => t, step, pending: () => queue.size };
}

beforeEach(() => {
  visibility = "visible";
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => visibility });
  localStorage.clear();
  resetMotionStore();
  osReduces(false);
});

afterEach(() => {
  vi.unstubAllGlobals();
  resetMotionStore();
  delete document.documentElement.dataset.motion;
});

describe("the motion level", () => {
  it("defaults to Full and follows the setting", () => {
    expect(motionStore.level()).toBe("full");
    motionStore.setPref("reduced");
    expect(motionStore.level()).toBe("reduced");
    expect(localStorage.getItem(MOTION_STORAGE_KEY)).toBe("reduced");
    expect(document.documentElement.dataset.motion).toBe("reduced");
  });

  it("reads the stored setting", () => {
    localStorage.setItem(MOTION_STORAGE_KEY, "off");
    expect(motionStore.pref()).toBe("off");
    expect(motionStore.canAnimate()).toBe(false);
  });

  it("is Off whenever the OS asks to reduce motion, whatever the setting", () => {
    osReduces(true);
    expect(effectiveMotion("full", true)).toBe("off");
    expect(motionStore.level()).toBe("off");
    motionStore.syncDocument();
    expect(document.documentElement.dataset.motion).toBe("off");
  });

  it("never animates while the window is hidden", () => {
    expect(motionStore.canAnimate()).toBe(true);
    setVisibility("hidden");
    expect(motionStore.canAnimate()).toBe(false);
  });
});

describe("count to value", () => {
  it("eases from the old to the new value and lands exactly on it", () => {
    const f = fakeFrames();
    const seen: number[] = [];
    countTo({ from: 100, to: 200, duration: 400, onUpdate: (v) => seen.push(v), raf: f.raf, caf: f.caf, now: f.now });
    for (let i = 0; i < 6; i++) f.step(100);
    expect(seen.length).toBeGreaterThan(2);
    expect(seen.at(-1)).toBe(200);
    for (let i = 1; i < seen.length; i++) expect(seen[i]).toBeGreaterThanOrEqual(seen[i - 1]);
    expect(seen[1]).toBeGreaterThan(100);
    expect(f.pending()).toBe(0);
  });

  it.each(["reduced", "off"] as const)("with motion %s it writes the final value at once and schedules nothing", (pref) => {
    motionStore.setPref(pref);
    const f = fakeFrames();
    const onUpdate = vi.fn();
    countTo({ from: 1, to: 9, onUpdate, raf: f.raf, caf: f.caf, now: f.now });
    expect(onUpdate).toHaveBeenCalledTimes(1);
    expect(onUpdate).toHaveBeenCalledWith(9);
    expect(f.raf).not.toHaveBeenCalled();
  });

  it("under the OS reduce setting it writes the final value at once", () => {
    osReduces(true);
    const f = fakeFrames();
    const onUpdate = vi.fn();
    countTo({ from: 1, to: 9, onUpdate, raf: f.raf, caf: f.caf, now: f.now });
    expect(onUpdate).toHaveBeenCalledWith(9);
    expect(f.raf).not.toHaveBeenCalled();
  });

  it("does not run while the document is hidden", () => {
    setVisibility("hidden");
    const f = fakeFrames();
    const onUpdate = vi.fn();
    countTo({ from: 0, to: 5, onUpdate, raf: f.raf, caf: f.caf, now: f.now });
    expect(onUpdate).toHaveBeenCalledExactlyOnceWith(5);
    expect(f.raf).not.toHaveBeenCalled();
  });

  it("jumps to the final value when the window is hidden mid-count", () => {
    const f = fakeFrames();
    const seen: number[] = [];
    countTo({ from: 0, to: 50, duration: 1000, onUpdate: (v) => seen.push(v), raf: f.raf, caf: f.caf, now: f.now });
    f.step(100);
    setVisibility("hidden");
    expect(seen.at(-1)).toBe(50);
    expect(f.pending()).toBe(0);
  });

  it("cancel stops further frames", () => {
    const f = fakeFrames();
    const onUpdate = vi.fn();
    const cancel = countTo({ from: 0, to: 10, duration: 1000, onUpdate, raf: f.raf, caf: f.caf, now: f.now });
    f.step(100);
    cancel();
    const calls = onUpdate.mock.calls.length;
    f.step(100);
    expect(onUpdate.mock.calls.length).toBe(calls);
  });

  it("tweenValue and the ease hit both ends", () => {
    expect(tweenValue(10, 20, 0)).toBe(10);
    expect(tweenValue(10, 20, 1)).toBe(20);
    expect(tweenValue(10, 20, 2)).toBe(20);
    expect(easeOut(0.5)).toBeGreaterThan(0.5);
    const linear = cubicBezierEase(0, 0, 1, 1);
    expect(linear(0.25)).toBeCloseTo(0.25, 3);
  });
});

describe("web animations", () => {
  function element() {
    const el = document.createElement("div");
    const finished = Promise.resolve();
    const anim = { finished, finish: vi.fn(), cancel: vi.fn() } as unknown as Animation;
    const animate = vi.fn(() => anim);
    (el as unknown as { animate: typeof animate }).animate = animate;
    return { el, animate, anim };
  }

  it("animates at Full in a visible window", () => {
    const { el, animate } = element();
    expect(playMotion(el, [{ opacity: 0 }, { opacity: 1 }], { duration: 200 })).not.toBeNull();
    expect(animate).toHaveBeenCalledTimes(1);
  });

  it.each(["reduced", "off"] as const)("makes no animation call at %s", (pref) => {
    motionStore.setPref(pref);
    const { el, animate } = element();
    expect(playMotion(el, [{ opacity: 0 }, { opacity: 1 }], { duration: 200 })).toBeNull();
    expect(animate).not.toHaveBeenCalled();
  });

  it("makes no animation call while the document is hidden", () => {
    setVisibility("hidden");
    const { el, animate } = element();
    expect(playMotion(el, [{ opacity: 0 }, { opacity: 1 }], { duration: 200 })).toBeNull();
    expect(animate).not.toHaveBeenCalled();
  });

  it("finishes a running animation when the window is hidden", () => {
    const { el, anim } = element();
    (anim as unknown as { finished: Promise<void> }).finished = new Promise(() => undefined);
    playMotion(el, [{ opacity: 0 }, { opacity: 1 }], { duration: 200 });
    setVisibility("hidden");
    expect(anim.finish).toHaveBeenCalled();
  });
});

describe("arrivals", () => {
  it("treats the first list as the baseline and marks only new keys after it", () => {
    const a = diffArrivals(null, ["1", "2"]);
    expect(a.arrived).toEqual([]);
    const b = diffArrivals(a.seen, ["1", "2", "3"]);
    expect(b.arrived).toEqual(["3"]);
    const c = diffArrivals(b.seen, ["3"]);
    expect(c.arrived).toEqual([]);
    expect(diffArrivals(c.seen, ["1", "3"]).arrived).toEqual([]);
  });
});
