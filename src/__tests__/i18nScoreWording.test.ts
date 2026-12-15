import { describe, expect, it } from "vitest";

/**
 * Sentinel's signal score does not separate winners from losers, so it is
 * labelled as a plain score, never as "evidence" ("Evidence-first signals",
 * "Min evidence score"), and the measured result is stated where the score is
 * used. This test keeps evidence wording out of every locale.
 */
const LOCALES = import.meta.glob("/src/i18n/locales/*/*.json", { import: "default", eager: true }) as Record<
  string,
  Record<string, unknown>
>;

/** The evidence word of each locale's old copy. */
const EVIDENCE_WORDS = [/evidence/i, /kanıt/i, /evidencia/i, /evidência/i, /bukti/i, /доказательн/i, /bằng chứng/i, /प्रमाण/, /साक्ष्य/];

const SCORE_KEYS = ["bots.skipReasons.belowConfidence"];

/** Removed in 0.3.24 with the signal bot form, the Signals page and the desk principles (signals retired). */
const RETIRED_KEYS = [
  "filters.minEvidence",
  "bots.principles.items.evidence.title",
  "signalsPage.evidence",
  "bots.minConfidence",
  "signalDesk.evidenceScoreTooltip",
];

function lookup(tree: Record<string, unknown>, key: string): unknown {
  return key.split(".").reduce<unknown>((o, k) => (o && typeof o === "object" ? (o as Record<string, unknown>)[k] : undefined), tree);
}

describe("the Sentinel score is not called evidence", () => {
  it("sees all 9 locales", () => {
    expect(Object.keys(LOCALES).length).toBe(9);
  });

  for (const [file, tree] of Object.entries(LOCALES)) {
    it(file, () => {
      for (const key of RETIRED_KEYS) expect(lookup(tree, key), `${file} ${key}`).toBeUndefined();
      for (const key of SCORE_KEYS) {
        const text = lookup(tree, key);
        expect(typeof text, `${file} ${key}`).toBe("string");
        for (const word of EVIDENCE_WORDS) expect(text as string, `${file} ${key}`).not.toMatch(word);
      }
    });
  }
});
