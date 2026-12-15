import { modLabel, type Platform } from "@/lib/platform";

/**
 * The FAQ files name OS-specific things through tokens, filled in per
 * platform before the text is parsed:
 * - `{{mod}}`: the main modifier key, Ctrl on Windows, Cmd on macOS;
 * - `{{keychain}}`: where the sign-in and the vault salt are kept.
 * The Windows text is exactly what the files said before the tokens.
 */
const KEYCHAIN: Record<string, Record<Platform, string>> = {
  en: { windows: "Windows Credential Manager", macos: "macOS Keychain" },
  // Both end in "i", so "{{keychain}}'nde" reads right for either.
  tr: { windows: "Windows Kimlik Bilgileri Yöneticisi", macos: "macOS Anahtar Zinciri" },
  // The names in de.json (accountPage.keptInValue). Their articles differ
  // (die / der), so the German FAQ uses the token only inside parentheses.
  de: { windows: "Windows-Anmeldeinformationsverwaltung", macos: "macOS-Schlüsselbund" },
};

export function faqForPlatform(text: string, lang: string, platform: Platform): string {
  const keychain = (KEYCHAIN[lang] ?? KEYCHAIN.en)[platform];
  return text.replaceAll("{{mod}}", modLabel(platform)).replaceAll("{{keychain}}", keychain);
}
