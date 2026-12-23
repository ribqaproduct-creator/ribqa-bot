// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import type { VaultStatus } from "@/lib/ipc/vault/vault";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const counts = vi.hoisted(() => vi.fn());
vi.mock("@/lib/ipc/app/tray", async (original) => ({
  ...(await original<typeof import("@/lib/ipc/app/tray")>()),
  appRunningCounts: counts,
}));

import { UnlockScreen } from "./UnlockScreen";

let root: Root | null = null;
let host: HTMLDivElement;

async function show(lockReason: VaultStatus["lockReason"], onUnlock = async () => undefined, onSetIdle = async (_m: number) => undefined) {
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  const status: VaultStatus = { state: "locked", credentialCount: 0, idleTimeoutMinutes: 30, lockReason };
  const noop = async () => undefined;
  await act(async () => root!.render(<UnlockScreen status={status} busy={false} error={null} onUnlock={onUnlock} onReset={noop} onSetIdle={onSetIdle} />));
}

beforeAll(async () => {
  await i18n.changeLanguage("en");
});

afterEach(async () => {
  await act(async () => root?.unmount());
  host.remove();
  counts.mockReset();
});

const notice = () => host.querySelector(".ae-vaultlock__notice");

it("says why it locked and that paper bots go on, tied to the focused field", async () => {
  counts.mockResolvedValue({ paper: 2, live: 0 });
  await show("idle");
  expect(notice()?.textContent).toBe("Locked after 30 min without activity.Paper bots still running: 2");
  const field = host.querySelector("input")!;
  expect(field.getAttribute("aria-describedby")).toBe(notice()!.id);
  expect(document.activeElement).toBe(field);
});

it("says no real order goes out while a Live bot waits", async () => {
  counts.mockResolvedValue({ paper: 0, live: 1 });
  await show("idle");
  expect(notice()?.textContent).toContain("Live bots: 1. No real order is sent until you unlock.");
});

it("does not blame inactivity for a wrong-password lock", async () => {
  counts.mockResolvedValue({ paper: 0, live: 0 });
  await show("wrongPassword");
  expect(notice()?.textContent).toBe("Locked after too many wrong passwords.");
});

it("shows no notice after a plain start, or when the count cannot be read", async () => {
  counts.mockRejectedValue(new Error("no answer"));
  await show(null);
  expect(notice()).toBeNull();
});

/** React reads the value through the native setter. */
function setValue(el: HTMLInputElement | HTMLSelectElement, value: string) {
  const proto = el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(el, value);
  el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
}

async function unlockChoosingNever(onUnlock: () => Promise<undefined>, onSetIdle: (m: number) => Promise<undefined>) {
  counts.mockResolvedValue({ paper: 0, live: 0 });
  await show("idle", onUnlock, onSetIdle);
  const select = host.querySelector("select")!;
  expect(host.querySelector(`label[for="${select.id}"]`)?.textContent).toBe("Auto-lock after");
  expect([...select.options].at(-1)?.textContent).toBe("Never");
  await act(async () => setValue(select, "0"));
  await act(async () => setValue(host.querySelector("input")!, "long enough"));
  await act(async () => host.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
}

it("saves a new auto-lock time after the vault opened", async () => {
  const order: string[] = [];
  await unlockChoosingNever(
    async () => void order.push("unlock") as undefined,
    async (m) => void order.push(`idle ${m}`) as undefined,
  );
  expect(order).toEqual(["unlock", "idle 0"]);
});

it("changes nothing when the password is wrong", async () => {
  const onSetIdle = vi.fn(async () => undefined);
  await unlockChoosingNever(async () => Promise.reject(new Error("vaultWrongPassword")), onSetIdle);
  expect(onSetIdle).not.toHaveBeenCalled();
});

it("offers the time only after an auto-lock", async () => {
  counts.mockResolvedValue({ paper: 0, live: 0 });
  await show(null);
  expect(host.querySelector("select")).toBeNull();
});
