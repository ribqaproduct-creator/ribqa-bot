/**
 * The desktop platform the webview runs on, read from its user agent:
 * WKWebView on macOS reports "Macintosh; Intel Mac OS X" (on Apple silicon
 * too), WebView2 on Windows "Windows NT". It is synchronous, so a keyboard
 * handler or a label can use it directly. Everything that is not macOS
 * behaves as Windows, which keeps the Windows build exactly as it was.
 */
export type Platform = "macos" | "windows";

export function platformOf(userAgent: string): Platform {
  return /Macintosh|Mac OS X/.test(userAgent) ? "macos" : "windows";
}

export function currentPlatform(): Platform {
  return typeof navigator === "undefined" ? "windows" : platformOf(navigator.userAgent ?? "");
}

/**
 * i18next context for text that names the operating system: `"mac"` reads
 * the `<key>_mac` variant on macOS; on Windows the plain key, unchanged.
 */
export function osContext(platform: Platform = currentPlatform()): "mac" | undefined {
  return platform === "macos" ? "mac" : undefined;
}

/** The main modifier key's label: Cmd on macOS, Ctrl elsewhere. */
export function modLabel(platform: Platform = currentPlatform()): string {
  return platform === "macos" ? "Cmd" : "Ctrl";
}
