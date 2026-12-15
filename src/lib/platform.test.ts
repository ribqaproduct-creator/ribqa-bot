import { beforeAll, describe, expect, it } from "vitest";
import i18n from "@/i18n";
import en from "@/i18n/locales/en/en.json";
import tr from "@/i18n/locales/tr/tr.json";
import faqDe from "@/faq/de.md?raw";
import faqEn from "@/faq/en.md?raw";
import faqTr from "@/faq/tr.md?raw";
import { faqForPlatform } from "@/faq/platformText";
import { modLabel, osContext, platformOf } from "./platform";

// The user agents the two webviews send.
const WKWEBVIEW = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)";
const WEBVIEW2 =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";

describe("platform", () => {
  it("reads macOS from WKWebView and Windows from WebView2", () => {
    expect(platformOf(WKWEBVIEW)).toBe("macos");
    expect(platformOf(WEBVIEW2)).toBe("windows");
    // Anything else behaves as Windows did (vitest's jsdom on a Mac says
    // "darwin", so tests keep the Windows text on every CI runner).
    expect(platformOf("Mozilla/5.0 (darwin) AppleWebKit/537.36 (KHTML, like Gecko) jsdom/30.1.3")).toBe("windows");
    expect(platformOf("")).toBe("windows");
  });

  it("gives the i18n context and the modifier name", () => {
    expect(osContext("macos")).toBe("mac");
    expect(osContext("windows")).toBeUndefined();
    expect(modLabel("macos")).toBe("Cmd");
    expect(modLabel("windows")).toBe("Ctrl");
  });
});

describe("OS-specific strings", () => {
  beforeAll(async () => {
    await i18n.changeLanguage("en");
  });

  const KEYS = [
    "settings.themeHint.system",
    "settings.motionHint",
    "settings.notify.lede",
    "accountPage.keptInValue",
    "assistant.placeholder",
    "tray.notice.title",
    "tray.notice.body",
    "settings.telegram.lede",
    "settings.about.webview",
  ];

  it("Windows reads the 0.3.24 text, macOS its own", () => {
    const win = (k: string) => i18n.t(k, { context: osContext("windows"), current: "Light" });
    const mac = (k: string) => i18n.t(k, { context: osContext("macos"), current: "Light" });
    expect(win("settings.themeHint.system")).toBe("Follows Windows. Now: Light.");
    expect(mac("settings.themeHint.system")).toBe("Follows macOS. Now: Light.");
    expect(win("settings.motionHint")).toBe("Set in Windows: Settings, Accessibility, Visual effects, Animation effects.");
    expect(mac("settings.motionHint")).toBe("Set in macOS: System Settings > Accessibility > Motion > Reduce motion (on older macOS: Accessibility > Display).");
    // Mac review, 0.4.0: the close notice says menu bar on macOS, tray on Windows.
    expect(win("tray.notice.title")).toBe("The window goes to the tray");
    expect(mac("tray.notice.title")).toBe("The window goes to the menu bar");
    expect(mac("tray.notice.body")).not.toMatch(/tray/i);
    expect(mac("settings.telegram.lede")).not.toMatch(/tray/i);
    expect(win("settings.about.webview")).toBe("WebView2");
    expect(mac("settings.about.webview")).toBe("WebKit");
    expect(win("accountPage.keptInValue")).toBe("Windows Credential Manager");
    expect(mac("accountPage.keptInValue")).toBe("macOS Keychain");
    expect(win("assistant.placeholder")).toBe("Ctrl+Enter sends");
    expect(mac("assistant.placeholder")).toBe("Cmd+Enter sends");
    expect(win("settings.notify.lede")).toContain("as a Windows notification");
    expect(mac("settings.notify.lede")).toContain("as a macOS notification");
    for (const k of KEYS) expect(mac(k), k).not.toMatch(/Windows|Ctrl/);
  });

  it("every macOS variant exists and names no Windows thing, in English and Turkish", () => {
    const leaf = (obj: unknown, path: string): unknown => path.split(".").reduce((o, p) => (o as Record<string, unknown>)?.[p], obj);
    for (const k of KEYS) {
      for (const json of [en, tr]) {
        const v = leaf(json, `${k}_mac`);
        expect(typeof v, `${k}_mac`).toBe("string");
        expect(v as string).not.toMatch(/Windows|Ctrl|WebView2|\btray\b|tepsi/i);
      }
    }
    expect(leaf(tr, "accountPage.keptInValue_mac")).toBe("macOS Anahtar Zinciri");
  });
});

describe("FAQ per platform", () => {
  it("leaves no token behind", () => {
    for (const [lang, md] of [["en", faqEn], ["tr", faqTr], ["de", faqDe]] as const) {
      for (const p of ["windows", "macos"] as const) expect(faqForPlatform(md, lang, p)).not.toMatch(/\{\{\w+\}\}/);
    }
  });

  it("Windows reads the 0.3.24 sentences", () => {
    const win = faqForPlatform(faqEn, "en", "windows");
    expect(win).toContain("The arrow next to it collapses the sidebar; Ctrl+B does the same.");
    expect(win).toContain("For example: Ctrl+1…9 opens the menus, N opens a new bot, Ctrl+B collapses the sidebar.");
    expect(win).toContain("where the sign-in is kept (Windows Credential Manager)");
    expect(win).toContain("its own vault entry in Windows Credential Manager, so");
    const winTr = faqForPlatform(faqTr, "tr", "windows");
    expect(winTr).toContain("klavyeden Ctrl+B de aynı işi yapar.");
    expect(winTr).toContain("kendi kasa kaydını Windows Kimlik Bilgileri Yöneticisi'nde tutar;");
    const winDe = faqForPlatform(faqDe, "de", "windows");
    expect(winDe).toContain("Der Pfeil daneben klappt die Seitenleiste ein; Ctrl+B tut dasselbe.");
    expect(winDe).toContain("wo die Anmeldung gespeichert ist (Windows-Anmeldeinformationsverwaltung)");
    expect(winDe).toContain("Tresor-Eintrag getrennt ab (Windows-Anmeldeinformationsverwaltung);");
  });

  it("macOS names Cmd and the Keychain, never Windows or Ctrl", () => {
    const mac = faqForPlatform(faqEn, "en", "macos");
    expect(mac).toContain("Cmd+B does the same.");
    expect(mac).toContain("its own vault entry in macOS Keychain, so");
    expect(mac).not.toMatch(/Windows|Ctrl/);
    const macTr = faqForPlatform(faqTr, "tr", "macos");
    expect(macTr).toContain("kendi kasa kaydını macOS Anahtar Zinciri'nde tutar;");
    expect(macTr).not.toMatch(/Windows|Ctrl/);
    const macDe = faqForPlatform(faqDe, "de", "macos");
    expect(macDe).toContain("Cmd+B tut dasselbe.");
    expect(macDe).toContain("Tresor-Eintrag getrennt ab (macOS-Schlüsselbund);");
    expect(macDe).not.toMatch(/Windows|Ctrl/);
  });
});
