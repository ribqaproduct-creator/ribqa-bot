// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CredentialMeta } from "@/lib/ipc/vault/vault";
import { REVEAL_VISIBLE_MS, RevealKeyDialog } from "./RevealKeyDialog";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

vi.mock("@/lib/ipc/exchange/useExchangeCatalog", () => ({
  useExchangeCatalog: () => ({ exchanges: [{ id: "okx", name: "OKX" }], error: null, retry: () => undefined }),
}));

const ipc = vi.hoisted(() => ({ reveal: vi.fn() }));
vi.mock("@/lib/ipc/vault/vault", async (orig) => ({
  ...(await orig<typeof import("@/lib/ipc/vault/vault")>()),
  vaultRevealCredential: ipc.reveal,
}));

const KEY: CredentialMeta = { exchangeId: "okx", label: "main", permission: "tradeOnly", hasPassphrase: true, addedAt: 0, apiKeyHint: "TEST…WXYZ" };
/** Made-up values: the test only checks where they appear. */
const STORED = { exchangeId: "okx", label: "main", apiKey: "TEST-API-KEY-WXYZ", apiSecret: "TEST-SECRET-VALUE", passphrase: "TEST-PASSPHRASE", keyType: "hmac" as const };

let root: Root | null = null;
let host: HTMLDivElement | null = null;

async function mount(cred: CredentialMeta | null, onClose = vi.fn()) {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(<RevealKeyDialog cred={cred} onClose={onClose} />));
  return onClose;
}

async function rerender(cred: CredentialMeta | null, onClose = vi.fn()) {
  await act(async () => root!.render(<RevealKeyDialog cred={cred} onClose={onClose} />));
}

const button = (text: string) => [...document.body.querySelectorAll("button")].find((b) => b.textContent === text) as HTMLButtonElement | undefined;
const passwordInput = () => document.body.querySelector<HTMLInputElement>('.ae-reveal input[type="password"]');

async function type(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

async function revealWith(password: string) {
  await type(passwordInput()!, password);
  await act(async () => button("Show")!.click());
}

beforeEach(() => {
  ipc.reveal.mockReset();
});

afterEach(async () => {
  vi.useRealTimers();
  await act(async () => root?.unmount());
  host?.remove();
  root = null;
  host = null;
  document.body.innerHTML = "";
});

describe("RevealKeyDialog", () => {
  it("asks for the vault password before anything is fetched", async () => {
    await mount(KEY);
    expect(document.body.textContent).toContain("Anyone who sees the secret can trade on this account");
    expect(button("Show")!.disabled).toBe(true);
    await act(async () => button("Show")!.click());
    expect(ipc.reveal).not.toHaveBeenCalled();
    await type(passwordInput()!, "vault-pass");
    expect(button("Show")!.disabled).toBe(false);
  });

  it("shows the values masked, one field at a time on request", async () => {
    ipc.reveal.mockResolvedValue({ ...STORED });
    await mount(KEY);
    await revealWith("vault-pass");
    expect(ipc.reveal).toHaveBeenCalledWith("okx", "main", "vault-pass");
    const text = () => document.body.textContent ?? "";
    expect(text()).not.toContain(STORED.apiKey);
    expect(text()).not.toContain(STORED.apiSecret);
    expect(text()).not.toContain(STORED.passphrase);
    const secretToggle = document.body.querySelector<HTMLButtonElement>('button[aria-label="Show: API secret"]')!;
    expect(secretToggle.getAttribute("aria-pressed")).toBe("false");
    await act(async () => secretToggle.click());
    expect(document.body.querySelector('[data-testid="reveal-apiSecret"]')!.textContent).toBe(STORED.apiSecret);
    expect(text()).not.toContain(STORED.apiKey);
    expect(secretToggle.getAttribute("aria-pressed")).toBe("true");
    await act(async () => secretToggle.click());
    expect(text()).not.toContain(STORED.apiSecret);
  });

  it("copies a value without showing it", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    ipc.reveal.mockResolvedValue({ ...STORED });
    await mount(KEY);
    await revealWith("vault-pass");
    await act(async () => document.body.querySelector<HTMLButtonElement>('button[aria-label="Copy: API key"]')!.click());
    expect(writeText).toHaveBeenCalledWith(STORED.apiKey);
    expect(document.body.textContent).toContain("Copied");
    expect(document.body.textContent).not.toContain(STORED.apiKey);
  });

  it("drops the values when it closes", async () => {
    ipc.reveal.mockResolvedValue({ ...STORED });
    const onClose = await mount(KEY);
    await revealWith("vault-pass");
    await act(async () => document.body.querySelector<HTMLButtonElement>('button[aria-label="Show: API key"]')!.click());
    expect(document.body.textContent).toContain(STORED.apiKey);
    await act(async () => button("Done")!.click());
    expect(onClose).toHaveBeenCalledTimes(1);
    await rerender(null);
    await rerender(KEY);
    // Reopened: the password step again, nothing of the last reveal.
    expect(passwordInput()).not.toBeNull();
    expect(passwordInput()!.value).toBe("");
    expect(document.body.textContent).not.toContain(STORED.apiKey);
  });

  it("closes on Escape", async () => {
    const onClose = await mount(KEY);
    await act(async () => {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("hides the values again after 60 seconds", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "setInterval", "Date"] });
    ipc.reveal.mockResolvedValue({ ...STORED });
    await mount(KEY);
    await revealWith("vault-pass");
    await act(async () => document.body.querySelector<HTMLButtonElement>('button[aria-label="Show: API secret"]')!.click());
    expect(document.body.textContent).toContain(STORED.apiSecret);
    await act(async () => vi.advanceTimersByTime(REVEAL_VISIBLE_MS - 1_000));
    expect(document.body.textContent).toContain(STORED.apiSecret);
    expect(document.body.querySelector('[data-testid="reveal-countdown"]')!.textContent).toContain("1 s");
    await act(async () => vi.advanceTimersByTime(1_000));
    expect(document.body.textContent).not.toContain(STORED.apiSecret);
    expect(document.body.querySelector('[data-testid="reveal-apiSecret"]')).toBeNull();
    expect(passwordInput()).not.toBeNull();
    expect(document.body.textContent).toContain("hidden after 60 seconds");
  });

  it("shows the error of a wrong password and keeps no password", async () => {
    ipc.reveal.mockRejectedValue("vaultWrongPassword");
    await mount(KEY);
    await revealWith("not-it");
    expect(document.body.querySelector('[role="alert"]')!.textContent).toBe("Wrong password. Check it and try again.");
    expect(passwordInput()!.value).toBe("");
    expect(document.body.querySelector('[data-testid="reveal-apiKey"]')).toBeNull();
  });
});
