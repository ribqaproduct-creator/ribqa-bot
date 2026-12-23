import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { appRunningCounts, type RunningCounts } from "@/lib/ipc/app/tray";
import { IDLE_MINUTE_CHOICES, idleDurationKey, type VaultStatus } from "@/lib/ipc/vault/vault";
import { VaultLock } from "./VaultLock";

/** A bot can stop while the screen is locked. */
const REFRESH_MS = 10_000;

interface UnlockScreenProps {
  status: VaultStatus;
  busy: boolean;
  error: string | null;
  onUnlock: (password: string) => Promise<void>;
  onReset: () => Promise<void>;
  onSetIdle: (minutes: number) => Promise<void>;
}

/**
 * The unlock gate of an existing vault. It takes the whole window, so it says
 * why it is there and that the bots go on: without that an auto-lock reads as
 * "the app closed" (owner testnet, 22 Dec 2026). After an auto-lock it also
 * offers the time itself; the choice is saved only once the password opened
 * the vault.
 */
export function UnlockScreen({ status, busy, error, onUnlock, onReset, onSetIdle }: UnlockScreenProps) {
  const { t } = useTranslation();
  const [bots, setBots] = useState<RunningCounts | null>(null);
  const [idleChoice, setIdleChoice] = useState(status.idleTimeoutMinutes);
  const idleId = useId();

  useEffect(() => {
    let alive = true;
    const read = () =>
      appRunningCounts()
        .then((c) => alive && setBots(c))
        // Not known any more: say nothing rather than an old count.
        .catch(() => alive && setBots(null));
    void read();
    const timer = window.setInterval(() => void read(), REFRESH_MS);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, []);

  const duration = (minutes: number) => {
    const d = idleDurationKey(minutes);
    return t(d.key, { count: d.count });
  };
  const lockedIdle = status.lockReason === "idle";
  // A time set in the environment may be none of the choices: shown as it is.
  const choices: number[] = IDLE_MINUTE_CHOICES.some((m) => m === status.idleTimeoutMinutes)
    ? [...IDLE_MINUTE_CHOICES]
    : [status.idleTimeoutMinutes, ...IDLE_MINUTE_CHOICES];

  const unlock = async (password: string) => {
    await onUnlock(password);
    if (lockedIdle && idleChoice !== status.idleTimeoutMinutes) await onSetIdle(idleChoice);
  };
  const lines = [
    lockedIdle ? t("vault.lockedIdle", { duration: duration(status.idleTimeoutMinutes) }) : null,
    status.lockReason === "wrongPassword" ? t("vault.lockedWrongPassword") : null,
    bots && bots.paper > 0 ? t("vault.lockedPaper", { count: bots.paper }) : null,
    bots && bots.live > 0 ? t("vault.lockedLive", { count: bots.live }) : null,
  ].filter((line): line is string => line !== null);

  return (
    <VaultLock
      mode="unlock"
      busy={busy}
      error={error}
      onSubmit={unlock}
      onReset={onReset}
      notice={lines.length > 0 ? lines.map((line) => <p key={line}>{line}</p>) : undefined}
      extra={
        lockedIdle ? (
          <div className="ae-field">
            <label className="ae-field__label" htmlFor={idleId}>
              {t("accounts.autoLock")}
            </label>
            <select id={idleId} className="ae-field__input" value={idleChoice} disabled={busy} onChange={(e) => setIdleChoice(Number(e.target.value))}>
              {choices.map((m) => (
                <option key={m} value={m}>
                  {duration(m)}
                </option>
              ))}
            </select>
          </div>
        ) : undefined
      }
    />
  );
}
