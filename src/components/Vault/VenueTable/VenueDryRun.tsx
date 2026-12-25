import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { localeForLanguage } from "@/i18n";
import { Button } from "@/components/ui/Button/Button";
import { StatusChip } from "@/components/ui/StatusChip/StatusChip";
import { localizeError } from "@/lib/errorText";
import {
  DRY_RUN_STEPS,
  firstFailure,
  passedSteps,
  venueDryrunRun,
  venueDryrunStatus,
  type DryRunReport,
  type DryRunStep,
} from "@/lib/ipc/exchange/venueDryrun";

/**
 * The venue dry run's state for the Venues table: whether the build offers
 * it (TESTNET only), which venue is running, the latest report per venue,
 * and the last refusal.
 */
export function useVenueDryRun() {
  const [available, setAvailable] = useState(false);
  const [reports, setReports] = useState<Record<string, DryRunReport>>({});
  const [running, setRunning] = useState<string | null>(null);
  const [error, setError] = useState<{ venue: string; text: string } | null>(null);

  useEffect(() => {
    let alive = true;
    venueDryrunStatus()
      .then((s) => {
        if (!alive) return;
        setAvailable(s.available);
        setReports(Object.fromEntries(s.reports.map((r) => [r.venue, r])));
      })
      .catch(() => {
        if (alive) setAvailable(false);
      });
    return () => {
      alive = false;
    };
  }, []);

  const run = useCallback(async (venue: string) => {
    setRunning(venue);
    setError(null);
    try {
      const r = await venueDryrunRun(venue);
      setReports((all) => ({ ...all, [venue]: r }));
    } catch (e) {
      setError({ venue, text: localizeError(e instanceof Error ? e.message : String(e)) });
    } finally {
      setRunning(null);
    }
  }, []);

  return { available, reports, running, error, run };
}

/** The Venues row cell: the latest result and the button. */
export function DryRunCell({
  venue,
  report,
  running,
  busy,
  onRun,
}: {
  venue: string;
  report: DryRunReport | undefined;
  running: boolean;
  busy: boolean;
  onRun: (venue: string) => void;
}) {
  const { t } = useTranslation();
  return (
    <span className="ae-venues__check">
      {running ? (
        <StatusChip status="connecting" label={t("venues.dryRun.running")} />
      ) : report ? (
        <StatusChip
          status={report.passed ? "ok" : "error"}
          label={report.passed ? t("venues.dryRun.passed") : t("venues.dryRun.failedAt", { n: firstFailure(report)?.n ?? "?" })}
        />
      ) : (
        <StatusChip status="idle" label={t("venues.dryRun.notRun")} />
      )}
      <Button
        size="xs"
        variant="secondary"
        disabled={busy}
        disabledReason={busy ? t("venues.dryRun.busy") : undefined}
        aria-busy={running || undefined}
        onClick={() => onRun(venue)}>
        {t("venues.dryRun.run")}
      </Button>
    </span>
  );
}

function when(ms: number, lang: string): string {
  return ms ? new Date(ms).toLocaleString(lang) : "";
}

function StepView({ s }: { s: DryRunStep }) {
  const { t, i18n } = useTranslation();
  const label = s.n === 0 ? t("venues.dryRun.cleanup") : `${s.n}. ${t(`venues.dryRun.step.${s.id}`, { defaultValue: s.id })}`;
  return (
    <li className="ae-dryrun__step" data-passed={s.passed}>
      <div className="ae-dryrun__stepHead">
        <span>{label}</span>
        <StatusChip status={s.passed ? "ok" : "error"} label={s.passed ? t("venues.dryRun.pass") : t("venues.dryRun.fail")} />
        <span className="ae-subtle">{when(s.startedMs, localeForLanguage(i18n.resolvedLanguage ?? "en"))}</span>
      </div>
      <ul className="ae-dryrun__facts">
        {s.checks.map((c, i) => (
          <li key={`c${i}`} data-passed={c.passed}>
            {c.passed ? "✓" : "✗"} {c.name}: <span className="mono">{c.detail}</span>
          </li>
        ))}
        {s.readBack.map(([k, v], i) => (
          <li key={`r${i}`} className="ae-subtle">
            {k}: <span className="mono">{v}</span>
          </li>
        ))}
        {s.orderIds.length > 0 ? (
          <li className="ae-subtle">
            {t("venues.dryRun.orders")}: <span className="mono">{s.orderIds.join(", ")}</span>
          </li>
        ) : null}
        {s.error ? (
          <li data-passed="false">
            {t("venues.dryRun.error")}: <span className="mono">{s.error}</span>
          </li>
        ) : null}
      </ul>
    </li>
  );
}

/** One venue's latest report, folded (native disclosure). */
export function DryRunReportView({ name, report }: { name: string; report: DryRunReport }) {
  const { t, i18n } = useTranslation();
  return (
    <details className="ae-dryrun">
      <summary>
        {t("venues.dryRun.reportTitle", { venue: name, passed: passedSteps(report), total: DRY_RUN_STEPS, when: when(report.startedMs, localeForLanguage(i18n.resolvedLanguage ?? "en")) })}
      </summary>
      <p className="ae-subtle ae-dryrun__meta">
        {t("venues.dryRun.meta", {
          symbol: report.symbol,
          qty: report.qty,
          price: report.priceAtStart,
          hosts: report.endpoint?.hosts.join(", ") ?? "",
          version: report.appVersion,
        })}
      </p>
      <ol className="ae-dryrun__steps">
        {report.steps.map((s) => (
          <StepView key={`${s.n}-${s.id}`} s={s} />
        ))}
        {report.cleanup ? <StepView s={report.cleanup} /> : null}
      </ol>
    </details>
  );
}
