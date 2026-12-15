import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { Panel } from "@/components/ui/Panel/Panel";
import { localeForLanguage } from "@/i18n";
import { formatTableTime } from "@/lib/format";
import { exchangeName } from "@/lib/ipc/exchange/exchange";
import { vaultActivity, type VaultEvent } from "@/lib/ipc/vault/vault";

/** Rows shown; the log itself keeps 200. */
const SHOWN = 20;

/**
 * The vault's own activity log, newest first: when a key was added,
 * replaced, renamed, re-checked, shown or removed, and password changes.
 * Kept on this device only; it holds exchange and label names, never key
 * material. Re-read whenever the key list changes.
 */
export function VaultActivityPanel() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { vault, catalog } = useDeskContext();
  const [events, setEvents] = useState<VaultEvent[] | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let alive = true;
    vaultActivity()
      .then((e) => alive && (setEvents(e), setFailed(false)))
      .catch(() => alive && setFailed(true));
    return () => {
      alive = false;
    };
  }, [vault.credentials]);

  const who = (e: VaultEvent) =>
    e.exchange ? `${exchangeName(e.exchange, catalog.exchanges)}${e.label ? ` · ${e.label}` : ""}${e.from ? ` (${t("vault.activity.was", { label: e.from })})` : ""}` : "";

  return (
    <Panel title={t("vault.activity.title")}>
      <p className="ae-subtle">{t("vault.activity.desc")}</p>
      {failed ? (
        <p className="ae-error">{t("vault.activity.failed")}</p>
      ) : events === null ? null : events.length === 0 ? (
        <p className="ae-subtle">{t("vault.activity.empty")}</p>
      ) : (
        <ul className="ae-list ae-vaultlog">
          {events.slice(0, SHOWN).map((e, i) => (
            <li key={`${e.at}-${i}`} className="ae-vaultlog__row">
              <span className="tabular ae-subtle">{formatTableTime(e.at, locale)}</span>
              <span data-tone={e.action === "revealRefused" || e.action === "reset" ? "warn" : undefined}>{t(`vault.activity.action.${e.action}`)}</span>
              <span className="ae-subtle">{who(e)}</span>
            </li>
          ))}
        </ul>
      )}
    </Panel>
  );
}
