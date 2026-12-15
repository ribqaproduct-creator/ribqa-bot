// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { isTyping, shellShortcut, shortcutKeys, tabShortcut, type KeyInput } from "./shortcuts";

const key = (k: string, mods: Partial<Omit<KeyInput, "key">> = {}): KeyInput => ({
  key: k,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
});

describe("shell shortcuts on Windows (as in 0.3.24, except Alt+Arrow in a field)", () => {
  const win = (k: KeyInput, typing = false) => shellShortcut(k, typing, "windows");

  it("Ctrl+1..9, Ctrl+, and Ctrl+B, also while typing", () => {
    for (const typing of [false, true]) {
      expect(win(key("1", { ctrlKey: true }), typing)).toEqual({ kind: "jump", index: 0 });
      expect(win(key("9", { ctrlKey: true }), typing)).toEqual({ kind: "jump", index: 8 });
      expect(win(key(",", { ctrlKey: true }), typing)).toEqual({ kind: "settings" });
      expect(win(key("B", { ctrlKey: true }), typing)).toEqual({ kind: "sidebar" });
    }
    expect(win(key("0", { ctrlKey: true }))).toBeNull();
    expect(win(key("1", { ctrlKey: true, shiftKey: true }))).toBeNull();
    expect(win(key("1", { ctrlKey: true, altKey: true }))).toBeNull();
  });

  it("Cmd (the Windows key) does nothing there", () => {
    expect(win(key("1", { metaKey: true }))).toBeNull();
    expect(win(key("[", { metaKey: true }))).toBeNull();
  });

  it("Alt+Left/Right goes back and forward outside a field", () => {
    expect(win(key("ArrowLeft", { altKey: true }))).toEqual({ kind: "back" });
    expect(win(key("ArrowRight", { altKey: true }))).toEqual({ kind: "forward" });
    expect(win(key("ArrowLeft", { altKey: true, ctrlKey: true }))).toBeNull();
  });

  it("Alt+Left/Right in a field does not navigate, and WebView2 does not either", () => {
    expect(win(key("ArrowLeft", { altKey: true }), true)).toEqual({ kind: "swallow" });
    expect(win(key("ArrowRight", { altKey: true }), true)).toEqual({ kind: "swallow" });
  });

  it("bare keys only outside fields and without modifiers", () => {
    expect(win(key("n"))).toEqual({ kind: "newBot" });
    expect(win(key("N"))).toEqual({ kind: "newBot" });
    expect(win(key("/"))).toEqual({ kind: "search" });
    expect(win(key("Escape"))).toEqual({ kind: "escape" });
    expect(win(key("n"), true)).toBeNull();
    expect(win(key("/"), true)).toBeNull();
    expect(win(key("n", { altKey: true }))).toBeNull();
    expect(win(key("x"))).toBeNull();
  });
});

describe("shell shortcuts on macOS", () => {
  const mac = (k: KeyInput, typing = false) => shellShortcut(k, typing, "macos");

  it("Cmd where Windows has Ctrl", () => {
    expect(mac(key("3", { metaKey: true }))).toEqual({ kind: "jump", index: 2 });
    expect(mac(key(",", { metaKey: true }))).toEqual({ kind: "settings" });
    expect(mac(key("b", { metaKey: true }))).toEqual({ kind: "sidebar" });
    // Control+digit switches Spaces on a Mac: left to macOS.
    expect(mac(key("3", { ctrlKey: true }))).toBeNull();
    expect(mac(key("b", { ctrlKey: true }))).toBeNull();
    expect(mac(key("3", { metaKey: true, ctrlKey: true }))).toBeNull();
  });

  it("Cmd+[ and Cmd+] go back and forward, by key or by physical key", () => {
    expect(mac(key("[", { metaKey: true }))).toEqual({ kind: "back" });
    expect(mac(key("]", { metaKey: true }))).toEqual({ kind: "forward" });
    // A layout where the key left of P is not "[" (Turkish Q: ğ).
    expect(mac({ ...key("ğ", { metaKey: true }), code: "BracketLeft" })).toEqual({ kind: "back" });
    expect(mac({ ...key("ü", { metaKey: true }), code: "BracketRight" })).toEqual({ kind: "forward" });
    expect(mac(key("[", { metaKey: true }), true)).toBeNull();
  });

  it("Option+Left/Right is the text cursor's, never navigation", () => {
    for (const typing of [false, true]) {
      expect(mac(key("ArrowLeft", { altKey: true }), typing)).toBeNull();
      expect(mac(key("ArrowRight", { altKey: true }), typing)).toBeNull();
    }
  });

  it("bare keys behave as on Windows", () => {
    expect(mac(key("n"))).toEqual({ kind: "newBot" });
    expect(mac(key("/"))).toEqual({ kind: "search" });
    expect(mac(key("Escape"))).toEqual({ kind: "escape" });
    expect(mac(key("n", { metaKey: true }))).toBeNull();
    expect(mac(key("n"), true)).toBeNull();
  });
});

describe("tab shortcuts", () => {
  it("Windows: Ctrl+Shift+Left/Right, not while typing (that selects words)", () => {
    expect(tabShortcut(key("ArrowRight", { ctrlKey: true, shiftKey: true }), false, "windows")).toBe(1);
    expect(tabShortcut(key("ArrowLeft", { ctrlKey: true, shiftKey: true }), false, "windows")).toBe(-1);
    expect(tabShortcut(key("ArrowLeft", { ctrlKey: true, shiftKey: true }), true, "windows")).toBeNull();
    expect(tabShortcut(key("ArrowLeft", { ctrlKey: true }), false, "windows")).toBeNull();
    expect(tabShortcut(key("]", { metaKey: true, shiftKey: true }), false, "windows")).toBeNull();
  });

  it("macOS: Cmd+Shift+[ and ], because Control+Arrow is Mission Control's", () => {
    // Shift turns [ into { on a US layout.
    expect(tabShortcut(key("{", { metaKey: true, shiftKey: true }), false, "macos")).toBe(-1);
    expect(tabShortcut(key("}", { metaKey: true, shiftKey: true }), false, "macos")).toBe(1);
    expect(tabShortcut({ ...key("Ğ", { metaKey: true, shiftKey: true }), code: "BracketLeft" }, false, "macos")).toBe(-1);
    expect(tabShortcut(key("}", { metaKey: true, shiftKey: true }), true, "macos")).toBeNull();
    expect(tabShortcut(key("ArrowRight", { ctrlKey: true, shiftKey: true }), false, "macos")).toBeNull();
    expect(tabShortcut(key("}", { metaKey: true }), false, "macos")).toBeNull();
  });
});

describe("isTyping", () => {
  it("is true in inputs, text areas, selects and editable content", () => {
    for (const tag of ["input", "textarea", "select"]) expect(isTyping(document.createElement(tag))).toBe(true);
    const div = document.createElement("div");
    expect(isTyping(div)).toBe(false);
    div.contentEditable = "true";
    // jsdom does not compute isContentEditable; the browser does.
    Object.defineProperty(div, "isContentEditable", { value: true });
    expect(isTyping(div)).toBe(true);
    expect(isTyping(null)).toBe(false);
  });
});

describe("the Settings table names the keys that are wired", () => {
  it("Windows keeps its 0.3.24 table", () => {
    expect(shortcutKeys("windows").map((r) => [r.action, r.keys.join("+")])).toEqual([
      ["jump", "Ctrl+1…9"],
      ["settings", "Ctrl+,"],
      ["newBot", "N"],
      ["search", "/"],
      ["sidebar", "Ctrl+B"],
      ["history", "Alt+←/→"],
      ["tabs", "Ctrl+Shift+←/→"],
      ["close", "Esc"],
      ["navList", "↑/↓"],
    ]);
  });

  it("macOS shows Cmd and the bracket keys", () => {
    const mac = Object.fromEntries(shortcutKeys("macos").map((r) => [r.action, r.keys.join("+")]));
    expect(mac).toMatchObject({ jump: "Cmd+1…9", settings: "Cmd+,", sidebar: "Cmd+B", history: "Cmd+[ / ]", tabs: "Cmd+Shift+[ / ]" });
    expect(Object.values(mac).join(" ")).not.toMatch(/Ctrl|Alt/);
  });
});
