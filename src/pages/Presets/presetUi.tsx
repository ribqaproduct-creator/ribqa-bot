import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { Link, navigate } from "@/app/router/router";
import { withQuery } from "@/app/router/routes";
import { ControlMessageLine } from "@/components/BotControls/BotControls";
import { useDeskContext } from "@/app/DeskProvider";
import { StatusChip } from "@/components/ui/StatusChip/StatusChip";
import { localeForLanguage } from "@/i18n";
import { formatSignedPercent } from "@/lib/format";
import { errorMessage, rawError } from "@/lib/ipc/bridge";
import { controlMessage, refusalMessage, setControlMessage, type ControlMessage } from "@/lib/botControl";
import { UNDO_MS } from "@/lib/softDelete";
import { formatNumber } from "@/lib/format";
import { freeUnderCap, openingConfig, presetStartConfig } from "@/pages/Bots/strategy/presetStart";
import { isActive, strategyBudgetFloor, strategyCreate, strategyDetail, strategyPresets, type Preset, type StrategyConfig, type StrategyKind } from "@/lib/ipc/strategy/strategy";
import { presetIdName, presetName, strategyErrorText } from "@/lib/strategyText";

/** "1 Nov" / "1 Kas" from an ISO date; "October 2026" from "2026-10". */
export function shortDate(iso: string, locale: string): string {
  const d = new Date(`${iso}T00:00:00Z`);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString(locale, { day: "numeric", month: "short", timeZone: "UTC" });
}
export function monthName(ym: string, locale: string): string {
  const d = new Date(`${ym}-01T00:00:00Z`);
  return Number.isNaN(d.getTime()) ? ym : d.toLocaleDateString(locale, { month: "long", year: "numeric", timeZone: "UTC" });
}

/** Whether a template is offered for new bots (one replaced by another is kept only for bots already made from it). */
export function presetOffered(p: Preset): boolean {
  return !p.replacedBy;
}

/**
 * The engine's templates (strategy_presets); null while loading. `presets`
 * are the ones offered for new bots; `all` also holds a replaced one, to
 * name and describe the bots and results that still refer to it.
 */
export function usePresets() {
  const { t } = useTranslation();
  const [all, setPresets] = useState<Preset[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    strategyPresets()
      .then((p) => alive && setPresets(p))
      .catch((e: unknown) => alive && setError(strategyErrorText(t, errorMessage(e, "storeReadFailed"))));
    return () => {
      alive = false;
    };
  }, [t]);
  const presets = useMemo(() => all?.filter(presetOffered) ?? null, [all]);
  return { presets, all, error };
}

/** "No longer offered": a plain line with a link to the template to use instead. */
export function ReplacedPresetNote({ p, all }: { p: Preset; all: Preset[] | null }) {
  const { t } = useTranslation();
  const to = p.replacedBy;
  if (!to) return null;
  const by = all?.find((x) => x.id === to);
  const other = by ? presetName(t, by) : presetIdName(t, to);
  return (
    <p className="ae-banner" data-tone="info" data-testid="preset-replaced">
      {t("strategy.preset.replaced.note", { name: presetName(t, p), other })}{" "}
      <Link to={`/presets/${to}`} className="ae-link">
        {t("strategy.preset.replaced.open", { other })}
      </Link>
    </p>
  );
}

/** Where a template stands: passed, under review (a re-read pending, or outside the first test), or failed. */
export type VerdictBucket = "passed" | "review" | "failed";

export function verdictBucket(p: Preset): VerdictBucket {
  if (p.verdict === "failed") return "failed";
  if (p.verdict === "underReview") return "review";
  return p.history.recheck ? "review" : "passed";
}

/** Worst bot drawdown: the first test's, else the month-end run's; null when neither exists. */
export function worstBotDd(p: Preset): number | null {
  return p.history.testWorstBotDrawdownPct ?? p.history.monthEnd?.worstBotDrawdownPct ?? null;
}

/** The template's one-line note (strategy.preset.note.*), or null. */
export function presetNote(t: TFunction, p: Preset): string | null {
  return p.note ? t(`strategy.preset.note.${p.note}`, { defaultValue: "" }) || null : null;
}

export function testSplit(p: Preset) {
  return p.history.splits.find((s) => s.split === "test") ?? null;
}

export function VerdictChip({ p }: { p: Preset }) {
  const { t } = useTranslation();
  if (verdictBucket(p) === "review") {
    return <StatusChip status="underReview" label={t("strategy.preset.verdicts.underReview")} />;
  }
  return p.verdict === "presetReady" ? (
    <StatusChip status="ok" label={t("strategy.preset.verdicts.presetReady")} />
  ) : (
    <StatusChip status="error" label={t("strategy.preset.verdicts.failed")} />
  );
}

/**
 * The templates the lab proved on fresh data (pre-registered TRAIN, VALID and
 * TEST splits), each on its own majors universe: DCA Long Classic and DCA Long
 * Safe. Every other template is experimental, whatever its verdict chip says.
 * Classic stays the recommended one: first in the set, first in the list and
 * the template `provenPreset` returns for DCA.
 */
export const PROVEN_PRESET_IDS: readonly string[] = ["dca_long_classic", "dca_long_safe"];

export type Evidence = "proven" | "experimental";

export function presetEvidence(p: Preset): Evidence {
  return PROVEN_PRESET_IDS.includes(p.id) && p.verdict === "presetReady" ? "proven" : "experimental";
}

/** Sort rank: a proven template by its place in the set (Classic 0), everything else after. */
function provenRank(p: Preset): number {
  return presetEvidence(p) === "proven" ? PROVEN_PRESET_IDS.indexOf(p.id) : PROVEN_PRESET_IDS.length;
}

/** The recommended proven template of a type (Classic for DCA), or null (Grid has none). */
export function provenPreset(presets: Preset[], kind?: StrategyKind): Preset | null {
  return provenFirst(presets).find((p) => presetEvidence(p) === "proven" && (!kind || p.config.params.kind === kind)) ?? null;
}

/** Proven templates first, Classic before Safe; the rest keep their order. */
export function provenFirst(presets: Preset[]): Preset[] {
  return [...presets].sort((a, b) => provenRank(a) - provenRank(b));
}

/**
 * A template that passed the first test shows "Under review", the website's
 * status for it (never "Proven"); any other shows "Experimental" with its
 * TEST mean per bot-month when the data has one (`bare` drops the number
 * where it is shown beside). `besideVerdict`: the row already has the
 * verdict chip, so the "Under review" badge is not repeated.
 */
export function EvidenceBadge({ p, bare = false, besideVerdict = false }: { p: Preset; bare?: boolean; besideVerdict?: boolean }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  if (presetEvidence(p) === "proven") {
    if (besideVerdict) return null;
    return (
      <span className="ae-evidence" data-evidence="proven">
        <StatusChip status="underReview" label={t("strategy.preset.evidence.proven")} title={p.historyStopRule === "previous" ? t("strategy.preset.evidence.provenTip") : undefined} />
      </span>
    );
  }
  const mean = bare ? undefined : testSplit(p)?.meanPerBotMonthPct;
  return (
    <span className="ae-evidence" data-evidence="experimental">
      <StatusChip
        status="underReview"
        label={mean === undefined ? t("strategy.preset.evidence.experimental") : t("strategy.preset.evidence.experimentalResult", { mean: formatSignedPercent(mean, locale) })}
        title={t("strategy.preset.evidence.experimentalTip")}
      />
      {mean === undefined ? null : <PreviousStopTag p={p} short />}
    </span>
  );
}

/**
 * What "Under review" means, in words on the screen: the test predates the
 * current stop rule and has not been repeated with it. Nothing for a
 * template whose figures were measured with the current rule.
 */
export function ReviewNote({ p }: { p: Preset | null | undefined }) {
  const { t } = useTranslation();
  if (!p || presetEvidence(p) !== "proven" || p.historyStopRule !== "previous") return null;
  return (
    <span className="ae-subtle" data-testid="review-note">
      {t("strategy.preset.evidence.provenTip")}
    </span>
  );
}

/** Why a failed template failed, one line per check. */
export function reasonLines(t: TFunction, p: Preset): ReactNode {
  return (
    <ul className="ae-list">
      {p.failReasons.map((r) => (
        <li key={r}>{t(`strategy.preset.reason.${r}`, { defaultValue: r })}</li>
      ))}
    </ul>
  );
}

/** The create form for a template, on its own pair or on `symbol`. */
export function presetFormPath(p: Preset, symbol?: string | null): string {
  return withQuery(`/bots/${p.config.params.kind}/new`, { preset: p.id, symbol: symbol ?? null });
}

/** The control line the one-click template start reports into. */
export const PRESET_LAUNCH_ID = "preset-launch";

/**
 * "Start on paper" in one click (owner, 12 Dec 2026): a template that passed or
 * is under review is created as a Paper bot with a valid opening budget
 * (openingConfig: within the cap, at least the clean minimum, fewer orders
 * when needed) and started. The line under the list names the bot with a
 * link and an Undo (pause and delete). It is paper only, so a template that
 * failed its checks starts too, and the line says it failed them. A refused
 * start leaves the bot created and stopped, with the reason and a link to
 * its settings; "Customize" opens the form for any template.
 */
/**
 * Whether a one-click start of `p` fits the strategy budget free now, read
 * by the same rule `launch` uses (openingConfig). null while it is read (or
 * when the template cannot open on this pair: the click opens its form).
 * `another`: a bot from this template already exists, so the refusal says
 * "Another ...". `text` is the refusal line, the same before and after a
 * click (owner, 13 Dec 2026: the button stayed on while it could not fit).
 */
export function useTemplateFit(p: Preset | null, symbol: string | null = null): { fits: boolean; text: string | null; another: boolean } | null {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { strategy } = useDeskContext();
  const room = strategy.risk ? freeUnderCap(strategy.risk) : null;
  const another = !!p && (strategy.bots ?? []).some((b) => b.presetId === p.id);
  const [fit, setFit] = useState<{ id: string; room: number | null; fits: boolean; smallest: number | null } | null>(null);
  useEffect(() => {
    if (!p) return;
    let live = true;
    let base: StrategyConfig;
    try {
      base = presetStartConfig(p, p.config.params.kind, symbol);
    } catch {
      return;
    }
    void openingConfig(base, room, strategyBudgetFloor)
      .then((o) => {
        if (live) setFit({ id: p.id, room, fits: o.cfg !== null, smallest: o.cfg ? null : o.smallest });
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [p, room, symbol]);
  if (!p || !fit || fit.id !== p.id) return null;
  if (fit.fits) return { fits: true, text: null, another };
  const min = fit.smallest !== null ? formatNumber(fit.smallest, locale, { maximumFractionDigits: 2 }) : "?";
  return { fits: false, another, text: t(another ? "strategy.preset.quick.noFitAnother" : "strategy.preset.quick.noFit", { name: presetName(t, p), min }) };
}

/**
 * "Tested with the previous stop rule" next to a template's test figures,
 * while its history predates rule L (Preset.historyStopRule, the same
 * source as the page banner). `short`: the table form, full text on hover.
 */
export function PreviousStopTag({ p, short = false }: { p: Pick<Preset, "historyStopRule"> | null | undefined; short?: boolean }) {
  const { t } = useTranslation();
  if (p?.historyStopRule !== "previous") return null;
  return (
    <span className="ae-prevstop" data-testid="previous-stop-tag" title={short ? t("strategy.stopRule.previousTag") : undefined}>
      {t(short ? "strategy.stopRule.previousTagShort" : "strategy.stopRule.previousTag")}
    </span>
  );
}

export function useTemplateLauncher(opts: { symbol?: string | null; lineId?: string; undoMs?: number } = {}) {
  const lineId = opts.lineId ?? PRESET_LAUNCH_ID;
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const { strategy } = useDeskContext();
  const [busyId, setBusyId] = useState<string | null>(null);
  const say = (m: Parameters<typeof setControlMessage>[1]) => setControlMessage(lineId, m);
  const customize = (p: Preset) => navigate(presetFormPath(p, opts.symbol));

  const launch = async (p: Preset) => {
    say(null);
    setBusyId(p.id);
    try {
      let base: StrategyConfig;
      try {
        base = presetStartConfig(p, p.config.params.kind, opts.symbol ?? null);
      } catch {
        return customize(p);
      }
      const room = strategy.risk ? freeUnderCap(strategy.risk) : null;
      const opened = await openingConfig({ ...base, name: presetName(t, p).slice(0, 40) }, room, strategyBudgetFloor);
      if (!opened.cfg) {
        const min = opened.smallest !== null ? formatNumber(opened.smallest, locale, { maximumFractionDigits: 2 }) : "?";
        return say({
          tone: "error",
          text: t((strategy.bots ?? []).some((b) => b.presetId === p.id) ? "strategy.preset.quick.noFitAnother" : "strategy.preset.quick.noFit", { name: presetName(t, p), min }),
          link: { to: "/risk?s=level", label: t("strategy.budgetFit.riskLevel") },
        });
      }
      const view = await strategyCreate(opened.cfg);
      const err = await strategy.act(view.id, "start");
      if (err) {
        say({ ...refusalMessage(t, err, `/bots/${view.id}?tab=settings`), text: t("strategy.preset.quick.createdNotStarted", { name: view.name, reason: refusalMessage(t, err, null).text }) });
        return;
      }
      const budget = `${formatNumber(opened.cfg.budget, locale, { maximumFractionDigits: 2 })} USDT`;
      const fitted = opened.fitted
        ? ` ${t(p.config.params.kind === "dca" ? "strategy.budgetFit.dca" : "strategy.budgetFit.grid", { budget, to: opened.fitted.to, from: opened.fitted.from })}`
        : "";
      // Paper only, so a template that failed its checks starts too; the line says it failed.
      const failed = p.verdict === "failed" ? ` ${t("strategy.preset.quick.failedNote")}` : "";
      const line: ControlMessage = {
        tone: p.verdict === "failed" ? "info" : "ok",
        text: t("strategy.preset.quick.started", { name: view.name, budget }) + fitted + failed,
        link: { to: `/bots/${view.id}`, label: t("strategy.preset.quick.open") },
      };
      const shown: ControlMessage = {
        ...line,
        undo: {
          label: t("botControl.undo"),
          // Pause, then delete only a Paper bot with no open cycle: archiving
          // one with a cycle would close it at market.
          run: async () => {
            const stop = await strategy.act(view.id, "stop");
            if (stop) return say(refusalMessage(t, stop, `/bots/${view.id}`));
            let now;
            try {
              now = (await strategyDetail(view.id)).view;
            } catch (e) {
              return say(refusalMessage(t, rawError(e, "botUnknown"), `/bots/${view.id}`));
            }
            if (now.openCycle || isActive(now)) {
              return say({ tone: "error", text: t("strategy.preset.quick.undoOpenCycle", { name: view.name }), link: { to: `/bots/${view.id}`, label: t("strategy.preset.quick.open") } });
            }
            const gone = await strategy.act(view.id, "archive");
            say(gone ? refusalMessage(t, gone, `/bots/${view.id}`) : { tone: "info", text: t("strategy.preset.quick.undone", { name: view.name }) });
          },
        },
      };
      say(shown);
      // Undo lasts as long as every other Undo; then the line stays without it.
      setTimeout(() => {
        if (controlMessage(lineId) === shown) say(line);
      }, opts.undoMs ?? UNDO_MS);
    } catch (e) {
      say(refusalMessage(t, rawError(e, "botUnknown"), null));
    } finally {
      setBusyId(null);
    }
  };
  const dialog: ReactNode = <ControlMessageLine botId={lineId} />;
  return { launch: (p: Preset) => void launch(p), customize, dialog, busyId };
}
