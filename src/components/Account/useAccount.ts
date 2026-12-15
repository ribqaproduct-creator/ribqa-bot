import { useCallback, useEffect, useRef, useState } from "react";
import {
  CLOSE_CONFIRMATION,
  exchangeAccount,
  exchangeCloseAll,
  exchangeClosePosition,
  type FuturesAccount,
} from "@/lib/ipc/exchange/exchange";
import { localizeError } from "@/lib/errorText";

const POLL_MS = 15000;
/** A `noVaultedKey` this soon after the key list loaded is read again, not shown. */
export const NO_KEY_RETRY_MS = 1000;
/** How many such reads in a row before the error is real. */
export const NO_KEY_RETRIES = 3;

/**
 * What one failed account read shows (pure). `noVaultedKey` right after the
 * vault opened means Rust has not answered with the key yet: the card keeps
 * its loading state and reads again in `NO_KEY_RETRY_MS`, up to
 * `NO_KEY_RETRIES` times. Any other error, or a no-key answer that outlasts
 * that, is shown.
 */
export function accountFailure(code: string, noKeyStreak: number): { show: boolean; retryMs: number | null } {
  if (code.split("|")[0] === "noVaultedKey" && noKeyStreak < NO_KEY_RETRIES) {
    return { show: false, retryMs: NO_KEY_RETRY_MS };
  }
  return { show: true, retryMs: null };
}

export interface AccountState {
  account: FuturesAccount | null;
  /** The LATEST refresh failure; null once a refresh succeeds again. */
  error: string | null;
  /** When `account` was last fetched successfully (UNIX ms). */
  updatedAt: number | null;
  loading: boolean;
  /** A close order is in flight (symbol, or "*" for close-all). Blocks the UI. */
  closing: string | null;
  /** Last close-order failure, surfaced next to the positions. */
  closeError: string | null;
  closePosition: (symbol: string) => Promise<void>;
  closeAll: () => Promise<void>;
}

/**
 * Polls the connected exchange's USDT-M futures account (balance + open
 * positions) and exposes the manual close controls. Keeps the last good
 * snapshot on a transient error so the panel doesn't flash empty, and surfaces
 * the error text for a persistent failure. The close actions place REAL,
 * reduce-only market orders — user-initiated, distinct from the simulation
 * bots — then refresh so the position list reflects the new reality.
 *
 * `keysLoaded` is the vault's key-list counter (`VaultController.keysLoaded`):
 * nothing is read while it is 0, and a new value (the vault was unlocked
 * again) starts a fresh read. Until the first answer the state is loading,
 * never `noVaultedKey` (see `accountFailure`).
 */
export function useAccount(exchangeId: string | null, keysLoaded = 1): AccountState {
  const [account, setAccount] = useState<FuturesAccount | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [updatedAt, setUpdatedAt] = useState<number | null>(null);
  // Loading from the first render: an exchange to read is a read to come.
  const [loading, setLoading] = useState(exchangeId !== null);
  const [closing, setClosing] = useState<string | null>(null);
  const [closeError, setCloseError] = useState<string | null>(null);
  const alive = useRef(true);
  const noKeyStreak = useRef(0);

  /** One read. Returns the delay of an early re-read, or null. */
  const read = useCallback(async (): Promise<number | null> => {
    if (!exchangeId) return null;
    setLoading(true);
    try {
      const a = await exchangeAccount(exchangeId);
      noKeyStreak.current = 0;
      if (alive.current) {
        setAccount(a);
        setUpdatedAt(Date.now());
        setError(null);
        setLoading(false);
      }
      return null;
    } catch (e) {
      const code = e instanceof Error ? e.message : String(e);
      const { show, retryMs } = accountFailure(code, noKeyStreak.current);
      if (retryMs !== null) noKeyStreak.current += 1;
      if (alive.current && show) {
        setError(localizeError(code));
        setLoading(false);
      }
      return retryMs;
    }
  }, [exchangeId]);

  const refresh = useCallback(async () => {
    await read();
  }, [read]);

  useEffect(() => {
    alive.current = true;
    noKeyStreak.current = 0;
    if (!exchangeId || keysLoaded === 0) {
      setAccount(null);
      setUpdatedAt(null);
      setError(null);
      setLoading(!!exchangeId);
      return;
    }
    let timer: number | undefined;
    const tick = async () => {
      const early = await read();
      if (alive.current) timer = window.setTimeout(tick, early ?? POLL_MS);
    };
    void tick();
    return () => {
      alive.current = false;
      if (timer) window.clearTimeout(timer);
    };
  }, [exchangeId, keysLoaded, read]);

  // Runs one close action, tagged by `tag` (a symbol, or "*" for close-all), so
  // the UI can disable just the row in flight. Refreshes on success AND failure
  // — a partial close still changed the account, so the list must re-sync.
  const runClose = useCallback(
    async (tag: string, action: () => Promise<unknown>) => {
      if (!exchangeId || closing) return;
      setCloseError(null);
      setClosing(tag);
      try {
        await action();
      } catch (e) {
        if (alive.current) setCloseError(localizeError(e instanceof Error ? e.message : String(e)));
      } finally {
        await refresh();
        if (alive.current) setClosing(null);
      }
    },
    [exchangeId, closing, refresh],
  );

  const closePosition = useCallback(
    (symbol: string) => runClose(symbol, () => exchangeClosePosition(exchangeId!, symbol, CLOSE_CONFIRMATION)),
    [exchangeId, runClose],
  );
  const closeAll = useCallback(
    () => runClose("*", () => exchangeCloseAll(exchangeId!, CLOSE_CONFIRMATION)),
    [exchangeId, runClose],
  );

  return { account, error, updatedAt, loading, closing, closeError, closePosition, closeAll };
}
