// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import type { QuitSummary } from "@/lib/ipc/app/tray";

const mocks = vi.hoisted(() => ({
  quit: vi.fn(() => Promise.resolve()),
  hide: vi.fn(() => Promise.resolve()),
  labels: vi.fn(() => Promise.resolve()),
  shown: vi.fn((_prompt: string) => Promise.resolve()),
  onClose: null as null | (() => void),
  onQuit: null as null | ((s: QuitSummary) => void),
}));

vi.mock("@/lib/ipc/app/tray", () => ({
  appQuit: mocks.quit,
  appHideToTray: mocks.hide,
  appTrayLabels: mocks.labels,
  appPromptShown: mocks.shown,
  onCloseToTray: (h: () => void) => {
    mocks.onClose = h;
    return Promise.resolve(() => undefined);
  },
  onQuitRequested: (h: (s: QuitSummary) => void) => {
    mocks.onQuit = h;
    return Promise.resolve(() => undefined);
  },
}));

import { QuitGuard, splitByMode } from "./QuitGuard";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;

async function mount() {
  root = createRoot(document.createElement("div"));
  await act(async () => root!.render(<QuitGuard />));
}

function button(label: string): HTMLButtonElement {
  const b = [...document.querySelectorAll("button")].find((x) => x.textContent === label);
  if (!b) throw new Error(`no button ${label}`);
  return b as HTMLButtonElement;
}

beforeAll(async () => {
  await i18n.changeLanguage("en");
});
afterEach(async () => {
  await act(async () => root?.unmount());
  root = null;
  vi.clearAllMocks();
});

const SUMMARY: QuitSummary = {
  bots: [
    { kind: "futures", name: null, live: false },
    { kind: "grid", name: "ETH range", live: true },
  ],
};

describe("quit warning", () => {
  it("splits the running bots by mode", () => {
    expect(splitByMode(SUMMARY.bots)).toEqual({ paper: [SUMMARY.bots[0]], live: [SUMMARY.bots[1]] });
  });

  it("lists what stops, says the exchange stops stay, and quits only on confirm", async () => {
    await mount();
    await act(async () => mocks.onQuit!(SUMMARY));
    const text = document.body.textContent ?? "";
    expect(text).toContain("Quit ribqa bot?");
    expect(text).toContain("Paper bots that stop:");
    expect(text).toContain("Futures");
    expect(text).toContain("Live bots that stop:");
    expect(text).toContain("ETH range");
    expect(text).toContain("Stop-loss orders already on the exchange stay there.");
    expect(mocks.quit).not.toHaveBeenCalled();

    // Mac review 0.4.0: the safe choice is named and has the focus.
    await act(async () => new Promise<void>((r) => requestAnimationFrame(() => r())));
    expect(document.activeElement?.textContent).toBe("Keep running");
    await act(async () => button("Keep running").click());
    expect(mocks.quit).not.toHaveBeenCalled();
    expect(document.body.textContent).not.toContain("Quit ribqa bot?");

    await act(async () => mocks.onQuit!(SUMMARY));
    await act(async () => button("Quit").click());
    expect(mocks.quit).toHaveBeenCalledTimes(1);
  });

  // Rust quits on the second press when this answer does not come.
  it("answers Rust once per question it shows", async () => {
    await mount();
    expect(mocks.shown).not.toHaveBeenCalled();
    await act(async () => mocks.onClose!());
    await act(async () => mocks.onQuit!(SUMMARY));
    expect(mocks.shown.mock.calls).toEqual([["close"], ["quit"]]);
  });

  it("names the tray menu in the UI language", async () => {
    await mount();
    expect(mocks.labels).toHaveBeenCalledWith("Open ribqa bot", "Quit");
  });
});

describe("tray notice on the first close", () => {
  it("hides the window once the notice is read", async () => {
    await mount();
    await act(async () => mocks.onClose!());
    expect(document.body.textContent).toContain("The window goes to the tray");
    await act(async () => button("Hide window").click());
    expect(mocks.hide).toHaveBeenCalledTimes(1);
    expect(mocks.quit).not.toHaveBeenCalled();
  });

  it("can quit from the notice instead", async () => {
    await mount();
    await act(async () => mocks.onClose!());
    await act(async () => button("Quit").click());
    expect(mocks.quit).toHaveBeenCalledTimes(1);
    expect(mocks.hide).not.toHaveBeenCalled();
  });
});
