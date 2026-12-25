/**
 * Unsaved bot forms, kept in memory while the app runs. Auto-lock unmounts
 * the desk and every form with it; after the unlock the page takes its draft
 * back. Never written to disk, and a secret field (a passphrase, a key) is
 * left out by its page. Cleared on save, on discard and on sign-out.
 */

import { useCallback, useEffect, useRef, useState } from "react";

/** `base`: the saved settings the draft was made on. */
const drafts = new Map<string, { base: string; value: unknown }>();

/** The draft of `key`, unless the saved settings under it changed since: then it is dropped. */
export function readDraft<T>(key: string, base: string): T | null {
  const d = drafts.get(key);
  if (!d) return null;
  if (d.base !== base) {
    drafts.delete(key);
    return null;
  }
  return d.value as T;
}

export function writeDraft(key: string, base: string, value: unknown): void {
  drafts.set(key, { base, value });
}

export function clearDraft(key: string): void {
  drafts.delete(key);
}

/** Sign-out: the next person at this desk does not get the last one's edits. */
export function clearAllDrafts(): void {
  drafts.clear();
}

/**
 * The draft of a page that edits one stored bot (TradingView, Pine).
 * `saved`: the form of the stored settings. `strip` removes what must not be
 * kept, such as a typed passphrase.
 */
export function useFormDraft<F>({ key, form, setForm, saved, strip }: { key: string; form: F; setForm: (f: F) => void; saved: F; strip?: (f: F) => F }) {
  const [restored, setRestored] = useState(false);
  // Only the user's own edits are a draft, never a form just filled in.
  const touched = useRef(false);
  const base = JSON.stringify(saved);

  /** Fills the form when the stored bot is read: with its draft, if there is one. */
  const seed = () => {
    const d = readDraft<F>(key, base);
    setForm(d ?? saved);
    if (!touched.current) setRestored(d !== null);
  };
  const touch = useCallback(() => {
    touched.current = true;
  }, []);
  const forget = useCallback(() => {
    touched.current = false;
    clearDraft(key);
    setRestored(false);
  }, [key]);
  const discard = () => {
    forget();
    setForm(saved);
  };

  const value = JSON.stringify(strip ? strip(form) : form);
  useEffect(() => {
    if (!touched.current) return;
    if (value === base) {
      clearDraft(key);
      setRestored(false);
    } else writeDraft(key, base, JSON.parse(value));
  }, [key, base, value]);

  return { restored, seed, touch, forget, discard };
}
