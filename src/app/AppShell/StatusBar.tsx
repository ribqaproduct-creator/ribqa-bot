import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { Dot, type DotTone } from "@/components/ui/Chip/Chip";
import { FactList } from "@/components/ui/Panel/Panel";
import { Tooltip } from "@/components/ui/Tooltip/Tooltip";
import { localeForLanguage } from "@/i18n";
import { formatLatency, formatPrice } from "@/lib/format";
import type { ExchangeHealth, HealthLevel, HealthSnapshot } from "@/lib/ipc/health/health";
import { serverLabelKey, serverLatencyMs, serverTone } from "@/lib/ipc/health/serverStatus";
import { SERVER_NAME } from "@/components/Shell/Cockpit/Cockpit";
import { idleDurationKey } from "@/lib/ipc/vault/vault";

/**
 * The BTC price Rust reported, or null when the macro feed did not answer.
 * get_health_snapshot starts from an empty pulse (price 0, no sparkline) and
 * only overwrites it with Sentinel's real reading, so "no price" is simply a
 * non-positive value: nothing synthesized ever reaches the snapshot.
 */
export function realBtcPrice(h: HealthSnapshot | null): number | null {
  if (!h) return null;
  return Number.isFinite(h.btc.price) && h.btc.price > 0 ? h.btc.price : null;
}

const levelTone = (l: HealthLevel): DotTone =>
  l === "ok" ? "success" : l === "warn" ? "warn" : l === "down" ? "danger" : "muted";

const LEVEL_RANK: Record<HealthLevel, number> = { down: 3, warn: 2, unknown: 1, ok: 0 };

/**
 * The exchange list folded into one reading: the worst level (one dot), how
 * many answered ok, and the slowest latency among them.
 */
export function summarizeExchanges(list: ExchangeHealth[]): {
  total: number;
  ok: number;
  worst: HealthLevel;
  maxLatencyMs: number | null;
} {
  let worst: HealthLevel = "ok";
  let ok = 0;
  let maxLatencyMs: number | null = null;
  for (const e of list) {
    if (LEVEL_RANK[e.level] > LEVEL_RANK[worst]) worst = e.level;
    if (e.level === "ok") ok += 1;
    if (e.latencyMs != null && (maxLatencyMs === null || e.latencyMs > maxLatencyMs)) maxLatencyMs = e.latencyMs;
  }
  return { total: list.length, ok, worst: list.length === 0 ? "unknown" : worst, maxLatencyMs };
}

/**
 * Bottom status bar: one line that fits the 1180 px default window.
 * [exchanges · max latency] | [ribqa.com · state] | [BTC price] … [vault] | [membership] | [version]
 * No regime word after the BTC price (v0.4: no direction words in the app).
 * Every item keeps its detail in a tooltip.
 */
export function StatusBar() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { health, vault, membership, version } = useDeskContext();
  const price = realBtcPrice(health);
  // No account is a normal state, not an alarm.
  const member = membership.view.authenticated ? membership.view.state : null;
  const ex = health ? summarizeExchanges(health.exchanges) : null;
  const levelText = (l: HealthLevel) =>
    t(`health.status${l === "ok" ? "Ok" : l === "warn" ? "Warn" : l === "down" ? "Down" : "Unknown"}`);

  const serverState = t(serverLabelKey(health));
  const serverLatency = serverLatencyMs(health);

  return (
    <footer className="ae-statusbar" aria-label={t("statusbar.label")}>
      {ex === null ? (
        <span className="ae-statusbar__item">{t("statusbar.connecting")}</span>
      ) : (
        <Tooltip
          placement="top"
          align="start"
          content={
            <>
              <span className="ae-tip__title">{t("statusbar.exchanges", { count: ex.total })}</span>
              <FactList
                rows={health!.exchanges.map((e) => ({
                  label: e.name,
                  value: e.latencyMs != null ? `${levelText(e.level)} · ${formatLatency(e.latencyMs, locale)}` : levelText(e.level),
                }))}
              />
            </>
          }
        >
          <span className="ae-statusbar__item" tabIndex={0}>
            <Dot tone={levelTone(ex.worst)} />
            {t("statusbar.exchanges", { count: ex.total })}
            {ex.maxLatencyMs != null ? (
              <span className="tabular ae-statusbar__muted ae-statusbar__metric">
                {t("statusbar.maxLatency", { value: formatLatency(ex.maxLatencyMs, locale) })}
              </span>
            ) : null}
          </span>
        </Tooltip>
      )}

      <span className="ae-statusbar__sep" aria-hidden="true" />
      <Tooltip
        placement="top"
        content={
          <>
            <span className="ae-tip__title">{SERVER_NAME}</span>
            <FactList
              rows={[
                { label: t("cockpit.server"), value: serverState },
                ...(serverLatency != null ? [{ label: t("statusbar.latency"), value: formatLatency(serverLatency, locale) }] : []),
              ]}
            />
          </>
        }
      >
        <span className="ae-statusbar__item" tabIndex={0}>
          <Dot tone={serverTone(health)} />
          {SERVER_NAME}
          <span className="ae-statusbar__muted ae-statusbar__metric tabular">
            {serverLatency != null ? formatLatency(serverLatency, locale) : serverState}
          </span>
        </span>
      </Tooltip>

      <span className="ae-statusbar__sep ae-statusbar__wide" aria-hidden="true" />
      <span className="ae-statusbar__item ae-statusbar__wide">
        BTC
        <span className="tabular">{price !== null ? formatPrice(price, locale) : t("statusbar.priceUnavailable")}</span>
      </span>

      <span className="ae-statusbar__spacer" />

      <Tooltip
        placement="top"
        align="end"
        content={
          // A vault with no key does not auto-lock (vault/mod.rs expire_if_idle).
          vault.status.idleTimeoutMinutes > 0 && vault.credentials.length > 0 ? t("statusbar.autoLock", { duration: t(idleDurationKey(vault.status.idleTimeoutMinutes).key, { count: idleDurationKey(vault.status.idleTimeoutMinutes).count }) }) : null
        }
      >
        <span className="ae-statusbar__item ae-statusbar__wide" tabIndex={vault.status.idleTimeoutMinutes > 0 && vault.credentials.length > 0 ? 0 : undefined}>
          <Dot tone={vault.status.state === "unlocked" ? "success" : "warn"} />
          {t(vault.status.state === "unlocked" ? "health.vaultUnlocked" : "health.vaultLocked")}
        </span>
      </Tooltip>
      <span className="ae-statusbar__sep ae-statusbar__wide" aria-hidden="true" />
      <span className="ae-statusbar__item">
        <Dot tone={member === null ? "muted" : member === "active" ? "success" : member === "expiring" ? "warn" : "danger"} />
        {t(member === null ? "membership.signedOut" : `membership.state.${member}`)}
      </span>
      {version ? (
        <>
          <span className="ae-statusbar__sep ae-statusbar__wide" aria-hidden="true" />
          <span className="ae-statusbar__item ae-statusbar__muted ae-statusbar__wide">v{version}</span>
        </>
      ) : null}
    </footer>
  );
}
