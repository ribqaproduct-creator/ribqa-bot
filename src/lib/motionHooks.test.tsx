// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AnimatedNumber } from "@/components/ui/AnimatedNumber/AnimatedNumber";
import { StatusChip, type StatusKind } from "@/components/ui/StatusChip/StatusChip";
import { useArrivals } from "./motionHooks";
import { motionStore, resetMotionStore } from "./motionPolicy";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let visibility: DocumentVisibilityState = "visible";
let root: Root | null = null;
let host: HTMLElement | null = null;

beforeEach(() => {
  visibility = "visible";
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => visibility });
  vi.stubGlobal(
    "matchMedia",
    (query: string) =>
      ({ matches: false, media: query, addEventListener: () => undefined, removeEventListener: () => undefined }) as unknown as MediaQueryList,
  );
  localStorage.clear();
  resetMotionStore();
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
});

afterEach(() => {
  act(() => root?.unmount());
  host?.remove();
  vi.unstubAllGlobals();
  resetMotionStore();
});

let lastFresh: ReadonlySet<string> = new Set();
function Probe({ keys }: { keys: string[] | null }) {
  lastFresh = useArrivals(keys);
  return null;
}

describe("useArrivals", () => {
  it("marks only keys that arrive after the first list", () => {
    act(() => root!.render(<Probe keys={["a", "b"]} />));
    expect([...lastFresh]).toEqual([]);
    act(() => root!.render(<Probe keys={["a", "b", "c"]} />));
    expect([...lastFresh]).toEqual(["c"]);
  });

  it("waits for the list to load before taking the baseline", () => {
    act(() => root!.render(<Probe keys={null} />));
    act(() => root!.render(<Probe keys={["a"]} />));
    expect([...lastFresh]).toEqual([]);
  });

  it.each(["reduced", "off"] as const)("marks nothing at %s", (pref) => {
    motionStore.setPref(pref);
    act(() => root!.render(<Probe keys={["a"]} />));
    act(() => root!.render(<Probe keys={["a", "b"]} />));
    expect(lastFresh.size).toBe(0);
  });

  it("marks nothing while the document is hidden, and does not replay it later", () => {
    act(() => root!.render(<Probe keys={["a"]} />));
    visibility = "hidden";
    act(() => root!.render(<Probe keys={["a", "b"]} />));
    expect(lastFresh.size).toBe(0);
    visibility = "visible";
    act(() => root!.render(<Probe keys={["a", "b"]} />));
    expect(lastFresh.size).toBe(0);
  });

  it("clears the mark after the moment", () => {
    vi.useFakeTimers();
    try {
      act(() => root!.render(<Probe keys={["a"]} />));
      act(() => root!.render(<Probe keys={["a", "b"]} />));
      expect(lastFresh.has("b")).toBe(true);
      act(() => void vi.advanceTimersByTime(1100));
      expect(lastFresh.size).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("AnimatedNumber", () => {
  const fmt = (n: number) => n.toFixed(2);

  it.each(["reduced", "off"] as const)("at %s shows the new value at once, with no frame requested", (pref) => {
    motionStore.setPref(pref);
    const raf = vi.fn();
    vi.stubGlobal("requestAnimationFrame", raf);
    act(() => root!.render(<AnimatedNumber value={10} format={fmt} />));
    act(() => root!.render(<AnimatedNumber value={25} format={fmt} />));
    expect(host!.textContent).toBe("25.00");
    expect(raf).not.toHaveBeenCalled();
  });

  it("at Full counts on animation frames", () => {
    const raf = vi.fn(() => 1);
    vi.stubGlobal("requestAnimationFrame", raf);
    act(() => root!.render(<AnimatedNumber value={10} format={fmt} />));
    act(() => root!.render(<AnimatedNumber value={25} format={fmt} />));
    expect(raf).toHaveBeenCalled();
  });
});

describe("StatusChip", () => {
  const chip = () => host!.querySelector<HTMLElement>(".ae-status")!;

  it("marks a real state change at Full, not the first render", () => {
    act(() => root!.render(<StatusChip status={"stopped" as StatusKind} />));
    expect(chip().dataset.stateChanged).toBeUndefined();
    act(() => root!.render(<StatusChip status={"running" as StatusKind} />));
    expect(chip().dataset.stateChanged).toBe("true");
  });

  it("does not mark a change with motion off", () => {
    motionStore.setPref("off");
    act(() => root!.render(<StatusChip status={"stopped" as StatusKind} />));
    act(() => root!.render(<StatusChip status={"running" as StatusKind} />));
    expect(chip().dataset.stateChanged).toBeUndefined();
  });
});
