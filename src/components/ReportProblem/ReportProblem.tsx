import { useId, useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { useDiagnostics } from "@/components/ReportProblem/diagnostics";
import { Button } from "@/components/ui/Button/Button";
import { errorMessage } from "@/lib/ipc/bridge";
import { useAction } from "@/lib/useAction";
import { openHelpLink } from "@/lib/ipc/app/about";
import { sendReport } from "@/lib/ipc/app/report";
import "./ReportProblem.css";

const MIN = 10;
const MAX = 4000;
/**
 * The first rule of app/report.rs: a run this long is an API key or secret.
 * Rust also refuses a passphrase next to its label and the like; its
 * `reportHasKey` shows at the message, as this one does.
 */
const KEY_RUN = /[A-Za-z0-9]{32,}/;

/** What was typed, kept while the app runs: closing the dialog loses nothing. */
const draft = { message: "", replyTo: "", withDetails: true };

/** The mail as support receives it (internal/handlers/app_reports.go). */
function mailText(message: string, replyTo: string, details: string): string {
  return `${message.trim()}\n\n--\nReply to: ${replyTo.trim() || "not given"}${details ? `\n\n${details}` : ""}`;
}

/** The "Report a problem" button and its dialog. */
export function ReportProblem() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button variant="secondary" size="sm" onClick={() => setOpen(true)}>
        {t("report.open")}
      </Button>
      {open ? <ReportDialog onClosed={() => setOpen(false)} /> : null}
    </>
  );
}

/**
 * Says what will be sent before it is sent: the preview is the whole report.
 * A native modal, so the browser holds the focus, closes it on Esc and gives
 * the focus back to the button.
 */
function ReportDialog({ onClosed }: { onClosed: () => void }) {
  const { t } = useTranslation();
  const diagnostics = useDiagnostics();
  const [message, setMessage] = useState(draft.message);
  const [replyTo, setReplyTo] = useState(draft.replyTo);
  const [withDetails, setWithDetails] = useState(draft.withDetails);
  const [invalid, setInvalid] = useState<"short" | "key" | null>(null);
  const [state, setState] = useState<"edit" | "sending" | "sent">("edit");
  const mail = useAction();
  const [failure, setFailure] = useState<string | null>(null);
  const ref = useRef<HTMLDialogElement | null>(null);
  const messageRef = useRef<HTMLTextAreaElement>(null);
  const id = useId();
  const details = withDetails ? diagnostics : "";
  const sending = state === "sending";

  const problem = () => (message.trim().length < MIN ? "short" : KEY_RUN.test(message) ? "key" : null);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (sending) return;
    const bad = problem();
    setInvalid(bad);
    if (bad) {
      messageRef.current?.focus();
      return;
    }
    setState("sending");
    setFailure(null);
    try {
      await sendReport({ message, replyTo, details });
      draft.message = "";
      setState("sent");
    } catch (err) {
      setState("edit");
      if (String(err) === "reportHasKey") {
        setInvalid("key");
        messageRef.current?.focus();
        return;
      }
      setFailure(errorMessage(err, t("errors.reportFailed")));
    }
  };

  return (
    <dialog
      ref={(el) => {
        ref.current = el;
        if (el && !el.open) el.showModal();
      }}
      className="ae-report"
      aria-labelledby={`${id}-title`}
      // A report on its way finishes first: its answer decides what is shown.
      onCancel={(e) => sending && e.preventDefault()}
      onClose={onClosed}
    >
      <h2 id={`${id}-title`} className="ae-dialog__title">
        {t("report.title")}
      </h2>
      <p role="status" className={state === "sent" ? "ae-report__sent" : "ae-report__quiet"}>
        {state === "sent" ? t(replyTo.trim() ? "report.sentReply" : "report.sent") : ""}
      </p>
      {state === "sent" ? (
        <div className="ae-dialog__actions">
          <Button size="sm" onClick={() => ref.current?.close()}>
            {t("report.close")}
          </Button>
        </div>
      ) : (
        <form className="ae-report__form" onSubmit={(e) => void submit(e)}>
          <div className="ae-field">
            <label className="ae-field__label" htmlFor={`${id}-msg`}>
              {t("report.message")}
            </label>
            <textarea
              ref={messageRef}
              id={`${id}-msg`}
              name="message"
              className="ae-field__input ae-report__msg"
              rows={5}
              required
              maxLength={MAX}
              value={message}
              aria-invalid={invalid !== null}
              aria-describedby={invalid ? `${id}-err ${id}-hint` : `${id}-hint`}
              onChange={(e) => {
                setMessage((draft.message = e.target.value));
                setInvalid(null);
              }}
              // The browser's own bubble is not in the app's language.
              onInvalid={(e) => {
                e.preventDefault();
                setInvalid("short");
                messageRef.current?.focus();
              }}
            />
            {invalid ? (
              <p id={`${id}-err`} className="ae-report__err">
                {t(invalid === "key" ? "errors.reportHasKey" : "errors.reportLength")}
              </p>
            ) : null}
            <p id={`${id}-hint`} className="ae-field__hint">
              {t("report.messageHint")}
            </p>
          </div>
          <div className="ae-field">
            <label className="ae-field__label" htmlFor={`${id}-mail`}>
              {t("report.replyTo")}
            </label>
            <input
              id={`${id}-mail`}
              name="email"
              type="email"
              className="ae-field__input"
              autoComplete="email"
              autoCapitalize="none"
              spellCheck={false}
              maxLength={254}
              value={replyTo}
              onChange={(e) => setReplyTo((draft.replyTo = e.target.value))}
            />
          </div>
          <label className="ae-report__check">
            <input type="checkbox" name="details" checked={withDetails} onChange={(e) => setWithDetails((draft.withDetails = e.target.checked))} />
            {t("report.details")}
          </label>
          <h3 id={`${id}-prev`} className="ae-field__label">
            {t("report.preview")}
          </h3>
          <pre className="ae-report__preview" tabIndex={0} role="region" aria-labelledby={`${id}-prev`}>
            {mailText(message, replyTo, details)}
          </pre>
          {failure ? (
            <>
              <p role="alert" className="ae-report__err">
                {failure}{" "}
                <button type="button" className="ae-link" onClick={() => mail.run(() => openHelpLink("support"), t("states.linkFailed"))}>
                  {t("report.mailInstead")}
                </button>
              </p>
              {mail.error}
            </>
          ) : null}
          <div className="ae-dialog__actions">
            <Button variant="secondary" size="sm" disabled={sending} onClick={() => ref.current?.close()}>
              {t("states.cancel")}
            </Button>
            <Button type="submit" size="sm" disabled={sending}>
              {t(sending ? "report.sending" : "report.send")}
            </Button>
          </div>
        </form>
      )}
    </dialog>
  );
}
