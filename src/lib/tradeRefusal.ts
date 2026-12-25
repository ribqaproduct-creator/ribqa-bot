import type { TFunction } from "i18next";
import { localizeDetail } from "@/lib/skipNotes";
import { localizeError } from "@/lib/errorText";

/**
 * Why an alert's entry was refused (`key` or `key|detail`): the entry
 * planner's own wording first, then the skip reason the bot feed uses, then
 * the error table.
 */
export function tradeRefusalText(t: TFunction, i18nExists: (key: string) => boolean, raw: string): string {
  const [head, ...rest] = raw.split("|");
  const code = head.trim();
  const detail = rest.join("|").trim();
  const own = `positions.tradeRefusal.${code}`;
  if (i18nExists(own)) return t(own, { detail });
  const skip = `bots.skipReasons.${code}`;
  if (i18nExists(skip)) return t(skip, { detail: detail ? localizeDetail(detail) : "" });
  return localizeError(raw);
}
