import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { InfoTip } from "@/components/ui/InfoTip/InfoTip";
import { agePassed, dealLife, markFor, shares, type DealLife } from "@/lib/ipc/strategy/dealLife";
import type { StrategySide } from "@/lib/ipc/strategy/strategy";

/**
 * Under an open DCA deal older than a day: what became of the paper farm's
 * deals that stayed open this long. Counts of the past, no advice. Nothing
 * is shown when the table cannot be read.
 */
export function DealAgeNote({ side, ageMs }: { side: StrategySide; ageMs: number }) {
  const { t } = useTranslation();
  const [life, setLife] = useState<DealLife | null>(null);
  const hours = agePassed(ageMs);
  const wanted = hours !== null;
  useEffect(() => {
    if (!wanted) return;
    let alive = true;
    dealLife()
      .then((v) => alive && setLife(v))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [wanted]);

  if (hours === null || !life) return null;
  const mark = markFor(life, side, hours);
  const days = hours / 24;
  return (
    <p className="ae-subtle ae-dealage">
      {mark?.enough
        ? t("strategy.dealAge.farm", { days, deals: mark.deals, ...shares(mark) })
        : t("strategy.dealAge.collecting", { days, deals: mark?.deals ?? 0 })}
      <InfoTip label={t("strategy.dealAge.infoLabel")} content={t("strategy.dealAge.info", { month: life.firstMonth })} size="sm" placement="top" align="end" />
    </p>
  );
}
