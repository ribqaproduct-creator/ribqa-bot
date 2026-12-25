/**
 * The tray and the way out of the app (mirrors src-tauri/src/app/tray.rs).
 * The window's X hides the window; the first time, Rust asks the UI to say
 * so (`CLOSE_EVENT`). A quit with bots running asks the UI for the warning
 * (`QUIT_EVENT`). The browser preview has no tray: every call is a no-op.
 */

import { inTauri, invoke, listenEvent, type Unlisten } from "../bridge";

export const CLOSE_EVENT = "app://close-to-tray";
export const QUIT_EVENT = "app://quit-requested";

/** One bot running when the quit was asked for. */
export interface RunningBot {
  /** "futures" | "spot" | "pump" | "tradingview" | "pine" | "dca" | "grid". */
  kind: string;
  /** The user's name for a DCA / Grid bot. */
  name: string | null;
  live: boolean;
}

export interface QuitSummary {
  bots: RunningBot[];
}

export function onCloseToTray(handler: () => void): Promise<Unlisten> {
  return listenEvent<null>(CLOSE_EVENT, () => handler());
}

export function onQuitRequested(handler: (summary: QuitSummary) => void): Promise<Unlisten> {
  return listenEvent<QuitSummary>(QUIT_EVENT, handler);
}

/** Quit now (the warning was confirmed). Waits for an entry in flight. */
export function appQuit(): Promise<void> {
  return inTauri() ? invoke<void>("app_quit") : Promise.resolve();
}

/** The tray notice was read: hide the window, straight away from now on. */
export function appHideToTray(): Promise<void> {
  return inTauri() ? invoke<void>("app_hide_to_tray") : Promise.resolve();
}

/**
 * The question Rust asked for is on the screen. Without this answer Rust
 * takes the UI for dead: the X hides the window by itself after 3 s, and the
 * next Quit goes through without the warning.
 */
export function appPromptShown(prompt: "quit" | "close"): Promise<void> {
  return inTauri() ? invoke<void>("app_prompt_shown", { prompt }) : Promise.resolve();
}

/** The tray menu in the UI's language. */
export function appTrayLabels(open: string, quit: string): Promise<void> {
  return inTauri() ? invoke<void>("app_tray_labels", { open, quit }) : Promise.resolve();
}

/** How many bots run now, by mode (Rust `RunningCounts`). */
export interface RunningCounts {
  paper: number;
  live: number;
}

export function appRunningCounts(): Promise<RunningCounts> {
  return inTauri() ? invoke<RunningCounts>("app_running_counts") : Promise.resolve({ paper: 0, live: 0 });
}
