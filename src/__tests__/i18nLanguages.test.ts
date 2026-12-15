import { describe, expect, it } from "vitest";
import i18n, { LANGUAGES } from "@/i18n";
import en from "@/i18n/locales/en/en.json";

// Every offered language must actually resolve to its own strings. pt-BR
// silently fell back to English (region stripped before the supported check).
describe("every app language resolves to its own translations", () => {
  for (const { code } of LANGUAGES) {
    it(code, async () => {
      await i18n.changeLanguage(code);
      expect(i18n.resolvedLanguage).toBe(code);
      if (code !== "en") expect(i18n.t("nav.dashboard")).not.toBe(en.nav.dashboard);
    });
  }

  it("a Portuguese browser without a region gets pt-BR, not English", async () => {
    await i18n.changeLanguage("pt-PT");
    expect(i18n.t("nav.dashboard")).toBe(i18n.getFixedT("pt-BR")("nav.dashboard"));
  });

  it("a German system locale (de-DE, de-AT, de-CH) gets German", async () => {
    for (const tag of ["de-DE", "de-AT", "de-CH"]) {
      await i18n.changeLanguage(tag);
      expect(i18n.resolvedLanguage, tag).toBe("de");
      expect(i18n.t("nav.dashboard"), tag).toBe(i18n.getFixedT("de")("nav.dashboard"));
    }
    await i18n.changeLanguage("en");
  });
});
