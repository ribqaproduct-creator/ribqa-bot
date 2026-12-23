import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "@/app/router/router";
import { AccountAction } from "@/components/Membership/SignInLine/SignInLine";
import { Button, type ButtonVariant } from "@/components/ui/Button/Button";
import { StatusChip, type StatusKind } from "@/components/ui/StatusChip/StatusChip";
import { setControlMessage, useControlMessages, type ControlLink, type ControlMessage } from "@/lib/botControl";
import { dismissDelete, undoDelete, usePendingDeletes } from "@/lib/softDelete";
import "./BotControls.css";

/** One button of a bot's control group. */
export interface ControlButton {
  id: "start" | "pause" | "stopClose" | "delete";
  label: string;
  /** What the click does, in one sentence (tooltip and accessible description). */
  tip: string;
  variant: ButtonVariant;
  onClick: () => void;
  disabled?: boolean;
}

/** The actions that end something (close a position at market, delete the bot). */
export const DESTRUCTIVE: ReadonlySet<ControlButton["id"]> = new Set(["stopClose", "delete"]);

/**
 * The same controls, in the same order, for every bot type and page:
 * [state in words] [Start / Resume | Pause new entries] [Stop and close
 * position | Delete]. Every click is one click: no dialog, except the typed
 * LIVE that arms a Live bot for the session.
 *
 * Misclick guard (owner, 13 Dec 2026): the buttons sit side by side on one
 * line that never wraps, so the destructive action is never under or over
 * the primary; it is always last, 12px or more away, outlined red, and every
 * target is at least 32px tall (BotControls.css).
 */
export function BotControlGroup({
  state,
  buttons,
  size,
  showState = true,
}: {
  state: { kind: StatusKind; label: string };
  buttons: ControlButton[];
  size: "xs" | "sm";
  showState?: boolean;
}) {
  // Destructive last, whatever order a caller built.
  const ordered = [...buttons.filter((b) => !DESTRUCTIVE.has(b.id)), ...buttons.filter((b) => DESTRUCTIVE.has(b.id))];
  return (
    <span className="ae-botctl" data-size={size}>
      {showState ? <StatusChip status={state.kind} label={state.label} /> : null}
      <span className="ae-botctl__btns">
        {ordered.map((b) => (
          <Button
            key={b.id}
            size={size}
            variant={b.variant}
            disabled={b.disabled}
            title={b.tip}
            data-control={b.id}
            data-destructive={DESTRUCTIVE.has(b.id) || undefined}
            onClick={b.onClick}
          >
            {b.label}
          </Button>
        ))}
      </span>
    </span>
  );
}

/** Where a refusal is fixed: a page, or the sign-in in place. */
function FixLink({ link }: { link: ControlLink }) {
  if (link.account) return <AccountAction />;
  return (
    <Link to={link.to} className="ae-link">
      {link.label}
    </Link>
  );
}

/** A message's body: the sentence, its fix link, and the checks it lists. */
export function ControlMessageBody({ m }: { m: ControlMessage }) {
  // Undo runs once: off while its own calls are in flight.
  const [undoing, setUndoing] = useState(false);
  const undo = async () => {
    if (!m.undo || undoing) return;
    setUndoing(true);
    try {
      await m.undo.run();
    } finally {
      setUndoing(false);
    }
  };
  return (
    <>
      <span>{m.text}</span>
      {m.link ? (
        <>
          {" · "}
          <FixLink link={m.link} />
        </>
      ) : null}
      {m.undo ? (
        <>
          {" "}
          <Button size="xs" variant="secondary" data-control="undo" disabled={undoing} aria-busy={undoing || undefined} onClick={() => void undo()}>
            {m.undo.label}
          </Button>
        </>
      ) : null}
      {m.items && m.items.length > 0 ? (
        <ul className="ae-botctl__items">
          {m.items.map((i) => (
            <li key={i.text} data-ok={i.ok === undefined ? undefined : String(i.ok)}>
              {i.ok !== undefined ? <span aria-hidden="true">{i.ok ? "✓ " : "✗ "}</span> : null}
              {i.text}
              {!i.ok && i.link ? (
                <>
                  {" · "}
                  <FixLink link={i.link} />
                </>
              ) : null}
            </li>
          ))}
        </ul>
      ) : null}
    </>
  );
}

/**
 * The line next to a bot's controls: what the last click did, or why it
 * did not. The live region is always in the page (empty until a message),
 * so a screen reader announces each new line; it stays until the next
 * action or its ×.
 */
export function ControlMessageLine({ botId }: { botId: string }) {
  const { t } = useTranslation();
  const m = useControlMessages().get(botId) ?? null;
  return (
    <div className="ae-botctl__msg" role="status" aria-live="polite" data-tone={m?.tone} data-testid={`control-msg-${botId}`}>
      {m ? (
        <>
          <ControlMessageBody m={m} />
          <button type="button" className="ae-botctl__dismiss" aria-label={t("botControl.dismiss")} onClick={() => setControlMessage(botId, null)}>
            ×
          </button>
        </>
      ) : null}
    </div>
  );
}

/** A table row's note: the bot's last message, or null. */
export function useControlNote(): (botId: string) => { node: ReactNode; danger: boolean } | null {
  const all = useControlMessages();
  return (botId) => {
    const m = all.get(botId);
    return m ? { node: <ControlMessageBody m={m} />, danger: m.tone === "error" } : null;
  };
}

/**
 * The Undo line of a one-click Delete, app-wide (AppShell): the bot is
 * gone from the lists at once and its delete is sent when the countdown
 * ends. A delete Rust refused comes back here with its reason.
 */
export function UndoDeleteBar() {
  const { t } = useTranslation();
  const pending = usePendingDeletes();
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (pending.length === 0) return;
    const timer = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, [pending.length]);
  return (
    <div className="ae-undobar" role="status" aria-live="polite">
      {pending.map((p) =>
        p.failed ? (
          <p key={p.id} className="ae-undobar__line" data-tone="error">
            <span>{t("botControl.deleteFailed", { name: p.name, reason: p.failed })}</span>
            <Button size="xs" variant="ghost" onClick={() => dismissDelete(p.id)}>
              {t("botControl.dismiss")}
            </Button>
          </p>
        ) : p.inFlight ? (
          <p key={p.id} className="ae-undobar__line" data-state="sending">
            <span>{t("botControl.deleting", { name: p.name })}</span>
          </p>
        ) : (
          <p key={p.id} className="ae-undobar__line">
            <span>{t("botControl.deleted", { name: p.name, s: Math.max(0, Math.ceil((p.at - now) / 1000)) })}</span>
            <Button size="xs" variant="secondary" onClick={() => void undoDelete(p.id)}>
              {t("botControl.undo")}
            </Button>
          </p>
        ),
      )}
    </div>
  );
}
