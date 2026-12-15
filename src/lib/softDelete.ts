import { useSyncExternalStore } from "react";

/**
 * Delete is one click (owner, 12 Dec 2026): the bot leaves every list at
 * once, an Undo stays on screen for `UNDO_MS`, and only then is the delete
 * sent to Rust (strategy_archive / bot_delete). Its closed trades stay in
 * History either way. Undo puts the bot back as it was until the delete is
 * sent; then the line says "Deleting" until Rust answers. A confirmed quit
 * sends pending deletes first (commitPendingDeletes). A refused delete shows
 * its reason and puts the bot back.
 */

export const UNDO_MS = 12_000;

export interface PendingDelete {
  id: string;
  name: string;
  /** When the delete is sent (ms since epoch). */
  at: number;
  /** Sends the delete; resolves to the refusal text, or null once gone. */
  commit: () => Promise<string | null>;
  /** Puts back what the click changed (a bot that was paused for it starts again). */
  restore?: () => Promise<void>;
  /** The refusal after the window ran out: the bot is back, this says why. */
  failed?: string;
  /**
   * The delete was sent and Rust has not answered yet (a Live bot's switch
   * to paper plus the delete can take seconds): no Undo, no dismiss.
   */
  inFlight?: boolean;
}

let pending: PendingDelete[] = [];
const listeners = new Set<() => void>();
const timers = new Map<string, ReturnType<typeof setTimeout>>();

function publish(next: PendingDelete[]) {
  pending = next;
  listeners.forEach((l) => l());
}

/** Ids whose restore already ran: it never runs twice (undo, then a late refusal). */
const restored = new Set<string>();

async function restoreOnce(p: PendingDelete) {
  if (restored.has(p.id)) return;
  restored.add(p.id);
  try {
    await p.restore?.();
  } catch {
    /* the refusal line is already on screen */
  }
}

async function run(id: string) {
  timers.delete(id);
  const p = pending.find((x) => x.id === id);
  if (!p || p.failed || p.inFlight) return;
  publish(pending.map((x) => (x.id === id ? { ...x, inFlight: true } : x)));
  let err: string | null;
  try {
    err = await p.commit();
  } catch (e) {
    err = String(e) || "?";
  }
  // Read the list again: it may have changed (or been reset) while Rust answered.
  const now = pending.find((x) => x.id === id);
  if (err) {
    const line = { ...(now ?? p), inFlight: false, failed: err };
    publish(now ? pending.map((x) => (x.id === id ? line : x)) : [...pending, line]);
    // Refused: the bot is back, so put back what the click changed too.
    await restoreOnce(p);
  } else publish(pending.filter((x) => x.id !== id));
}

/** Hides the bot now and sends its delete after the undo window. */
export function softDelete(entry: Omit<PendingDelete, "at" | "failed" | "inFlight">, now = Date.now()) {
  if (pending.some((x) => x.id === entry.id && x.inFlight)) return;
  undoTimer(entry.id);
  restored.delete(entry.id);
  publish([...pending.filter((x) => x.id !== entry.id), { ...entry, at: now + UNDO_MS }]);
  timers.set(entry.id, setTimeout(() => void run(entry.id), UNDO_MS));
}

function undoTimer(id: string) {
  const t = timers.get(id);
  if (t !== undefined) clearTimeout(t);
  timers.delete(id);
}

/** Undo: the delete is never sent; the bot is back as it was. */
export async function undoDelete(id: string) {
  const p = pending.find((x) => x.id === id);
  // Already sent: Rust answers either way; Undo cannot take it back now.
  if (!p || p.inFlight || p.failed) return;
  undoTimer(id);
  publish(pending.filter((x) => x.id !== id));
  await restoreOnce(p);
}

/** Closes the line of a delete Rust refused. */
export function dismissDelete(id: string) {
  if (pending.some((x) => x.id === id && x.inFlight)) return;
  undoTimer(id);
  publish(pending.filter((x) => x.id !== id));
}

/**
 * Sends every delete still inside its undo window now (a confirmed quit:
 * the user deleted it, so it must not come back on the next launch).
 */
export async function commitPendingDeletes(): Promise<void> {
  const ids = pending.filter((x) => !x.failed && !x.inFlight).map((x) => x.id);
  await Promise.all(
    ids.map((id) => {
      undoTimer(id);
      return run(id);
    }),
  );
}

/** Sends a pending delete now (tests). */
export function flushDelete(id: string): Promise<void> {
  undoTimer(id);
  return run(id);
}

/** The pending and refused deletes now. */
export function pendingDeletes(): PendingDelete[] {
  return pending;
}

export function usePendingDeletes(): PendingDelete[] {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => pending,
  );
}

/** Ids hidden from the lists: deletes inside their undo window (a refused one shows again). */
export function useHiddenIds(): Set<string> {
  const list = usePendingDeletes();
  return new Set(list.filter((p) => !p.failed).map((p) => p.id));
}

/** Test seam. */
export function resetPendingDeletes() {
  for (const id of timers.keys()) undoTimer(id);
  restored.clear();
  publish([]);
}
