import { useId } from "react";
import { useTranslation } from "react-i18next";
import { testnetWordingOn } from "@/i18n/testnetWording";
import "./OkxRegion.css";

/**
 * The OKX site a key was made on (`venue::okx::region`). The API cannot tell,
 * so the user picks it. Only okx.com keys are stored; a Türkiye resident's
 * key is stored with real money closed. The vault refuses the rest again.
 */
export const OKX_REGIONS = ["global", "global_tr", "eea", "us_au", "tr"] as const;
export type OkxRegion = (typeof OKX_REGIONS)[number];

const LABEL: Record<OkxRegion, string> = {
  global: "vault.okxRegionGlobal",
  global_tr: "vault.okxRegionGlobalTr",
  eea: "vault.okxRegionEea",
  us_au: "vault.okxRegionUsAu",
  tr: "vault.okxRegionTr",
};

const REFUSED_NOTE: Partial<Record<OkxRegion, string>> = {
  eea: "vault.okxRegionNoteEea",
  us_au: "vault.okxRegionNoteUsAu",
  tr: "vault.okxRegionNoteTr",
};

/** A region the vault stores a key for. The TESTNET build also takes EEA demo keys. */
export const okxRegionAccepted = (region: string): boolean =>
  region === "global" || region === "global_tr" || (region === "eea" && testnetWordingOn());

interface OkxRegionFieldProps {
  value: string;
  onChange: (region: string) => void;
  disabled?: boolean;
}

export function OkxRegionField({ value, onChange, disabled }: OkxRegionFieldProps) {
  const { t } = useTranslation();
  const id = useId();
  const hintId = `${id}-hint`;
  const noteId = `${id}-note`;
  const refused = okxRegionAccepted(value) ? undefined : REFUSED_NOTE[value as OkxRegion];
  const note = refused ? t(refused) : value === "global_tr" ? t("vault.okxRegionTurkeyNote") : null;
  return (
    <div className="ae-field ae-okxregion">
      <label className="ae-field__label" htmlFor={id}>
        {`${t("vault.okxRegion")} *`}
      </label>
      <select
        id={id}
        className="ae-field__input"
        required
        value={value}
        onChange={(e) => onChange(e.target.value)}
        disabled={disabled}
        aria-describedby={note ? `${hintId} ${noteId}` : hintId}
        data-testid="okx-region"
      >
        <option value="" disabled>
          {t("vault.okxRegionPick")}
        </option>
        {OKX_REGIONS.map((r) => (
          <option key={r} value={r}>
            {t(LABEL[r])}
          </option>
        ))}
      </select>
      <p id={hintId} className="ae-field__hint">
        {t("vault.okxRegionHint")}
      </p>
      {note ? (
        <p id={noteId} className={refused ? "ae-error" : "ae-subtle"} role="note">
          {note}
        </p>
      ) : null}
      <p className="ae-field__hint">{t("vault.okxTransferNote")}</p>
    </div>
  );
}
