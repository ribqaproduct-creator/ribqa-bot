// Owner, 12 Dec 2026: no bot action may fail silently. Every code Rust can
// refuse a start, pause, resume, stop or delete with reads as a sentence next
// to the control, in every language, never as the raw code.
import { beforeAll, describe, expect, it } from "vitest";
import i18n from "@/i18n";
import { armItems, REFUSAL_CODES, refusalCode, refusalFix, refusalMessage, refusalText } from "./botControl";

const LANGS = ["en", "tr", "es", "pt-BR", "hi", "id", "vi", "ru", "de"];

beforeAll(async () => {
  await i18n.changeLanguage("en");
});

describe("refusal codes read as sentences", () => {
  it.each(LANGS)("%s: every code has its own text, not the raw code or the unknown fallback", async (lang) => {
    await i18n.changeLanguage(lang);
    const t = i18n.t.bind(i18n);
    const unknown = t("botControl.unknownRefusal", { code: "" }).replace("()", "").trim();
    for (const raw of REFUSAL_CODES) {
      const text = refusalText(t, raw);
      expect(text, `${lang} ${raw}`).not.toBe(raw);
      expect(text, `${lang} ${raw}`).not.toContain(refusalCode(raw) + ")");
      expect(text.startsWith(unknown.slice(0, 12)), `${lang} ${raw}: ${text}`).toBe(false);
      expect(text.length, raw).toBeGreaterThan(8);
    }
    await i18n.changeLanguage("en");
  });

  it("a locked vault is said in words (it showed liveVaultLocked before)", () => {
    expect(refusalText(i18n.t.bind(i18n), "liveVaultLocked")).toBe("The vault is locked: unlock it, then try again.");
  });

  it("an unknown code still shows a message with the code, never nothing", () => {
    expect(refusalText(i18n.t.bind(i18n), "somethingNew|x")).toBe("The app refused this action (somethingNew|x).");
  });

  it("a sentence already localized passes through", () => {
    expect(refusalText(i18n.t.bind(i18n), "Size per entry is below the minimum.")).toBe("Size per entry is below the minimum.");
  });

  it("refusals that need a fix elsewhere carry a link to it", () => {
    const t = i18n.t.bind(i18n);
    expect(refusalFix(t, "liveArmRequired", "/bots/sb_x")?.to).toBe("/bots/sb_x");
    expect(refusalFix(t, "liveKeyReplacedHeld", "/bots/sb_x")?.to).toBe("/positions?tab=exchange");
    expect(refusalFix(t, "budgetCapReached", "/bots/sb_x")?.to).toBe("/risk");
    expect(refusalFix(t, "paperOrderBelowSymbolMin", "/bots/sb_x")?.to).toBe("/bots/sb_x?tab=settings");
    expect(refusalMessage(t, "membershipInactive", null).link).toMatchObject({ to: "/account", account: true });
  });
});

describe("arming checks", () => {
  it("lists what blocks arming, each with its fix", () => {
    const t = i18n.t.bind(i18n);
    const r = armItems(t, { accountOk: false, vaultUnlocked: false, keyOk: false, venueOk: true, venueName: "Binance", tradingBlocked: false });
    expect(r.ready).toBe(false);
    expect(r.items.filter((i) => i.ok === false).map((i) => i.text)).toEqual(["Signed in to ribqa.com with an active account", "Vault unlocked", "Trade key for Binance saved"]);
    expect(r.items.every((i) => i.ok !== false || i.link)).toBe(true);
    const all = { accountOk: true, vaultUnlocked: true, keyOk: true, venueOk: true, venueName: "Binance", tradingBlocked: false };
    expect(armItems(t, all).ready).toBe(true);
    expect(armItems(t, { ...all, accountOk: false }).ready).toBe(false);
  });
});
