import { useCallback, useEffect, useState } from "react";
import { termsAccept, termsStatus } from "@/lib/ipc/app/terms";

export type TermsState = "loading" | "needed" | "accepted";

export interface TermsController {
  state: TermsState;
  /** Records the acceptance; resolves to an error code, or null when saved. */
  accept: () => Promise<string | null>;
}

function code(e: unknown): string {
  if (typeof e === "string" && e.trim()) return e;
  if (e instanceof Error && e.message) return e.message;
  return "storeWriteFailed";
}

/**
 * Whether this app version's terms acceptance is still owed. A status the
 * store cannot read counts as owed: the screen shows, and Continue reports
 * the write if that fails too.
 */
export function useTerms(): TermsController {
  const [state, setState] = useState<TermsState>("loading");

  useEffect(() => {
    let alive = true;
    termsStatus()
      .then((s) => alive && setState(s.accepted ? "accepted" : "needed"))
      .catch(() => alive && setState("needed"));
    return () => {
      alive = false;
    };
  }, []);

  const accept = useCallback(async () => {
    try {
      const s = await termsAccept();
      setState(s.accepted ? "accepted" : "needed");
      return s.accepted ? null : "storeWriteFailed";
    } catch (e) {
      return code(e);
    }
  }, []);

  return { state, accept };
}

/**
 * What the page area shows (pure): the terms screen while it is owed,
 * nothing for the moment the local read takes (no flash of the page), else
 * the page. Positions is never covered: open positions, real ones included,
 * stay closable, and the header's "Stop all live" is outside the page
 * either way.
 */
export function termsCoverPage(state: TermsState, routeId: string): "terms" | "wait" | "page" {
  if (routeId === "positions" || state === "accepted") return "page";
  return state === "needed" ? "terms" : "wait";
}
