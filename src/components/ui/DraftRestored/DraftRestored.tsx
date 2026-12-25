import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/Button/Button";

/** Says that the form holds edits kept from before a lock, with the way to drop them. */
export function DraftRestored({ onDiscard }: { onDiscard: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="ae-banner" data-tone="info" role="status" data-testid="draft-restored">
      <span>{t("states.draftRestored")}</span>
      <Button size="xs" variant="secondary" onClick={onDiscard}>
        {t("states.draftDiscard")}
      </Button>
    </div>
  );
}
