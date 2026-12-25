import { useId, useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "@/app/router/router";
import { Button } from "@/components/ui/Button/Button";
import { PageShell } from "@/components/ui/PageShell/PageShell";
import { localizeError } from "@/lib/errorText";
import { useAction } from "@/lib/useAction";
import { openHelpLink, type HelpLink } from "@/lib/ipc/app/about";
import "./TermsScreen.css";

const DOCS: { link: HelpLink; key: string }[] = [
  { link: "terms", key: "terms.links.terms" },
  { link: "privacy", key: "terms.links.privacy" },
  { link: "riskNotice", key: "terms.links.risk" },
];

interface TermsScreenProps {
  /** Records the acceptance; an error code when it could not be saved. */
  onAccept: () => Promise<string | null>;
}

/**
 * The once-per-version acceptance of the website's Terms of Use, Privacy
 * Policy and risk notice. It takes the page's place, never the header's
 * "Stop all live" or the Positions page, so real money stays manageable
 * while it waits (AppShell, `termsCoverPage`).
 */
export function TermsScreen({ onAccept }: TermsScreenProps) {
  const { t } = useTranslation();
  const ids = useId();
  const box = useRef<HTMLInputElement>(null);
  const doc = useAction();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (!box.current?.checked) return;
    setBusy(true);
    setError(null);
    const err = await onAccept();
    setBusy(false);
    if (err) setError(localizeError(err));
  };

  return (
    <PageShell title={t("terms.title")} single>
      <form className="ae-terms" aria-labelledby={`${ids}-h`} onSubmit={(e) => void submit(e)}>
        <h2 id={`${ids}-h`} className="ae-section-title">
          {t("terms.heading")}
        </h2>
        <p>{t("terms.lede")}</p>
        <ul className="ae-terms__docs">
          {DOCS.map((d) => (
            <li key={d.link}>
              <button type="button" className="ae-link" onClick={() => doc.run(() => openHelpLink(d.link), t("membership.linkFailed"))}>
                {t(d.key)}
              </button>
            </li>
          ))}
        </ul>
        {doc.error}
        <p className="ae-muted">{t("terms.risk")}</p>
        <div className="ae-terms__check">
          <input
            ref={box}
            type="checkbox"
            id={`${ids}-ok`}
            name="accept"
            required
            onInvalid={(e) => e.currentTarget.setCustomValidity(t("terms.required"))}
            onChange={(e) => e.currentTarget.setCustomValidity("")}
          />
          <label htmlFor={`${ids}-ok`}>{t("terms.accept")}</label>
        </div>
        <div className="ae-toolbar">
          <Button type="submit" disabled={busy}>
            {t("terms.continue")}
          </Button>
        </div>
        {error ? (
          <p className="ae-error" role="alert">
            {error}
          </p>
        ) : null}
        <p className="ae-subtle">
          {t("terms.positionsNote")}{" "}
          <Link to="/positions" className="ae-link">
            {t("nav.positions")}
          </Link>
        </p>
      </form>
    </PageShell>
  );
}
