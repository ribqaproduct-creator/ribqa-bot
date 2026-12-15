import { useTranslation } from "react-i18next";
import { Link } from "@/app/router/router";
import { localeForLanguage } from "@/i18n";
import { formatNumber } from "@/lib/format";
import { minimumLine, type FloorState } from "./budgetFloor";
import { capBlockLines, type CapBlock } from "./capBlock";

/**
 * Above the New bot form when the DCA/Grid budget cap stops a start. The
 * cap and the minimum budget are two causes: each keeps its own line, and
 * the minimum line is the Budget field's own (`minimumLine`, symbol minimum
 * included).
 */
export function CapBlockNotice({ cap, floor, rulesSymbol }: { cap: CapBlock; floor: FloorState; rulesSymbol: string | null }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const lines = capBlockLines(t, cap, locale);
  return (
    <section className="ae-capblock" aria-labelledby="strategy-cap-headline" data-testid="cap-block">
      <p id="strategy-cap-headline" className="ae-capblock__head">
        {lines.headline}
      </p>
      <p className="ae-capblock__line">{lines.facts}</p>
      {cap.minAboveFree ? (
        <p className="ae-capblock__line" data-testid="cap-block-minimum">
          {minimumLine(t, floor, locale, rulesSymbol)}
        </p>
      ) : null}
      <p className="ae-capblock__actions">
        {/* The cap follows the risk level; nothing on the page raises it on its own. */}
        <Link to="/risk?s=level" className="ae-link">
          {t("strategy.capBlock.raise")}
        </Link>
        {cap.bots.length > 0 ? (
          <Link to="/bots" className="ae-link">
            {t("strategy.capBlock.stopBot")}
          </Link>
        ) : null}
        <span>
          {cap.saveAllowed
            ? t("strategy.capBlock.saveStopped")
            : t("strategy.capBlock.saveOverCap", { cap: formatNumber(cap.cap, locale, { maximumFractionDigits: 2 }) })}
        </span>
      </p>
    </section>
  );
}
