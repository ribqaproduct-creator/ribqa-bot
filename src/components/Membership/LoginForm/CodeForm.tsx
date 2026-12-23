import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { motion } from "framer-motion";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/Button/Button";
import { TextField } from "@/components/ui/TextField/TextField";
import { enter } from "@/lib/motion";
import "./LoginForm.css";

interface CodeFormProps {
  onSubmit: (code: string) => Promise<void>;
  onBack: () => void;
  busy: boolean;
  error: string | null;
}

/**
 * The two-factor step of the ribqa.com sign-in: an authenticator code or a
 * recovery code. Recovery codes hold letters, so the field takes any text.
 */
export function CodeForm({ onSubmit, onBack, busy, error }: CodeFormProps) {
  const { t } = useTranslation();
  const [code, setCode] = useState("");
  const field = useRef<HTMLInputElement>(null);
  const helpId = useId();
  const errorId = useId();

  // The password form this replaces had the focus; a refused code gets it back.
  useEffect(() => {
    if (!busy) field.current?.focus();
  }, [busy]);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (busy || !code.trim()) return;
    try {
      await onSubmit(code);
    } catch {
      setCode("");
    }
  }

  return (
    <motion.form className="ae-login" onSubmit={handleSubmit} {...enter}>
      <header className="ae-login__head">
        <h1 className="ae-login__title">{t("membership.codeTitle")}</h1>
        <p id={helpId} className="ae-login__subtitle">
          {t("membership.codeSubtitle")} {t("membership.codeHint")}
        </p>
      </header>

      <TextField
        ref={field}
        label={t("membership.code")}
        type="text"
        name="one-time-code"
        autoComplete="one-time-code"
        autoCapitalize="none"
        spellCheck={false}
        maxLength={64}
        value={code}
        onChange={(e) => setCode(e.target.value)}
        disabled={busy}
        aria-invalid={error ? true : undefined}
        aria-describedby={error ? `${helpId} ${errorId}` : helpId}
        required
      />

      {error ? (
        <p id={errorId} className="ae-login__error" role="alert">
          {error}
        </p>
      ) : null}

      <Button type="submit" disabled={busy || !code.trim()}>
        {busy ? t("membership.signingIn") : t("membership.signIn")}
      </Button>
      <Button variant="secondary" onClick={onBack} disabled={busy}>
        {t("membership.codeBack")}
      </Button>
    </motion.form>
  );
}
