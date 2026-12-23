import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "@/app/AppShell/icons";
import { CodeForm } from "@/components/Membership/LoginForm/CodeForm";
import { LoginForm } from "@/components/Membership/LoginForm/LoginForm";
import type { MembershipController } from "@/components/Membership/useMembership";
import { closeSignIn, useSignInOpen } from "@/lib/signIn";
import "./SignInDialog.css";

/**
 * Sign in to ribqa.com over whatever the user was doing: the password step,
 * then the code step for a two-factor account. A native modal: the browser
 * keeps focus inside, closes it on Esc and gives focus back to the button
 * that opened it. It closes itself once signed in.
 */
export function SignInDialog({ membership }: { membership: MembershipController }) {
  const { t } = useTranslation();
  const open = useSignInOpen();
  const ref = useRef<HTMLDialogElement>(null);
  const { view, busy, error, signIn, submitCode, backToPassword, cancelSignIn } = membership;

  useEffect(() => {
    if (open && !ref.current?.open) ref.current?.showModal();
  }, [open]);

  useEffect(() => {
    if (open && view.authenticated) ref.current?.close();
  }, [open, view.authenticated]);

  // The vault locked underneath: do not come back with the desk.
  useEffect(() => closeSignIn, []);

  if (!open) return null;
  const code = view.twoFactorPending === true;
  return (
    <dialog
      ref={ref}
      className="ae-signin"
      aria-label={t(code ? "membership.codeTitle" : "membership.signInTitle")}
      // A sign-in on its way finishes first: its answer decides what is shown.
      onCancel={(e) => busy && e.preventDefault()}
      onClose={() => {
        cancelSignIn();
        closeSignIn();
        // The browser gave focus back to the button that opened it, unless that
        // button is gone (signed in): then the page takes it, not the document.
        const at = document.activeElement;
        if (!at || at === document.body || ref.current?.contains(at)) document.getElementById("ae-main-content")?.focus();
      }}
    >
      {code ? (
        <CodeForm onSubmit={submitCode} onBack={backToPassword} busy={busy} error={error} />
      ) : (
        <LoginForm onSignIn={signIn} busy={busy} error={error} />
      )}
      <button type="button" className="ae-signin__close" aria-label={t("membership.closeSignIn")} disabled={busy} onClick={() => ref.current?.close()}>
        <Icon name="close" size={14} />
      </button>
    </dialog>
  );
}
