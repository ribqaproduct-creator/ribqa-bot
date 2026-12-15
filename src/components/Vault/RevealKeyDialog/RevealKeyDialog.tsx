import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/Button/Button";
import { TextField } from "@/components/ui/TextField/TextField";
import { errorMessage } from "@/lib/ipc/bridge";
import { exchangeName } from "@/lib/ipc/exchange/exchange";
import { useExchangeCatalog } from "@/lib/ipc/exchange/useExchangeCatalog";
import { vaultRevealCredential, type CredentialMeta, type RevealedCredential } from "@/lib/ipc/vault/vault";
import "@/components/ui/ConfirmDialog/ConfirmDialog.css";
import "./RevealKeyDialog.css";

/** How long revealed values stay in the dialog before they are dropped. */
export const REVEAL_VISIBLE_MS = 60_000;

/** What a hidden value shows: fixed length, so the mask tells nothing about the value. */
const MASK = "•".repeat(16);

type FieldId = "apiKey" | "apiSecret" | "passphrase";

interface RevealKeyDialogProps {
  /** The key to show; null = closed. */
  cred: CredentialMeta | null;
  onClose: () => void;
}

/**
 * Settings, Show key: the vault password again, then the stored API key,
 * secret and passphrase, each masked until the user asks. The values live in
 * this dialog's state only and are dropped when it closes or after
 * `REVEAL_VISIBLE_MS`, whichever comes first.
 *
 * Same frame as ConfirmDialog: focus stays inside, Esc and the scrim close,
 * focus returns to the control that opened it.
 */
export function RevealKeyDialog({ cred, onClose }: RevealKeyDialogProps) {
  if (!cred) return null;
  // Keyed: a new key starts from an empty dialog, nothing carried over.
  return <RevealKeyBox key={`${cred.exchangeId}:${cred.label}`} cred={cred} onClose={onClose} />;
}

function RevealKeyBox({ cred, onClose }: { cred: CredentialMeta; onClose: () => void }) {
  const { t } = useTranslation();
  const { exchanges } = useExchangeCatalog(t("common.exchangeListFailed"));
  const titleId = useId();
  const boxRef = useRef<HTMLDivElement>(null);
  const passwordRef = useRef<HTMLInputElement>(null);
  const returnTo = useRef<Element | null>(null);
  const [password, setPassword] = useState("");
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [expired, setExpired] = useState(false);
  const [values, setValues] = useState<RevealedCredential | null>(null);
  const [shown, setShown] = useState<Record<FieldId, boolean>>({ apiKey: false, apiSecret: false, passphrase: false });
  const [copied, setCopied] = useState<{ field: FieldId; ok: boolean } | null>(null);
  const [secondsLeft, setSecondsLeft] = useState(REVEAL_VISIBLE_MS / 1000);
  const alive = useRef(true);

  const close = () => {
    setValues(null);
    setPassword("");
    onClose();
  };
  const closeRef = useRef(close);
  closeRef.current = close;

  // Focus in, Esc closes, Tab stays inside, focus back out on close.
  useEffect(() => {
    alive.current = true;
    returnTo.current = document.activeElement;
    requestAnimationFrame(() => passwordRef.current?.focus());
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        closeRef.current();
      } else if (e.key === "Tab" && boxRef.current) {
        const items = boxRef.current.querySelectorAll<HTMLElement>("input, button:not([disabled])");
        if (items.length === 0) return;
        const first = items[0];
        const last = items[items.length - 1];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    document.addEventListener("keydown", onKey, true);
    return () => {
      alive.current = false;
      document.removeEventListener("keydown", onKey, true);
      (returnTo.current as HTMLElement | null)?.focus?.();
    };
  }, []);

  // Revealed values expire: dropped from state after REVEAL_VISIBLE_MS.
  useEffect(() => {
    if (!values) return;
    const started = Date.now();
    setSecondsLeft(Math.round(REVEAL_VISIBLE_MS / 1000));
    const tick = window.setInterval(() => {
      setSecondsLeft(Math.max(0, Math.ceil((REVEAL_VISIBLE_MS - (Date.now() - started)) / 1000)));
    }, 1000);
    const drop = window.setTimeout(() => {
      setValues(null);
      setShown({ apiKey: false, apiSecret: false, passphrase: false });
      setCopied(null);
      setExpired(true);
      requestAnimationFrame(() => passwordRef.current?.focus());
    }, REVEAL_VISIBLE_MS);
    return () => {
      window.clearInterval(tick);
      window.clearTimeout(drop);
    };
  }, [values]);

  useEffect(() => {
    if (!copied) return;
    const id = window.setTimeout(() => setCopied(null), 2000);
    return () => window.clearTimeout(id);
  }, [copied]);

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!password || checking) return;
    setChecking(true);
    setError(null);
    setExpired(false);
    const typed = password;
    // The password is not kept once it is sent, right or wrong.
    setPassword("");
    try {
      const v = await vaultRevealCredential(cred.exchangeId, cred.label, typed);
      if (alive.current) setValues(v);
    } catch (err) {
      if (!alive.current) return;
      // The third wrong password locks the vault (errors.vaultRevealLockout);
      // the desk then shows the unlock screen and this dialog goes with it.
      setError(errorMessage(err, t("vault.error")));
      requestAnimationFrame(() => passwordRef.current?.focus());
    } finally {
      if (alive.current) setChecking(false);
    }
  }

  async function copy(field: FieldId, text: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopied({ field, ok: true });
    } catch {
      setCopied({ field, ok: false });
    }
  }

  const ed25519 = (values?.keyType ?? cred.keyType) === "ed25519";
  const fields: { id: FieldId; label: string; value: string }[] = values
    ? [
        { id: "apiKey" as const, label: t("vault.apiKey"), value: values.apiKey },
        { id: "apiSecret" as const, label: ed25519 ? t("vault.reveal.privateKey") : t("vault.apiSecret"), value: values.apiSecret },
        ...(values.passphrase ? [{ id: "passphrase" as const, label: t("vault.passphrase"), value: values.passphrase }] : []),
      ]
    : [];

  return createPortal(
    <div className="ae-dialog">
      <button type="button" className="ae-dialog__scrim" aria-label={t("vault.reveal.close")} tabIndex={-1} onClick={close} />
      <div ref={boxRef} className="ae-dialog__box ae-reveal" role="dialog" aria-modal="true" aria-labelledby={titleId}>
        <h2 id={titleId} className="ae-dialog__title">
          {t("vault.reveal.title", { exchange: exchangeName(cred.exchangeId, exchanges), label: cred.label })}
        </h2>
        <p className="ae-reveal__warn">{t("vault.reveal.warning")}</p>

        {values ? (
          <>
            <dl className="ae-reveal__fields">
              {fields.map((f) => (
                <div key={f.id} className="ae-reveal__field">
                  <dt className="ae-reveal__label">{f.label}</dt>
                  <dd className="ae-reveal__row">
                    <span className="ae-reveal__value mono" data-testid={`reveal-${f.id}`} data-shown={shown[f.id] || undefined}>
                      {shown[f.id] ? f.value : MASK}
                    </span>
                    <span className="ae-reveal__buttons">
                      <Button
                        variant="secondary"
                        size="xs"
                        aria-pressed={shown[f.id]}
                        aria-label={`${shown[f.id] ? t("vault.reveal.hide") : t("vault.reveal.show")}: ${f.label}`}
                        onClick={() => setShown((s) => ({ ...s, [f.id]: !s[f.id] }))}
                      >
                        {shown[f.id] ? t("vault.reveal.hide") : t("vault.reveal.show")}
                      </Button>
                      <Button variant="secondary" size="xs" aria-label={`${t("vault.reveal.copy")}: ${f.label}`} onClick={() => void copy(f.id, f.value)}>
                        {t("vault.reveal.copy")}
                      </Button>
                    </span>
                    <span className="ae-reveal__copied" role="status">
                      {copied?.field === f.id ? (copied.ok ? t("vault.reveal.copied") : t("vault.reveal.copyFailed")) : ""}
                    </span>
                  </dd>
                </div>
              ))}
            </dl>
            <p className="ae-subtle" data-testid="reveal-countdown">
              {t("vault.reveal.hidesIn", { seconds: secondsLeft })}
            </p>
            <div className="ae-dialog__actions">
              <Button size="sm" onClick={close}>
                {t("vault.reveal.done")}
              </Button>
            </div>
          </>
        ) : (
          <form className="ae-reveal__form" onSubmit={submit}>
            <TextField
              ref={passwordRef}
              label={t("vault.password")}
              type="password"
              autoComplete="current-password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              disabled={checking}
              hint={t("vault.reveal.passwordHint")}
            />
            {expired ? (
              <p className="ae-subtle" role="status">
                {t("vault.reveal.expired")}
              </p>
            ) : null}
            {error ? (
              <p className="ae-error" role="alert">
                {error}
              </p>
            ) : null}
            <div className="ae-dialog__actions">
              <Button variant="secondary" size="sm" onClick={close}>
                {t("states.cancel")}
              </Button>
              <Button type="submit" size="sm" disabled={!password || checking}>
                {checking ? t("vault.reveal.checking") : t("vault.reveal.submit")}
              </Button>
            </div>
          </form>
        )}
      </div>
    </div>,
    document.body,
  );
}
