import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { osContext } from "@/lib/platform";
import type { TFunction } from "i18next";
import { commitPendingDeletes } from "@/lib/softDelete";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog/ConfirmDialog";
import {
  appHideToTray,
  appPromptShown,
  appQuit,
  appTrayLabels,
  onCloseToTray,
  onQuitRequested,
  type RunningBot,
  type QuitSummary,
} from "@/lib/ipc/app/tray";

/** A bot's line in the quit warning: its name, else its kind. */
export function botLabel(bot: RunningBot, t: TFunction): string {
  if (bot.name) return bot.name;
  if (bot.kind === "dca" || bot.kind === "grid") return t(`botsList.type.${bot.kind}`);
  return t(`bots.kind.${bot.kind}`, { defaultValue: bot.kind });
}

/** The running bots split by mode, for the warning (pure). */
export function splitByMode(bots: RunningBot[]): { paper: RunningBot[]; live: RunningBot[] } {
  return { paper: bots.filter((b) => !b.live), live: bots.filter((b) => b.live) };
}

/**
 * The two questions Rust asks on the way out (src-tauri/src/app/tray.rs):
 * the one-time "the window hides to the tray" notice on the first X, and the
 * warning before a quit with bots running. Mounted once, above the gates, so
 * it also answers while the vault is locked.
 */
export function QuitGuard() {
  const { t, i18n } = useTranslation();
  const [notice, setNotice] = useState(false);
  const [quit, setQuit] = useState<QuitSummary | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let alive = true;
    const close = onCloseToTray(() => {
      if (!alive) return;
      setNotice(true);
      void appPromptShown("close").catch(() => undefined);
    });
    const ask = onQuitRequested((s) => {
      if (!alive) return;
      setNotice(false);
      setQuit(s);
      void appPromptShown("quit").catch(() => undefined);
    });
    return () => {
      alive = false;
      void close.then((u) => u());
      void ask.then((u) => u());
    };
  }, []);

  // The tray menu follows the UI language.
  useEffect(() => {
    void appTrayLabels(t("tray.open"), t("tray.quit")).catch(() => undefined);
  }, [t, i18n.resolvedLanguage]);

  const quitNow = () => {
    setBusy(true);
    // Deletes and key removals still inside their Undo window are sent
    // first: the user removed them, so they must not return on next launch.
    void commitPendingDeletes()
      .catch(() => undefined)
      .then(() => appQuit())
      .finally(() => setBusy(false));
  };

  const { paper, live } = splitByMode(quit?.bots ?? []);

  return (
    <>
      <ConfirmDialog
        open={notice}
        title={t("tray.notice.title", { context: osContext() })}
        body={<p>{t("tray.notice.body", { context: osContext() })}</p>}
        confirmLabel={t("tray.notice.hide")}
        alternative={{
          label: t("tray.quit"),
          onSelect: () => {
            setNotice(false);
            quitNow();
          },
        }}
        onConfirm={() => {
          setNotice(false);
          void appHideToTray();
        }}
        onCancel={() => setNotice(false)}
      />
      <ConfirmDialog
        open={quit !== null}
        title={t("tray.confirm.title")}
        danger
        busy={busy}
        body={
          <>
            {paper.length > 0 ? (
              <>
                <p>{t("tray.confirm.paper")}</p>
                <ul className="ae-dialog__list">
                  {paper.map((b, i) => (
                    <li key={`p${i}`}>{botLabel(b, t)}</li>
                  ))}
                </ul>
              </>
            ) : null}
            {live.length > 0 ? (
              <>
                <p>{t("tray.confirm.live")}</p>
                <ul className="ae-dialog__list">
                  {live.map((b, i) => (
                    <li key={`l${i}`}>{botLabel(b, t)}</li>
                  ))}
                </ul>
                <p>{t("tray.confirm.liveStops")}</p>
              </>
            ) : null}
          </>
        }
        confirmLabel={t("tray.quit")}
        // The safe choice has the focus: Enter keeps the bots running.
        focusCancel
        cancelLabel={t("tray.confirm.keepRunning")}
        onConfirm={quitNow}
        onCancel={() => setQuit(null)}
      />
    </>
  );
}
