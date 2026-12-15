import type { Platform } from "@/lib/platform";

/**
 * The app's keyboard shortcuts as pure functions of a key press, the focus
 * (typing in a field or not) and the platform. AppShell and Tabs act on the
 * result; Settings, General lists the same keys (`shortcutKeys`).
 *
 * Windows: Ctrl+1..9, Ctrl+, and Ctrl+B; Alt+Left/Right back and forward;
 * Ctrl+Shift+Left/Right previous and next tab.
 * macOS: Cmd where Windows has Ctrl; Cmd+[ and Cmd+] back and forward (the
 * Mac convention; Option+Arrow moves by word and is left alone); and
 * Cmd+Shift+[ and ] for tabs, because Control+Arrow belongs to Mission
 * Control.
 *
 * In a text field the history and tab keys do nothing, on every platform:
 * Option+Arrow and Ctrl+Shift+Arrow edit the text there. On Windows Alt+Arrow
 * in a field is still swallowed, or WebView2 would go back by itself.
 */
export interface KeyInput {
  key: string;
  code?: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

export type ShellAction =
  | { kind: "jump"; index: number }
  | { kind: "settings" }
  | { kind: "sidebar" }
  | { kind: "back" }
  | { kind: "forward" }
  /** Default prevented, nothing else. */
  | { kind: "swallow" }
  | { kind: "newBot" }
  | { kind: "search" }
  | { kind: "escape" };

const bracket = (e: KeyInput): "[" | "]" | null => {
  if (e.key === "[" || e.key === "{" || e.code === "BracketLeft") return "[";
  if (e.key === "]" || e.key === "}" || e.code === "BracketRight") return "]";
  return null;
};

/** The AppShell action of a key press, or null to leave it to the page. */
export function shellShortcut(e: KeyInput, typing: boolean, platform: Platform): ShellAction | null {
  const mac = platform === "macos";
  const primary = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey;
  if (primary && !e.altKey && !e.shiftKey) {
    const n = Number(e.key);
    if (n >= 1 && n <= 9) return { kind: "jump", index: n - 1 };
    if (e.key === ",") return { kind: "settings" };
    if (e.key.toLowerCase() === "b") return { kind: "sidebar" };
    if (mac) {
      const b = bracket(e);
      if (b) return typing ? null : { kind: b === "[" ? "back" : "forward" };
    }
  }
  if (!mac && e.altKey && !e.ctrlKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
    if (typing) return { kind: "swallow" };
    return { kind: e.key === "ArrowLeft" ? "back" : "forward" };
  }
  if (typing || e.ctrlKey || e.altKey || e.metaKey) return null;
  if (e.key === "n" || e.key === "N") return { kind: "newBot" };
  if (e.key === "/") return { kind: "search" };
  if (e.key === "Escape") return { kind: "escape" };
  return null;
}

/** Page-wide tab switching: -1 previous, +1 next, null not a tab key. */
export function tabShortcut(e: KeyInput, typing: boolean, platform: Platform): -1 | 1 | null {
  if (typing) return null;
  if (platform === "macos") {
    if (!e.metaKey || !e.shiftKey || e.ctrlKey || e.altKey) return null;
    const b = bracket(e);
    return b === "[" ? -1 : b === "]" ? 1 : null;
  }
  if (!e.ctrlKey || !e.shiftKey) return null;
  if (e.key === "ArrowRight") return 1;
  if (e.key === "ArrowLeft") return -1;
  return null;
}

/** Whether focus is in a field that takes text. */
export function isTyping(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el) return false;
  const tag = el.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || el.isContentEditable === true;
}

/** One row of the shortcut table in Settings, General. */
export interface ShortcutRow {
  keys: string[];
  action: "jump" | "settings" | "newBot" | "search" | "sidebar" | "history" | "tabs" | "close" | "navList";
}

/** The keys as wired above, with this platform's names. */
export function shortcutKeys(platform: Platform): ShortcutRow[] {
  const mac = platform === "macos";
  const mod = mac ? "Cmd" : "Ctrl";
  return [
    { keys: [mod, "1…9"], action: "jump" },
    { keys: [mod, ","], action: "settings" },
    { keys: ["N"], action: "newBot" },
    { keys: ["/"], action: "search" },
    { keys: [mod, "B"], action: "sidebar" },
    { keys: mac ? ["Cmd", "[ / ]"] : ["Alt", "←/→"], action: "history" },
    { keys: mac ? ["Cmd", "Shift", "[ / ]"] : ["Ctrl", "Shift", "←/→"], action: "tabs" },
    { keys: ["Esc"], action: "close" },
    { keys: ["↑/↓"], action: "navList" },
  ];
}
