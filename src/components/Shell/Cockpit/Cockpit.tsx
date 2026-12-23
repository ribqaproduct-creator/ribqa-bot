import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ConnectionPill, type ConnectionState } from "@/components/ui/ConnectionPill/ConnectionPill";
import { FactList, type Fact } from "@/components/ui/Panel/Panel";
import { localeForLanguage } from "@/i18n";
import { localizeError } from "@/lib/errorText";
import { formatLatency } from "@/lib/format";
import { errorMessage } from "@/lib/ipc/bridge";
import { cockpitExchange, cockpitServer, type PingResult } from "@/lib/ipc/cockpit/cockpit";
import { exchangeName } from "@/lib/ipc/exchange/exchange";
import type { HealthLevel } from "@/lib/ipc/health/health";
import { useExchangeCatalog } from "@/lib/ipc/exchange/useExchangeCatalog";
import "./Cockpit.css";

/** What the desk already knows without probing (header only; the gate bar has none). */
export interface CockpitReadings {
  /** The ribqa.com server's /health, from the health snapshot. */
  server?: {
    state: ConnectionState;
    /** Short state word ("Connected", "Unreachable"). */
    label: string;
    latencyMs?: number | null;
  };
  exchange?: { level: HealthLevel; latencyMs: number | null } | null;
}

interface CockpitProps {
  /** Connected exchange to probe; null shows "Exchange · no key". */
  exchangeId: string | null;
  /** The vault is locked: whether it holds a key is unknown, so the pill says "locked", never "no key". */
  locked?: boolean;
  readings?: CockpitReadings;
}

type Probe = { state: "idle" | "checking" | "done"; result?: PingResult; at?: number };

/** The server pill's name: the site the app signs in to. */
export const SERVER_NAME = "ribqa.com";

const LEVEL_STATE: Record<HealthLevel, ConnectionState> = { ok: "ok", warn: "warn", down: "down", unknown: "idle" };

/**
 * The two connection pills in the header (and the gate bar): the connected
 * exchange and the ribqa.com server. Each shows dot + name + one metric; the
 * full detail (state, latency, the last on-demand check's result) is in the
 * tooltip. A click re-runs the check: for the server, /health, the sign-in
 * and the account read.
 */
export function Cockpit({ exchangeId, locked = false, readings }: CockpitProps) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { exchanges } = useExchangeCatalog(t("common.exchangeListFailed"));
  const [ex, setEx] = useState<Probe>({ state: "idle" });
  const [se, setSe] = useState<Probe>({ state: "idle" });

  const run = async (set: (p: Probe) => void, probe: () => Promise<PingResult>) => {
    set({ state: "checking" });
    try {
      set({ state: "done", result: await probe(), at: Date.now() });
    } catch (e) {
      set({ state: "done", result: { ok: false, detail: errorMessage(e, t("cockpit.error")) }, at: Date.now() });
    }
  };

  const checkRow = (p: Probe): Fact[] =>
    p.result
      ? [
          {
            label: t("cockpit.lastCheck"),
            value: `${localizeError(p.result.detail)}${p.result.latencyMs != null ? ` · ${formatLatency(p.result.latencyMs, locale)}` : ""}`,
          },
        ]
      : [];

  // ---- ribqa.com ----
  const sr = readings?.server;
  const sBase: ConnectionState = sr?.state ?? (se.result ? (se.result.ok ? "ok" : "down") : "idle");
  const sFailed = se.state === "done" && se.result && !se.result.ok;
  const sState: ConnectionState =
    se.state === "checking" ? "checking" : sFailed ? (sBase === "ok" ? "warn" : "down") : sBase;
  const sLatency = (se.result?.ok ? se.result.latencyMs : undefined) ?? sr?.latencyMs ?? null;
  const sMetric =
    se.state === "checking"
      ? t("cockpit.checking")
      : sFailed
        ? t("cockpit.failed")
        : sLatency != null
          ? formatLatency(sLatency, locale)
          : sr?.label;
  const sRows: Fact[] = [
    ...(sr ? [{ label: t("cockpit.server"), value: sr.label }] : []),
    ...(sr?.latencyMs != null ? [{ label: t("statusbar.latency"), value: formatLatency(sr.latencyMs, locale) }] : []),
    ...checkRow(se),
  ];

  // ---- Exchange ----
  const exName = exchangeId ? exchangeName(exchangeId, exchanges) : t("cockpit.exchange");
  const xr = readings?.exchange ?? null;
  const xFailed = ex.state === "done" && ex.result && !ex.result.ok;
  const xBase: ConnectionState = xr ? LEVEL_STATE[xr.level] : ex.result?.ok ? "ok" : "idle";
  const xState: ConnectionState = !exchangeId
    ? "idle"
    : ex.state === "checking"
      ? "checking"
      : xFailed
        ? "down"
        : xBase;
  const xLatency = (ex.result?.ok ? ex.result.latencyMs : undefined) ?? xr?.latencyMs ?? null;
  const xMetric = !exchangeId
    ? t(locked ? "cockpit.locked" : "cockpit.noKey")
    : ex.state === "checking"
      ? t("cockpit.checking")
      : xFailed
        ? t("cockpit.failed")
        : xLatency != null
          ? formatLatency(xLatency, locale)
          : undefined;
  const xRows: Fact[] = !exchangeId
    ? [{ label: t("cockpit.exchangeKey"), value: t(locked ? "cockpit.vaultLocked" : "cockpit.none") }]
    : [
        ...(xr?.latencyMs != null ? [{ label: t("statusbar.latency"), value: formatLatency(xr.latencyMs, locale) }] : []),
        ...checkRow(ex),
      ];

  const tip = (title: string, rows: Fact[], clickable: boolean) => (
    <>
      <span className="ae-tip__title">{title}</span>
      {rows.length > 0 ? <FactList rows={rows} /> : null}
      {clickable ? <span className="ae-cockpit__hint">{t("cockpit.clickToCheck")}</span> : null}
    </>
  );

  return (
    <div className="ae-cockpit" role="group" aria-label={t("cockpit.title")}>
      <ConnectionPill
        name={exName}
        state={xState}
        metric={xMetric}
        unavailable={!exchangeId}
        detail={tip(exName, xRows, !!exchangeId)}
        onClick={() => exchangeId && run(setEx, () => cockpitExchange(exchangeId))}
      />
      <ConnectionPill
        // The site's name, not a string to translate.
        name={SERVER_NAME}
        state={sState}
        metric={sMetric}
        detail={tip(SERVER_NAME, sRows, true)}
        onClick={() => run(setSe, cockpitServer)}
      />
    </div>
  );
}
