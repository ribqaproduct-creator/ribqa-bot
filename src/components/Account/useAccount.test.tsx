// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FuturesAccount } from "@/lib/ipc/exchange/exchange";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const mocks = vi.hoisted(() => ({ account: vi.fn() }));

vi.mock("@/lib/ipc/exchange/exchange", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/ipc/exchange/exchange")>();
  return { ...actual, exchangeAccount: mocks.account };
});

import { accountFailure, NO_KEY_RETRIES, NO_KEY_RETRY_MS, useAccount, type AccountState } from "./useAccount";

const ACCOUNT = { totalWalletBalance: 0.24, positions: [] } as unknown as FuturesAccount;

let root: Root | null = null;
/** Every state the hook rendered, in order. */
let seen: AccountState[] = [];

function Probe({ keysLoaded }: { keysLoaded: number }) {
  seen.push(useAccount("binance", keysLoaded));
  return null;
}

async function render(keysLoaded: number) {
  if (!root) root = createRoot(document.createElement("div"));
  await act(async () => root!.render(<Probe keysLoaded={keysLoaded} />));
}

async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

const last = () => seen[seen.length - 1];

beforeEach(() => {
  vi.useFakeTimers();
  seen = [];
});

afterEach(async () => {
  await act(async () => root?.unmount());
  root = null;
  mocks.account.mockReset();
  vi.useRealTimers();
});

describe("accountFailure", () => {
  it("reads a fresh noVaultedKey again instead of showing it", () => {
    for (let streak = 0; streak < NO_KEY_RETRIES; streak += 1) {
      expect(accountFailure("noVaultedKey", streak)).toEqual({ show: false, retryMs: NO_KEY_RETRY_MS });
    }
    expect(accountFailure("noVaultedKey", NO_KEY_RETRIES)).toEqual({ show: true, retryMs: null });
  });

  it("shows every other error at once", () => {
    expect(accountFailure("binanceUnreachable", 0)).toEqual({ show: true, retryMs: null });
    expect(accountFailure("keyRejected|v2|-2015", 0)).toEqual({ show: true, retryMs: null });
  });
});

describe("useAccount around a vault unlock", () => {
  it("reads nothing until the vault's keys are loaded, then reads at once", async () => {
    mocks.account.mockResolvedValue(ACCOUNT);
    await render(0);
    expect(mocks.account).not.toHaveBeenCalled();
    expect(last().error).toBeNull();
    expect(last().loading).toBe(true);

    await render(1);
    await advance(0);
    expect(mocks.account).toHaveBeenCalledTimes(1);
    expect(last().account).toBe(ACCOUNT);
  });

  it("never shows noVaultedKey while Rust is still answering without the key", async () => {
    mocks.account
      .mockRejectedValueOnce("noVaultedKey")
      .mockRejectedValueOnce("noVaultedKey")
      .mockResolvedValue(ACCOUNT);
    await render(1);
    await advance(0);
    await advance(NO_KEY_RETRY_MS);
    await advance(NO_KEY_RETRY_MS);
    expect(mocks.account).toHaveBeenCalledTimes(3);
    expect(seen.every((s) => s.error === null)).toBe(true);
    expect(seen.filter((s) => s.account === null).every((s) => s.loading)).toBe(true);
    expect(last().account).toBe(ACCOUNT);
  });

  it("refetches when the vault is unlocked again", async () => {
    mocks.account.mockResolvedValue(ACCOUNT);
    await render(1);
    await advance(0);
    expect(mocks.account).toHaveBeenCalledTimes(1);
    await render(2);
    await advance(0);
    expect(mocks.account).toHaveBeenCalledTimes(2);
  });

  it("shows a missing key that outlasts the retries", async () => {
    mocks.account.mockRejectedValue("noVaultedKey");
    await render(1);
    await advance(0);
    for (let i = 0; i < NO_KEY_RETRIES; i += 1) await advance(NO_KEY_RETRY_MS);
    expect(mocks.account).toHaveBeenCalledTimes(NO_KEY_RETRIES + 1);
    expect(last().error).not.toBeNull();
    expect(last().loading).toBe(false);
  });
});
