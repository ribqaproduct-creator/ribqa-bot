// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { motionStore, resetMotionStore } from "@/lib/motionPolicy";
import { LensMark, resetLensSignature, type LensMarkAnimation } from "./LensMark";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

function mockReducedMotion(reduce: boolean) {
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

let root: Root | null = null;
let host: HTMLElement | null = null;

function render(animate?: LensMarkAnimation, label?: string): SVGSVGElement {
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  act(() => root!.render(<LensMark size={32} animate={animate} label={label} />));
  return host.querySelector("svg")!;
}

afterEach(() => {
  act(() => root?.unmount());
  host?.remove();
  root = null;
  host = null;
  vi.unstubAllGlobals();
  resetMotionStore();
  resetLensSignature();
  localStorage.clear();
});

describe("LensMark", () => {
  it("is static by default and never runs unless told", () => {
    mockReducedMotion(false);
    const svg = render();
    expect(svg.dataset.animate).toBe("static");
    expect(svg.querySelectorAll(".lens-mark__seq")).toHaveLength(0);
  });

  it("runs only when animate is 'running'", () => {
    mockReducedMotion(false);
    expect(render("running").dataset.animate).toBe("running");
  });

  it("signature draws the ring, the dot, then five sequence dots", () => {
    mockReducedMotion(false);
    const svg = render("signature");
    expect(svg.dataset.animate).toBe("signature");
    expect(svg.querySelector(".lens-mark__ring")?.getAttribute("pathLength")).toBe("1");
    expect(svg.querySelector(".lens-mark__dot")).not.toBeNull();
    expect(svg.querySelectorAll(".lens-mark__seq")).toHaveLength(5);
  });

  it.each(["signature", "running", "static"] as const)("reduced motion renders '%s' as static", (animate) => {
    mockReducedMotion(true);
    const svg = render(animate);
    expect(svg.dataset.animate).toBe("static");
    expect(svg.querySelectorAll(".lens-mark__seq")).toHaveLength(0);
  });

  it("is static when matchMedia is unavailable", () => {
    vi.stubGlobal("matchMedia", undefined);
    expect(render("running").dataset.animate).toBe("static");
  });

  it("plays the signature once per launch, then shows the finished mark", () => {
    mockReducedMotion(false);
    expect(render("signature").dataset.animate).toBe("signature");
    act(() => root?.unmount());
    host?.remove();
    expect(render("signature").dataset.animate).toBe("static");
  });

  it.each(["reduced", "off"] as const)("the in-app setting '%s' keeps it static", (pref) => {
    mockReducedMotion(false);
    motionStore.setPref(pref);
    expect(render("running").dataset.animate).toBe("static");
  });

  it("is decorative without a label and an image with one", () => {
    mockReducedMotion(false);
    expect(render().getAttribute("aria-hidden")).toBe("true");
    act(() => root?.unmount());
    host?.remove();
    const named = render("static", "ribqa bot");
    expect(named.getAttribute("role")).toBe("img");
    expect(named.getAttribute("aria-label")).toBe("ribqa bot");
  });

  it("sizes the svg from the size prop", () => {
    mockReducedMotion(false);
    const svg = render();
    expect(svg.getAttribute("width")).toBe("32");
    expect(svg.getAttribute("height")).toBe("32");
  });
});
