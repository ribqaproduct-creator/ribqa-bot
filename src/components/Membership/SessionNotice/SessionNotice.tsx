import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { Button } from "@/components/ui/Button/Button";
import { openSignIn } from "@/lib/signIn";

/**
 * Said once, above the page: the server ended the session, or a saved
 * session could not be resumed at launch. Someone who never signed in, or
 * signed out, sees nothing.
 */
export function SessionNotice() {
  const { t } = useTranslation();
  const { membership } = useDeskContext();
  const { sessionNotice, dismissNotice } = membership;
  return (
    <div role="status">
      {sessionNotice ? (
        <div className="ae-banner" data-tone="info">
          <span>{t(`membership.notice.${sessionNotice}`)}</span>
          <span className="ae-toolbar">
            <Button size="xs" variant="secondary" onClick={openSignIn}>
              {t("membership.signIn")}
            </Button>
            <Button size="xs" variant="ghost" onClick={dismissNotice}>
              {t("botControl.dismiss")}
            </Button>
          </span>
        </div>
      ) : null}
    </div>
  );
}
