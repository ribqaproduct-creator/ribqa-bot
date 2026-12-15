import { describe, expect, it } from "vitest";
import en from "@/i18n/locales/en/en.json";
import es from "@/i18n/locales/es/es.json";
import hi from "@/i18n/locales/hi/hi.json";
import id from "@/i18n/locales/id/id.json";
import ptBR from "@/i18n/locales/pt-BR/pt-BR.json";
import ru from "@/i18n/locales/ru/ru.json";
import tr from "@/i18n/locales/tr/tr.json";
import vi from "@/i18n/locales/vi/vi.json";
import de from "@/i18n/locales/de/de.json";
import faqEn from "@/faq/en.md?raw";
import faqTr from "@/faq/tr.md?raw";

/**
 * v0.4 (owner, 3 Dec 2026): the app gives no direction verdict on the
 * market. No "trend up / down", bullish / bearish, breakout / breakdown or
 * "BTC break" in any language: BTC is shown as numbers (close, 50-day
 * average, distance, 30-day change) and the ribqa.com regime gate by what it
 * does ("Long hold"). Spot flow stays buy pressure / sell pressure.
 *
 * The patterns are the verdict words each locale used before v0.4.
 */
const VERDICTS: Record<string, RegExp[]> = {
  en: [/\b(up|down)trend/i, /\bbullish\b/i, /\bbearish\b/i, /\bbreakout\b/i, /\bbreakdown\b/i, /\bBTC[- ]break\b/i, /\btrend (is )?(up|down)\b/i, /\bBTC trend\b/i, /\b(bull|bear) market/i],
  tr: [/düşüş trend/i, /yükseliş trend/i, /kırılım/i, /\bboğa/i, /\bayı piyasa/i, /BTC trendi/i, /yükselişe döndü/i, /düşüşe döndü/i],
  es: [/tendencia (alcista|bajista)/i, /\balcista\b/i, /\bbajista\b/i, /\bruptura\b/i, /tendencia (de )?BTC/i],
  "pt-BR": [/tendência de (alta|baixa)/i, /\brompimento\b/i, /\bruptura\b/i, /quebra do BTC/i, /virou de (alta|baixa)/i, /tendência (do )?BTC/i],
  ru: [/(нисходящ|восходящ)\S* тренд/i, /бычи|бычь|медвеж/i, /(^|\s)слом/i, /пробой/i, /тренд BTC/i],
  id: [/tren (naik|turun)/i, /\bbreakdown\b/i, /\bpatah\b/i, /BTC break/i, /berbalik (naik|turun)/i, /tren BTC/i],
  vi: [/xu hướng (tăng|giảm)/i, /phá vỡ/i, /(^|\s)gãy(\s|:|$)/i, /xu hướng BTC/i, /chuyển sang (tăng|giảm)/i],
  hi: [/गिरते ट्रेंड/, /गिरावट के रुझान/, /तेज़ी में/, /मंदी में/, /ब्रेकडाउन/, /BTC ब्रेक/, /BTC ट्रेंड/],
  de: [/aufwärtstrend/i, /abwärtstrend/i, /\bbullish\b/i, /\bbearish\b/i, /ausbruch/i, /durchbruch/i, /bullenmarkt/i, /bärenmarkt/i, /BTC[- ]Trend/i, /Trend (ist )?(nach )?(oben|unten)/i, /Trendwende/i],
};

/**
 * Strings that name a market move without judging today's market. Each is a
 * description of a rule or a computation, quoted from the ribqa.com
 * Before-you-trade payload (`byt.text.*`, `byt.reason.*`).
 */
const NOT_A_VERDICT = [/^byt\.text\./, /^byt\.reason\.similar_days_not_computed_v1$/];

const LOCALES: Record<string, unknown> = { en, tr, es, "pt-BR": ptBR, ru, id, vi, hi, de };

function strings(node: unknown, path = ""): [string, string][] {
  if (typeof node === "string") return [[path, node]];
  if (node && typeof node === "object") {
    return Object.entries(node as Record<string, unknown>).flatMap(([k, v]) => strings(v, path ? `${path}.${k}` : k));
  }
  return [];
}

function hits(lang: string, entries: [string, string][]): string[] {
  return entries
    .filter(([key]) => !NOT_A_VERDICT.some((re) => re.test(key)))
    .flatMap(([key, text]) => VERDICTS[lang].filter((re) => re.test(text)).map((re) => `${lang} ${key}: ${re} in "${text}"`));
}

describe("no direction verdicts in the app's text", () => {
  it("covers all 9 locales", () => {
    expect(Object.keys(LOCALES).sort()).toEqual(Object.keys(VERDICTS).sort());
    for (const lang of Object.keys(LOCALES)) expect(strings(LOCALES[lang]).length).toBeGreaterThan(3000);
  });

  for (const lang of Object.keys(VERDICTS)) {
    it(`${lang}: no locale string gives a direction verdict`, () => {
      expect(hits(lang, strings(LOCALES[lang]))).toEqual([]);
    });
  }

  it("the BTC readings are numbers: chip, panel and form note carry no direction label", () => {
    for (const lang of Object.keys(LOCALES)) {
      const all = Object.fromEntries(strings(LOCALES[lang]));
      expect(all["trend.chip"], lang).toContain("{{change}}");
      expect(all["trend.state.up"], lang).toBeUndefined();
      expect(all["trend.state.down"], lang).toBeUndefined();
      expect(all["byt.market.trendStates.up"], lang).toBeUndefined();
    }
  });

  /** The FAQ, one entry per line, so a failure names the line. */
  const faqLines = (text: string): [string, string][] => text.split(/\r?\n/).map((line, i) => [`faq line ${i + 1}`, line]);

  it("en: the FAQ gives no direction verdict", () => {
    expect(hits("en", faqLines(faqEn))).toEqual([]);
  });

  it("tr: the FAQ gives no direction verdict", () => {
    expect(hits("tr", faqLines(faqTr))).toEqual([]);
  });

  it("catches the words it is meant to catch", () => {
    expect(hits("en", [["x", "BTC is in a 50-day downtrend"]])).toHaveLength(1);
    expect(hits("tr", [["x", "BTC trendi: Düşüş"]])).toHaveLength(1);
    expect(hits("tr", [["x", "Kırılım"]])).toHaveLength(1);
    expect(hits("es", [["x", "Tendencia BTC: Bajista"]])).not.toHaveLength(0);
    expect(hits("de", [["x", "BTC-Trend: Abwärtstrend"]])).not.toHaveLength(0);
    expect(hits("en", [["byt.text.alt_long_guard_v1", "unless the trend turns up"]])).toHaveLength(0);
  });
});
