import { useSyncExternalStore } from "react";

/**
 * Whether the sign-in dialog is open. Sign-in is something the user opens
 * (header, Account page, a feature that needs the ribqa.com session), never
 * a gate: the desk and paper bots work without an account.
 */
let open = false;
const listeners = new Set<() => void>();

function set(next: boolean) {
  if (open === next) return;
  open = next;
  listeners.forEach((l) => l());
}

export const openSignIn = () => set(true);
export const closeSignIn = () => set(false);

export function useSignInOpen(): boolean {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => open,
  );
}

/** Refusals whose only fix is a ribqa.com session (Rust codes, "code|detail"). */
const SIGN_IN_CODES = new Set(["historySignIn", "historyUnauthorized", "marketDataSignIn", "linkSignInFirst", "linkUnauthorized", "tvSignedOut", "tgSignedOut"]);

export function needsSignIn(raw: string | null | undefined): boolean {
  return !!raw && SIGN_IN_CODES.has(raw.split("|")[0].trim());
}
