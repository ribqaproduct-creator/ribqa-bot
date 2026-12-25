import { useId, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/Button/Button";
import { Panel } from "@/components/ui/Panel/Panel";
import { TextField } from "@/components/ui/TextField/TextField";
import { exchangeName as catalogName, type ExchangeInfo } from "@/lib/ipc/exchange/exchange";
import { useExchangeCatalog } from "@/lib/ipc/exchange/useExchangeCatalog";
import { discardPendingKeyPair, type AddCredentialInput, CredentialPermission, KeyType } from "@/lib/ipc/vault/vault";
import { venueNotDryRun } from "@/lib/venues";
import { ED25519_EXCHANGES, Ed25519Setup, KeyTypeSwitch } from "../Ed25519Setup/Ed25519Setup";
import { MAX_LABEL_CHARS } from "../KeyList/KeyList";
import { OkxRegionField, okxRegionAccepted } from "../OkxRegion/OkxRegion";
import "./AddKeyForm.css";

interface AddKeyFormProps {
  onAdd: (input: AddCredentialInput) => Promise<void>;
  busy: boolean;
  error: string | null;
  /** Folds the form away; absent while the vault is empty (the form is the only content). */
  onCancel?: () => void;
}

/**
 * The exchanges a key can be added for: the order venues, whose key
 * permissions the vault verifies as trade-only. Price-data / paper venues
 * take no key.
 */
const keyVenues = (list: ExchangeInfo[] | null) => (list ?? []).filter((x) => Boolean(x.venue?.orders));

const EMPTY = {
  exchangeId: "binance",
  label: "",
  apiKey: "",
  apiSecret: "",
  passphrase: "",
  /** OKX only: the site the key was made on; empty until picked. */
  region: "",
  // Withdraw-enabled keys are refused by the vault, so there is nothing to
  // declare: every key is trade-only.
  permission: "tradeOnly" as CredentialPermission,
};

/** Add one exchange credential to the unlocked vault. Secrets are write-only. */
export function AddKeyForm({ onAdd, busy, error, onCancel }: AddKeyFormProps) {
  const { t } = useTranslation();
  const [form, setForm] = useState(EMPTY);
  const [keyType, setKeyType] = useState<KeyType>("hmac");
  const [edReady, setEdReady] = useState(false);
  const catalog = useExchangeCatalog(t("common.exchangeListFailed"));
  const agentHintId = useId();
  const keyHelpId = useId();

  const set = <K extends keyof typeof EMPTY>(key: K, value: (typeof EMPTY)[K]) =>
    setForm((f) => ({ ...f, [key]: value }));

  // Only the credential itself is required. The label is a convenience name;
  // if left blank it defaults to the exchange's display name so a missing label
  // never blocks adding a key (it only needs to disambiguate multiple keys).
  // The catalog must have loaded: the exchange picker IS the catalog.
  const orders = catalog.exchanges?.find((x) => x.id === form.exchangeId)?.venue?.orders;
  const needsPassphrase = orders?.keyFields === "keySecretPassphrase";
  // Hyperliquid: the account's wallet address and an approved API wallet's
  // private key; no passphrase.
  const wallet = orders?.keyFields === "walletAgentKey";
  const ed25519 = keyType === "ed25519" && ED25519_EXCHANGES.has(form.exchangeId);
  const secretOk = ed25519 ? edReady : Boolean(form.apiSecret.trim());
  const okx = form.exchangeId === "okx";
  /** The venue's own names for the permissions to tick, where we have them (`vault.keyPermissions.*`). */
  const permissionsHelp = t(`vault.keyPermissions.${form.exchangeId}`, { defaultValue: "" });
  /** When the venue retires a key on its own (`vault.keyExpiry.*`), where its docs say so. */
  const expiryHelp = t(`vault.keyExpiry.${form.exchangeId}`, { defaultValue: "" });
  // A passphrase is the user's own string: sent exactly as typed (a space
  // trimmed away would fail the key on OKX).
  const canSubmit =
    form.apiKey.trim() &&
    secretOk &&
    (ed25519 || !needsPassphrase || form.passphrase !== "") &&
    (!okx || okxRegionAccepted(form.region)) &&
    !busy &&
    catalog.exchanges !== null;

  const exchangeName = catalogName(form.exchangeId, catalog.exchanges);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!canSubmit) return;
    try {
      await onAdd({
        exchangeId: form.exchangeId,
        label: form.label.trim() || exchangeName,
        apiKey: form.apiKey.trim(),
        apiSecret: ed25519 ? "" : form.apiSecret.trim(),
        passphrase: ed25519 || !needsPassphrase ? undefined : form.passphrase,
        permission: form.permission,
        keyType: ed25519 ? "ed25519" : "hmac",
        ...(okx ? { region: form.region } : {}),
      });
      setForm(EMPTY);
      setKeyType("hmac");
      setEdReady(false);
    } catch {
      /* error surfaced via prop */
    }
  }

  return (
    <Panel
      title={t("vault.addKeyTitle")}
      aside={
        onCancel ? (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              if (edReady) discardPendingKeyPair();
              onCancel();
            }}
            disabled={busy}
          >
            {t("vault.closeAddKey")}
          </Button>
        ) : null
      }
    >
      <form className="ae-addkey" onSubmit={handleSubmit}>
        <div className="ae-addkey__row">
          <label className="ae-field">
            <span className="ae-field__label">{t("vault.exchange")}</span>
            <select
              className="ae-field__input"
              value={form.exchangeId}
              onChange={(e) => set("exchangeId", e.target.value)}
              disabled={busy || catalog.exchanges === null}
            >
              {keyVenues(catalog.exchanges).map((x) => (
                <option key={x.id} value={x.id}>
                  {x.name}
                </option>
              ))}
            </select>
          </label>
          <TextField
            label={t("vault.label")}
            placeholder={t("vault.labelPlaceholder")}
            maxLength={MAX_LABEL_CHARS}
            value={form.label}
            onChange={(e) => set("label", e.target.value)}
            disabled={busy}
          />
        </div>

        {okx ? <OkxRegionField value={form.region} onChange={(r) => set("region", r)} disabled={busy} /> : null}

        {ED25519_EXCHANGES.has(form.exchangeId) ? <KeyTypeSwitch value={keyType} onChange={setKeyType} disabled={busy} /> : null}
        {ed25519 ? <Ed25519Setup busy={busy} onReady={setEdReady} /> : null}

        <TextField
          label={`${t(wallet ? "vault.walletAddress" : "vault.apiKey")} *`}
          autoComplete="off"
          spellCheck={false}
          value={form.apiKey}
          onChange={(e) => set("apiKey", e.target.value)}
          disabled={busy || (ed25519 && !edReady)}
          aria-describedby={keyHelpId}
        />
        {ed25519 ? null : (
          <>
            <TextField
              label={`${t(wallet ? "vault.agentKey" : "vault.apiSecret")} *`}
              type="password"
              autoComplete="off"
              value={form.apiSecret}
              onChange={(e) => set("apiSecret", e.target.value)}
              disabled={busy}
              aria-describedby={wallet ? agentHintId : undefined}
            />
            {wallet ? (
              <p id={agentHintId} className="ae-subtle">
                {t("vault.agentKeyHint")}
              </p>
            ) : needsPassphrase ? (
              // OKX, Bitget: the key's passphrase. Key-and-secret venues
              // (Binance, Bybit, Gate, …) show no passphrase field.
              <TextField
                label={`${t("vault.passphrase")} *`}
                type="password"
                autoComplete="off"
                value={form.passphrase}
                onChange={(e) => set("passphrase", e.target.value)}
                disabled={busy}
              />
            ) : null}
          </>
        )}

        <div id={keyHelpId} className="ae-addkey__help">
          <p className="ae-subtle">{t("vault.tradeOnlyRule")}</p>
          {permissionsHelp ? <p className="ae-subtle">{permissionsHelp}</p> : null}
          {expiryHelp ? <p className="ae-subtle">{expiryHelp}</p> : null}
        </div>
        {venueNotDryRun(undefined, form.exchangeId) ? <p className="ae-error" role="note">{t("vault.venueNotDryRun", { exchange: exchangeName })}</p> : null}


        {catalog.error ? (
          <>
            <p className="ae-addkey__error" role="alert">{catalog.error}</p>
            <Button variant="secondary" size="sm" onClick={catalog.retry}>
              {t("common.retry")}
            </Button>
          </>
        ) : null}
        {error ? <p className="ae-addkey__error">{error}</p> : null}

        <div className="ae-addkey__actions">
          <Button type="submit" size="sm" disabled={!canSubmit}>
            {busy ? t("vault.adding") : t("vault.addKey")}
          </Button>
        </div>
      </form>
    </Panel>
  );
}
