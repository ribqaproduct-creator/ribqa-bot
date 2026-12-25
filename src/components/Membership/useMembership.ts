import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ANONYMOUS,
  membershipCancelCode,
  membershipLogin,
  membershipLoginCode,
  membershipLogout,
  membershipRefresh,
  membershipRestore,
  membershipStatus,
  type MembershipView,
} from "@/lib/ipc/membership/membership";
import { clearAllDrafts } from "@/lib/formDraft";
import { errorMessage } from "@/lib/ipc/bridge";

/** How often the signed-in state is re-read from the Rust core (no network call). */
export const STATUS_POLL_MS = 10_000;
/** How often a saved session is tried again while ribqa.com cannot be reached. */
export const RESUME_RETRY_MS = 60_000;

export interface MembershipController {
  view: MembershipView;
  /** True until the first status read resolves. */
  initializing: boolean;
  /** True while a sign-in/out request is in flight. */
  busy: boolean;
  error: string | null;
  /** The one line above the page: the session ended, or could not be resumed yet. */
  sessionNotice: "ended" | "resuming" | null;
  dismissNotice: () => void;
  signIn: (email: string, password: string) => Promise<void>;
  /** The two-factor code, while `view.twoFactorPending`. */
  submitCode: (code: string) => Promise<void>;
  /** Leave the code step for the password step. */
  backToPassword: () => void;
  /** The sign-in dialog closed: forget its error and a pending code step. */
  cancelSignIn: () => void;
  signOut: () => Promise<void>;
  /** Re-check billing status (the Account page's Refresh). */
  refresh: () => Promise<void>;
}

/** Owns membership state: initial status read + sign-in/out actions. */
export function useMembership(): MembershipController {
  const { t } = useTranslation();
  const [view, setView] = useState<MembershipView>(ANONYMOUS);
  const [initializing, setInitializing] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [dismissed, setDismissed] = useState(false);
  // Every user action moves this on; a background read that started before
  // the action is dropped, so it can never undo a sign-in or a sign-out.
  const turn = useRef(0);

  /** Takes a background read, unless the user acted since `at` or nothing changed. */
  const take = useCallback((at: number, next: MembershipView) => {
    if (turn.current !== at) return;
    setView((v) => (JSON.stringify(v) === JSON.stringify(next) ? v : next));
  }, []);

  useEffect(() => {
    let alive = true;
    // Try to silently restore a session from the OS keychain first, so a
    // returning user isn't asked to sign in again on every launch. With no
    // saved session this answers at once and sends nothing.
    membershipRestore()
      .then((v) => alive && setView(v))
      .catch(() => undefined)
      .finally(() => alive && setInitializing(false));
    return () => {
      alive = false;
    };
  }, []);

  // Signed in: notice a session the server ended in the background.
  useEffect(() => {
    if (!view.authenticated) return;
    const timer = window.setInterval(() => {
      const at = turn.current;
      membershipStatus()
        .then((v) => take(at, v))
        .catch(() => undefined);
    }, STATUS_POLL_MS);
    return () => window.clearInterval(timer);
  }, [view.authenticated, take]);

  // Launched offline with a saved session: resume it once the server answers.
  const resuming = !view.authenticated && view.resumePending === true;
  useEffect(() => {
    if (!resuming) return;
    const timer = window.setInterval(() => {
      const at = turn.current;
      membershipRestore()
        .then((v) => take(at, v))
        .catch(() => undefined);
    }, RESUME_RETRY_MS);
    return () => window.clearInterval(timer);
  }, [resuming, take]);

  // A new session starts with its notice unseen.
  useEffect(() => {
    if (view.authenticated) setDismissed(false);
  }, [view.authenticated]);

  /** Runs one user action: busy, its answer applied, later background reads only. */
  const act = useCallback(async (run: () => Promise<MembershipView>, failed: string, onError?: (code: string) => void) => {
    turn.current += 1;
    setError(null);
    setBusy(true);
    try {
      setView(await run());
    } catch (e) {
      setError(errorMessage(e, failed));
      onError?.(e instanceof Error ? e.message : String(e));
      throw e;
    } finally {
      turn.current += 1;
      setBusy(false);
    }
  }, []);

  const leaveCode = useCallback(() => {
    turn.current += 1;
    setView((v) => (v.twoFactorPending ? { ...v, twoFactorPending: false } : v));
    void membershipCancelCode().catch(() => undefined);
  }, []);

  const signIn = useCallback(
    (email: string, password: string) => act(() => membershipLogin(email, password), t("membership.loginFailed")),
    [act, t],
  );

  const submitCode = useCallback(
    (code: string) =>
      act(
        () => membershipLoginCode(code),
        t("membership.codeFailed"),
        // The server dropped this sign-in: only the password step can go on.
        (raw) => raw === "twoFactorExpired" && leaveCode(),
      ),
    [act, leaveCode, t],
  );

  const backToPassword = useCallback(() => {
    setError(null);
    leaveCode();
  }, [leaveCode]);

  const pending = view.twoFactorPending === true;
  const cancelSignIn = useCallback(() => {
    setError(null);
    if (pending) leaveCode();
  }, [leaveCode, pending]);

  const signOut = useCallback(async () => {
    turn.current += 1;
    setBusy(true);
    try {
      setView(await membershipLogout());
      clearAllDrafts();
      setError(null);
    } finally {
      turn.current += 1;
      setBusy(false);
    }
  }, []);

  const refresh = useCallback(async () => {
    try {
      await act(membershipRefresh, t("membership.refreshFailed"));
    } catch {
      // The refresh may have found the session ended: show what is left of it.
      const at = turn.current;
      const now = await membershipStatus().catch(() => null);
      if (now) {
        take(at, now);
        if (!now.authenticated) setError(null);
      }
    }
  }, [act, take, t]);

  const dismissNotice = useCallback(() => setDismissed(true), []);
  const sessionNotice = view.authenticated || dismissed ? null : view.sessionEnded ? "ended" : view.resumePending ? "resuming" : null;

  return useMemo(
    () => ({ view, initializing, busy, error, sessionNotice, dismissNotice, signIn, submitCode, backToPassword, cancelSignIn, signOut, refresh }),
    [view, initializing, busy, error, sessionNotice, dismissNotice, signIn, submitCode, backToPassword, cancelSignIn, signOut, refresh],
  );
}
