import data from "./marketFit.data.json";

/**
 * A template's test averages split by what BTC did in the month. Source:
 * the 0.4.0-form run (`source`, `sourceSha256` in the data file), 23 months,
 * deals valued at month end. Rising = BTC's last daily close of the month
 * above the last one before it, so a month's side is known only after it
 * ends. The means weigh every month equally.
 */
export interface FitBucket {
  meanPct: number;
  monthsPositive: number;
  months: number;
}

export interface TemplateFit {
  rising: FitBucket;
  falling: FitBucket;
}

/** First and last test month, "YYYY-MM". */
export const FIT_PERIOD: { first: string; last: string } = { first: data.firstMonth, last: data.lastMonth };

const TEMPLATES: Record<string, TemplateFit> = data.templates;

/** The split of a template in its unchanged 0.4.0 form; null when it was not in the test. */
export function templateFit(id: string): TemplateFit | null {
  return Object.hasOwn(TEMPLATES, id) ? TEMPLATES[id] : null;
}
