/**
 * The terms acceptance (mirrors src-tauri/src/app/terms.rs): asked once per
 * app version, stored in the local database with the version accepted.
 * `npm run dev` has no backend and no first run: the browser preview counts
 * as accepted.
 */

import { inTauri, invoke } from "../bridge";

export interface TermsStatus {
  /** This app version was accepted. */
  accepted: boolean;
  /** The version accepted last, if any. */
  acceptedVersion: string | null;
}

const PREVIEW: TermsStatus = { accepted: true, acceptedVersion: null };

export function termsStatus(): Promise<TermsStatus> {
  return inTauri() ? invoke<TermsStatus>("terms_status") : Promise.resolve(PREVIEW);
}

export function termsAccept(): Promise<TermsStatus> {
  return inTauri() ? invoke<TermsStatus>("terms_accept") : Promise.resolve(PREVIEW);
}
