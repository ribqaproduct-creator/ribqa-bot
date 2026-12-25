import { useState, type FormEvent } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/Button/Button";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";
import { TextField } from "@/components/ui/TextField/TextField";
import { localeForLanguage } from "@/i18n";
import { exchangeName } from "@/lib/ipc/exchange/exchange";
import { useExchangeCatalog } from "@/lib/ipc/exchange/useExchangeCatalog";
import { collapseTransition, SPRING } from "@/lib/motion";
import { discardPendingKeyPair, type AddCredentialInput, CredentialMeta, KeyType } from "@/lib/ipc/vault/vault";
import { ControlMessageLine } from "@/components/BotControls/BotControls";
import { setControlMessage } from "@/lib/botControl";
import { errorMessage } from "@/lib/ipc/bridge";
import { softDelete, useHiddenIds } from "@/lib/softDelete";
import { ED25519_EXCHANGES, Ed25519Setup, KeyTypeSwitch } from "../Ed25519Setup/Ed25519Setup";
import { OkxRegionField, okxRegionAccepted } from "../OkxRegion/OkxRegion";
import "./KeyList.css";

/**
 * The key's age and IP warnings (vault::key_safety), as sentences. Empty when
 * there is nothing to say or the facts are unknown.
 */
export function keySafetyNotes(c: CredentialMeta, t: (key: string, opts?: Record<string, unknown>) => string): { id: string; text: string; guide?: string }[] {
  const s = c.safety;
  if (!s) return [];
  const out: { id: string; text: string; guide?: string }[] = [];
  if (s.noIpRestriction) {
    const guide = c.exchangeId === "binance" ? "vault.ipGuideBinance" : c.exchangeId === "okx" ? "vault.ipGuideOkx" : "vault.ipGuide";
    out.push({ id: "ip", text: t("vault.ipOpen"), guide: t(guide) });
  }
  if (s.rotate) {
    out.push({ id: "age", text: t(s.ageFrom === "exchange" ? "vault.rotateExchange" : "vault.rotateVault", { days: s.ageDays }) });
  }
  return out;
}

/** Longest label the vault accepts (`vault::MAX_LABEL_CHARS`). */
export const MAX_LABEL_CHARS = 40;

interface KeyListProps {
  credentials: CredentialMeta[];
  busy: boolean;
  /** Last vault error, shown under the row being edited. */
  error?: string | null;
  onRemove: (exchangeId: string, label: string) => Promise<void> | void;
  /**
   * Bots with real money in play (Rust refuses key changes then:
   * vaultBusyLive). Remove names them with links instead of trying.
   */
  liveBlockers?: { name: string; path: string }[];
  onRenew?: (input: AddCredentialInput) => Promise<void>;
  onRename?: (exchangeId: string, label: string, newLabel: string) => Promise<void>;
  /** Reads the key's permissions, IP restriction and age again (Binance). */
  onRecheck?: (exchangeId: string, label: string) => Promise<void>;
  /** Opens Show key for this credential (the vault password is asked there). */
  onShowKey?: (cred: CredentialMeta) => void;
}

type Edit = { key: string; mode: "renew" | "rename" } | null;

/** Stored credentials: metadata only; secrets never leave the Rust core. */
export function KeyList({ credentials: all, busy, error, onRemove, liveBlockers = [], onRenew, onRename, onRecheck, onShowKey }: KeyListProps) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { exchanges } = useExchangeCatalog(t("common.exchangeListFailed"));
  const [edit, setEdit] = useState<Edit>(null);
  const [rechecked, setRechecked] = useState<{ key: string; failed: boolean } | null>(null);
  const hidden = useHiddenIds();
  // A key inside its undo window is gone from the list (it is removed after).
  const credentials = all.filter((c) => !hidden.has(removeId(c)));

  /**
   * Remove is one click (Mac review 0.4.0 #4): with real money in play it
   * says why not and links the bots; otherwise the key leaves the list at
   * once and is removed from the vault after the undo window.
   */
  const remove = (c: CredentialMeta) => {
    const id = removeId(c);
    if (liveBlockers.length > 0) {
      setControlMessage(id, {
        tone: "error",
        text: t("vault.removeBlockedLive"),
        items: liveBlockers.map((b) => ({ text: b.name, link: { to: b.path, label: t("vault.openBot") } })),
      });
      return;
    }
    setControlMessage(id, null);
    softDelete({
      id,
      name: `${exchangeName(c.exchangeId, exchanges)} ${c.label}`,
      commit: async () => {
        try {
          await onRemove(c.exchangeId, c.label);
          return null;
        } catch (e) {
          return errorMessage(e, t("vault.error"));
        }
      },
    });
  };

  if (credentials.length === 0) {
    return <EmptyState title={t("vault.noKeys")} detail={t("accounts.noKeys")} />;
  }
  // A vault from before the one-key rule can hold two keys for an exchange;
  // only the one in use signs, so both rows say which is which.
  const inUseLabel = (exchangeId: string) => credentials.find((k) => k.exchangeId === exchangeId && k.inUse)?.label;
  const shared = (exchangeId: string) => credentials.filter((k) => k.exchangeId === exchangeId).length > 1;

  return (
    <ul className="ae-keylist">
      <AnimatePresence initial={false}>
        {credentials.map((c) => {
          const key = `${c.exchangeId}:${c.label}`;
          const editing = edit?.key === key ? edit.mode : null;
          const toggle = (mode: "renew" | "rename") => setEdit(editing === mode ? null : { key, mode });
          return (
            <motion.li
              key={key}
              className="ae-keylist__row"
              layout
              initial={{ opacity: 0, y: -6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.97 }}
              transition={SPRING.snappy}
            >
              <div className="ae-keylist__main">
                <div className="ae-keylist__info">
                  <div className="ae-keylist__head">
                    <span className="ae-keylist__exchange">{exchangeName(c.exchangeId, exchanges)}</span>
                    <span className="ae-keylist__label">{c.label}</span>
                    {c.apiKeyHint ? (
                      <span className="ae-keylist__hint mono" title={t("vault.keyHint")} data-testid="key-hint">
                        {c.apiKeyHint}
                      </span>
                    ) : null}
                  </div>
                  <div className="ae-keylist__meta">
                    <span className="ae-keylist__perm" data-perm={c.permission}>
                      {t(`vault.perm.${c.permission}`)}
                    </span>
                    {c.keyType === "ed25519" ? <span className="ae-keylist__type">Ed25519</span> : null}
                    <span className="ae-keylist__date">
                      {c.updatedAt
                        ? t("vault.renewedOn", { date: new Date(c.updatedAt).toLocaleDateString(locale) })
                        : t("vault.addedOn", { date: new Date(c.addedAt).toLocaleDateString(locale) })}
                    </span>
                  </div>
                  {c.permission === "withdrawEnabled" ? (
                    <span className="ae-keylist__warn">{t("vault.withdrawStored")}</span>
                  ) : null}
                  {keySafetyNotes(c, t).map((n) => (
                    <span key={n.id} className="ae-keylist__safety" data-testid={`key-safety-${n.id}`}>
                      <span className="ae-keylist__warn">{n.text}</span>
                      {n.guide ? <span className="ae-subtle">{n.guide}</span> : null}
                    </span>
                  ))}
                  {rechecked?.key === key && !rechecked.failed ? (
                    <span className="ae-subtle" role="status">
                      {t("vault.recheckDone")}
                    </span>
                  ) : null}
                  {rechecked?.key === key && rechecked.failed && error ? (
                    <span className="ae-error" role="alert">
                      {error}
                    </span>
                  ) : null}
                  {shared(c.exchangeId) ? (
                    c.inUse ? (
                      <span className="ae-keylist__use" data-testid="key-in-use">
                        {t("vault.keyInUse")}
                      </span>
                    ) : (
                      <span className="ae-keylist__warn" data-testid="key-not-used">
                        {t("vault.keyNotUsed", { label: inUseLabel(c.exchangeId) ?? "" })}
                      </span>
                    )
                  ) : null}
                </div>
                <div className="ae-keylist__actions">
                  {onRecheck && c.exchangeId === "binance" && (c.inUse ?? true) ? (
                    <Button
                      variant="secondary"
                      size="xs"
                      disabled={busy}
                      onClick={() => {
                        setRechecked(null);
                        onRecheck(c.exchangeId, c.label).then(
                          () => setRechecked({ key, failed: false }),
                          () => setRechecked({ key, failed: true }),
                        );
                      }}
                    >
                      {t("vault.recheck")}
                    </Button>
                  ) : null}
                  {onShowKey ? (
                    <Button variant="secondary" size="xs" disabled={busy} aria-haspopup="dialog" onClick={() => onShowKey(c)}>
                      {t("vault.reveal.action")}
                    </Button>
                  ) : null}
                  {onRenew ? (
                    <Button variant="secondary" size="xs" disabled={busy} aria-expanded={editing === "renew"} onClick={() => toggle("renew")}>
                      {t("vault.renew")}
                    </Button>
                  ) : null}
                  {onRename ? (
                    <Button variant="secondary" size="xs" disabled={busy} aria-expanded={editing === "rename"} onClick={() => toggle("rename")}>
                      {t("vault.rename")}
                    </Button>
                  ) : null}
                  <Button variant="secondary" size="xs" disabled={busy} data-control="remove-key" title={t("vault.removeTip")} onClick={() => remove(c)}>
                    {t("vault.remove")}
                  </Button>
                </div>
              </div>
              <ControlMessageLine botId={removeId(c)} />
              <AnimatePresence initial={false}>
                {editing ? (
                  <motion.div
                    key={editing}
                    className="ae-keylist__edit"
                    initial={{ height: 0, opacity: 0 }}
                    animate={{ height: "auto", opacity: 1 }}
                    exit={{ height: 0, opacity: 0 }}
                    transition={collapseTransition()}
                  >
                    {editing === "renew" && onRenew ? (
                      <RenewForm cred={c} busy={busy} error={error} onCancel={() => setEdit(null)} onRenew={onRenew} onDone={() => setEdit(null)} />
                    ) : null}
                    {editing === "rename" && onRename ? (
                      <RenameForm cred={c} busy={busy} error={error} onCancel={() => setEdit(null)} onRename={onRename} onDone={() => setEdit(null)} />
                    ) : null}
                  </motion.div>
                ) : null}
              </AnimatePresence>
            </motion.li>
          );
        })}
      </AnimatePresence>
    </ul>
  );
}

interface EditProps {
  cred: CredentialMeta;
  busy: boolean;
  error?: string | null;
  onCancel: () => void;
  onDone: () => void;
}

/**
 * New key and secret under the same label. Nothing of the old key is shown
 * here (Show key does that, behind the vault password). The old key stays
 * until Rust accepts and seals the new one.
 */
function RenewForm({ cred, busy, error, onCancel, onDone, onRenew }: EditProps & { onRenew: (input: AddCredentialInput) => Promise<void> }) {
  const { t } = useTranslation();
  const [apiKey, setApiKey] = useState("");
  const [apiSecret, setApiSecret] = useState("");
  const [passphrase, setPassphrase] = useState("");
  // OKX: the stored site, asked again for a key stored before regions existed.
  const okx = cred.exchangeId === "okx";
  const [region, setRegion] = useState(cred.region ?? "");
  const [tried, setTried] = useState(false);
  const edCapable = ED25519_EXCHANGES.has(cred.exchangeId);
  const [keyType, setKeyType] = useState<KeyType>(edCapable && cred.keyType === "ed25519" ? "ed25519" : "hmac");
  const [edReady, setEdReady] = useState(false);
  const ed25519 = edCapable && keyType === "ed25519";
  const can =
    apiKey.trim() !== "" &&
    (ed25519 ? edReady : apiSecret.trim() !== "") &&
    (ed25519 || !cred.hasPassphrase || passphrase !== "") &&
    (!okx || okxRegionAccepted(region)) &&
    !busy;

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!can) return;
    setTried(true);
    try {
      await onRenew({
        exchangeId: cred.exchangeId,
        label: cred.label,
        apiKey: apiKey.trim(),
        apiSecret: ed25519 ? "" : apiSecret.trim(),
        passphrase: ed25519 ? undefined : passphrase || undefined,
        permission: "tradeOnly",
        keyType: ed25519 ? "ed25519" : "hmac",
        ...(okx ? { region } : {}),
      });
      onDone();
    } catch {
      /* error shown below */
    }
  }

  return (
    <form className="ae-keylist__form" onSubmit={submit}>
      <p className="ae-subtle">{ed25519 ? t("vault.renewHintEd25519") : t("vault.renewHint")}</p>
      {edCapable ? <KeyTypeSwitch value={keyType} onChange={setKeyType} disabled={busy} /> : null}
      {ed25519 ? <Ed25519Setup busy={busy} onReady={setEdReady} /> : null}
      {okx ? <OkxRegionField value={region} onChange={setRegion} disabled={busy} /> : null}
      <TextField label={`${t("vault.apiKey")} *`} autoComplete="off" spellCheck={false} value={apiKey} onChange={(e) => setApiKey(e.target.value)} disabled={busy || (ed25519 && !edReady)} />
      {ed25519 ? null : (
        <TextField label={`${t("vault.apiSecret")} *`} type="password" autoComplete="off" value={apiSecret} onChange={(e) => setApiSecret(e.target.value)} disabled={busy} />
      )}
      {cred.hasPassphrase && !ed25519 ? (
        <TextField label={`${t("vault.passphrase")} *`} type="password" autoComplete="off" value={passphrase} onChange={(e) => setPassphrase(e.target.value)} disabled={busy} />
      ) : null}
      {tried && error ? <p className="ae-error" role="alert">{error}</p> : null}
      <div className="ae-keylist__formactions">
        <Button
          variant="ghost"
          size="sm"
          onClick={() => {
            if (edReady) discardPendingKeyPair();
            onCancel();
          }}
          disabled={busy}
        >
          {t("states.cancel")}
        </Button>
        <Button type="submit" size="sm" disabled={!can}>
          {busy ? t("vault.renewing") : t("vault.renewSubmit")}
        </Button>
      </div>
    </form>
  );
}

function RenameForm({ cred, busy, error, onCancel, onDone, onRename }: EditProps & { onRename: (exchangeId: string, label: string, newLabel: string) => Promise<void> }) {
  const { t } = useTranslation();
  const [label, setLabel] = useState(cred.label);
  const [tried, setTried] = useState(false);
  const next = label.trim();
  const can = next !== "" && next !== cred.label && !busy;

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!can) return;
    setTried(true);
    try {
      await onRename(cred.exchangeId, cred.label, next);
      onDone();
    } catch {
      /* error shown below */
    }
  }

  return (
    <form className="ae-keylist__form" onSubmit={submit}>
      <TextField label={t("vault.label")} maxLength={MAX_LABEL_CHARS} value={label} onChange={(e) => setLabel(e.target.value)} disabled={busy} autoFocus />
      {tried && error ? <p className="ae-error" role="alert">{error}</p> : null}
      <div className="ae-keylist__formactions">
        <Button variant="ghost" size="sm" onClick={onCancel} disabled={busy}>
          {t("states.cancel")}
        </Button>
        <Button type="submit" size="sm" disabled={!can}>
          {t("vault.renameSubmit")}
        </Button>
      </div>
    </form>
  );
}

/** The undo and message id of a key's Remove. */
export function removeId(c: Pick<CredentialMeta, "exchangeId" | "label">): string {
  return `key:${c.exchangeId}:${c.label}`;
}
