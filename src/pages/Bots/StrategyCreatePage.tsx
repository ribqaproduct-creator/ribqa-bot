import { useCallback, useEffect, useRef, useState } from "react";
import { LiveConfirmDialog, ModePicker } from "@/components/LiveMode/LiveMode";
import { Panel } from "@/components/ui/Panel/Panel";
import { LiveChip, PaperChip } from "@/components/ui/Chip/Chip";
import type { LiveTerms, TradeMode } from "@/lib/ipc/bot/bot";
import { exchangeName } from "@/lib/ipc/exchange/exchange";
import { hasProtectiveLevel, liveBlockers } from "@/lib/liveMode";
import { liveVenueAllowed, tradeVenues } from "@/lib/venues";
import { presetIdName, strategyErrorText } from "@/lib/strategyText";
import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { navigate, useRoute } from "@/app/router/router";
import { withQuery } from "@/app/router/routes";
import { presetOffered } from "@/pages/Presets/presetUi";
import { Button } from "@/components/ui/Button/Button";
import { EmptyState } from "@/components/ui/EmptyState/EmptyState";
import { PageShell } from "@/components/ui/PageShell/PageShell";
import { rawError } from "@/lib/ipc/bridge";
import {
  strategyCreate,
  strategyCreateLive,
  strategyLiveTerms,
  strategyDefault,
  strategyDetail,
  strategyPresets,
  strategyStart,
  strategyBudgetFloor,
  type Preset,
  type StrategyConfig,
  type StrategyKind,
} from "@/lib/ipc/strategy/strategy";
import { StrategyForm, type FormActions, type FormPreview } from "./strategy/StrategyForm";
import { openingDefault, saveMinimum } from "./strategy/budgetFloor";
import { freeUnderCap, presetStartConfig } from "./strategy/presetStart";
import { capBlock } from "./strategy/capBlock";
import { CapBlockNotice } from "./strategy/CapBlockNotice";
import { liveRequirements } from "./strategy/liveRequirements";
import { localeForLanguage } from "@/i18n";
import { StrategyPreviewPanel } from "./strategy/StrategyPreviewPanel";
import { CrashReplayPanel } from "./strategy/CrashReplay";
import { PortfolioWhatIf, strategyCandidate } from "@/pages/Risk/PortfolioWhatIf";

const DEFAULT_SYMBOL = "BTCUSDT";

/** A failed load: i18n key + params; `replacedBy` when the template has a replacement to offer. */
interface LoadError {
  key: string;
  params?: Record<string, string>;
  replacedBy?: string;
}

/** The ?symbol= pair as the pair field would hold it ("ethusdt" -> "ETHUSDT"); null when empty. */
export function querySymbol(raw: string | null): string | null {
  const s = (raw ?? "").toUpperCase().replace(/[^A-Z0-9]/g, "");
  return s || null;
}

/**
 * #/bots/dca/new and #/bots/grid/new (?preset=<id> | ?from=<botId>, with
 * ?symbol=<pair> on a preset or a blank form).
 * Defaults come from Rust (strategy_default), a preset from strategy_presets,
 * a clone from strategy_detail. The bot is created Stopped unless the user
 * picks "Create and start". Paper by default; Live is chosen in the Mode
 * panel and confirmed with the typed LIVE and the money at risk
 * (`strategy_create_live` runs every go-live check before the bot is saved).
 */
export function StrategyCreatePage({ kind }: { kind: StrategyKind }) {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const route = useRoute();
  const { strategy, desk, vault, catalog, membership } = useDeskContext();
  const [mode, setMode] = useState<TradeMode>("paper");
  /** A Live create waiting for the typed LIVE: its config, start flag and answer. */
  const [pending, setPending] = useState<{ cfg: StrategyConfig; startAfter: boolean; terms: LiveTerms } | null>(null);
  const answer = useRef<((e: string | null) => void) | null>(null);
  const [liveBusy, setLiveBusy] = useState(false);
  const presetId = route.query.get("preset");
  const from = route.query.get("from");
  const symbol = querySymbol(route.query.get("symbol"));
  const listPath = `/bots/${kind}`;
  const [initial, setInitial] = useState<StrategyConfig | null>(null);
  const [preset, setPreset] = useState<Preset | null>(null);
  const [templates, setTemplates] = useState<Preset[] | null>(null);
  /** What this link opens; a config loaded for another link is never shown. */
  const linkKey = [kind, presetId, from, symbol].join("|");
  /** The loaded config before the opening budget is fitted to the cap. */
  const [loaded, setLoaded] = useState<{ link: string; cfg: StrategyConfig; minBudget: number | null } | null>(null);
  /** i18n key + params of a failed load (translated at render, so a language switch never resets the form). */
  const [loadError, setLoadError] = useState<LoadError | null>(null);
  const [summary, setSummary] = useState<FormPreview | null>(null);
  const [formActions, setFormActions] = useState<FormActions | null>(null);
  const count = strategy.bots?.filter((b) => b.kind === kind).length ?? 0;

  useEffect(() => {
    let alive = true;
    setInitial(null);
    setLoaded(null);
    setLoadError(null);
    const load = async (): Promise<{ cfg: StrategyConfig; preset: Preset | null; templates: Preset[] | null }> => {
      // The templates name the passed ones on a blank form; there a failed
      // read only drops that note. A preset link needs them.
      const all = await strategyPresets().catch((e: unknown) => (presetId ? Promise.reject(e) : null));
      if (presetId) {
        const p = all?.find((x) => x.id === presetId);
        if (!p) throw { key: "strategy.form.presetUnknown", params: { id: presetId } };
        // Links from the server's list can still name a replaced template.
        if (p.replacedBy) throw { key: "strategy.preset.replaced.note", params: { id: p.id }, replacedBy: p.replacedBy };
        return { cfg: presetStartConfig(p, kind, symbol), preset: p, templates: all?.filter(presetOffered) ?? null };
      }
      if (from) {
        const d = await strategyDetail(from);
        if (d.config.params.kind !== kind) throw { key: "botDetail.notFound" };
        // A clone of a preset bot keeps the parity check: a changed setting
        // drops the link, an unchanged one keeps it.
        const p = d.config.presetId ? (all?.find((x) => x.id === d.config.presetId) ?? null) : null;
        return { cfg: { ...d.config, name: t("strategy.form.copyName", { name: d.config.name }).slice(0, 40) }, preset: p, templates: all?.filter(presetOffered) ?? null };
      }
      const pair = symbol ?? DEFAULT_SYMBOL;
      const cfg = await strategyDefault(kind, "binance", pair);
      return { cfg: { ...cfg, name: `${kind === "dca" ? "DCA" : "Grid"} ${pair} #${count + 1}` }, preset: null, templates: all?.filter(presetOffered) ?? null };
    };
    load()
      .then(async (r) => {
        // The same minimum the Budget field shows (symbol minimum included),
        // never the flat 5 USDT one (8 Dec 2026).
        const floor = await strategyBudgetFloor(r.cfg).catch(() => null);
        if (!alive) return;
        setLoaded({ link: linkKey, cfg: r.cfg, minBudget: floor ? saveMinimum({ status: "ready", floor }) : null });
        setPreset(r.preset);
        setTemplates(r.templates);
      })
      .catch((e: unknown) => {
        if (!alive) return;
        if (e && typeof e === "object" && "key" in e) setLoadError(e as LoadError);
        else setLoadError({ key: `strategy.errors.${rawError(e, "botUnknown").split("|")[0]}` });
      });
    return () => {
      alive = false;
    };
    // `count` and `t` only name a fresh bot; a refreshed list or a language
    // switch must not reset the form.
  }, [kind, presetId, from, symbol]);

  // The opening budget is fitted once, when both the config and the risk
  // settings are known (a failed risk read keeps the config as loaded).
  const risk = strategy.risk;
  const riskFailed = risk === null && strategy.loadError !== null;
  useEffect(() => {
    if (!loaded || loaded.link !== linkKey || initial || (!risk && !riskFailed)) return;
    if (!risk) {
      setInitial(loaded.cfg);
      return;
    }
    // The form then fits the order count when no budget the cap allows
    // clears the minimum, and says so next to the Budget field.
    setInitial({ ...loaded.cfg, budget: openingDefault(loaded.cfg.budget, loaded.minBudget, freeUnderCap(risk)).budget });
  }, [loaded, linkKey, initial, risk, riskFailed]);

  // Real orders go to the first venue with a verified trade-only key that
  // passed its dry run (Binance first); decisions use Binance prices.
  const venues = tradeVenues(vault.credentials);
  const venue = venues.find((v) => liveVenueAllowed(desk.status.liveVenues, v)) ?? venues[0] ?? "binance";
  const draft = summary?.cfg ?? initial;
  const blockers = draft
    ? liveBlockers({
        accountOk: membership.view.active,
        futures: draft.market === "futures" && draft.exchangeId === "binance",
        keyOk: venues.includes(venue),
        venueOk: liveVenueAllowed(desk.status.liveVenues, venue),
        venueName: exchangeName(venue, catalog.exchanges),
        tradingBlocked: desk.status.tradingBlocked ?? null,
        extra: hasProtectiveLevel(draft) ? [] : [{ key: "liveMode.blockers.stop" }],
      })
    : [];
  // A Live choice the form no longer allows (e.g. switched to spot) falls back to Paper.
  useEffect(() => {
    if (mode === "live" && blockers.length > 0) setMode("paper");
  }, [mode, blockers.length]);

  const finish = useCallback(
    async (id: string, startAfter: boolean) => {
      let startErr: string | null = null;
      if (startAfter) {
        try {
          await strategyStart(id);
        } catch (e) {
          startErr = rawError(e, "botUnknown");
        }
      }
      await strategy.refresh();
      navigate(startErr ? `/bots/${id}?err=${encodeURIComponent(startErr)}` : `/bots/${id}`);
    },
    [strategy],
  );

  const confirmLive = async (typed: string) => {
    if (!pending) return;
    setLiveBusy(true);
    try {
      const view = await strategyCreateLive(pending.cfg, typed, pending.terms.marginAtRiskUsdt, venue);
      setPending(null);
      // Navigate BEFORE the form's submit resolves: while it is pending the
      // form's leave guard lets the move through. Resolved first, the saved
      // form read as unsaved and asked "Discard unsaved changes?".
      await finish(view.id, pending.startAfter);
      answer.current?.(null);
    } catch (e) {
      setPending(null);
      answer.current?.(strategyErrorText(t, rawError(e, "botUnknown")));
    } finally {
      setLiveBusy(false);
    }
  };

  const onSubmit = useCallback(
    async (cfg: StrategyConfig, startAfter: boolean): Promise<string | null> => {
      if (mode === "live") {
        try {
          const terms = await strategyLiveTerms(cfg, venue);
          return await new Promise<string | null>((resolve) => {
            answer.current = resolve;
            setPending({ cfg, startAfter, terms });
          });
        } catch (e) {
          return rawError(e, "botUnknown");
        }
      }
      try {
        const view = await strategyCreate(cfg);
        let startErr: string | null = null;
        if (startAfter) {
          try {
            await strategyStart(view.id);
          } catch (e) {
            startErr = rawError(e, "botUnknown");
          }
        }
        await strategy.refresh();
        navigate(startErr ? `/bots/${view.id}?err=${encodeURIComponent(startErr)}` : `/bots/${view.id}`);
        return null;
      } catch (e) {
        return rawError(e, "botUnknown");
      }
    },
    [strategy, mode, venue],
  );

  const title = t(kind === "dca" ? "page.dcaNew" : "page.gridNew");
  const crumbs = [
    { label: t("nav.groups.bots"), to: "/bots" },
    { label: t(kind === "dca" ? "nav.dcaBots" : "nav.gridBots"), to: listPath },
  ];

  if (loadError) {
    const { params, replacedBy } = loadError;
    // Templates are named, never shown by their raw id.
    const names = { name: params?.id ? presetIdName(t, params.id) : "", other: replacedBy ? presetIdName(t, replacedBy) : "" };
    return (
      <PageShell title={title} crumbs={crumbs} single>
        <EmptyState
          tone={replacedBy ? "default" : "error"}
          title={t(loadError.key, { ...params, ...names, defaultValue: loadError.key.split(".").pop() })}
          actions={
            <>
              {replacedBy ? (
                <Button size="sm" onClick={() => navigate(withQuery(route.path, { preset: replacedBy, symbol }), { replace: true })}>
                  {t("strategy.preset.replaced.open", { other: names.other })}
                </Button>
              ) : null}
              <Button variant="secondary" size="sm" onClick={() => navigate(listPath)}>
                {t(kind === "dca" ? "nav.dcaBots" : "nav.gridBots")}
              </Button>
            </>
          }
        />
      </PageShell>
    );
  }

  const busy = !formActions || !formActions.canSubmit;
  // The cap block reads the form as it is now (budget, pair, leverage,
  // orders), never the figures the page opened with.
  const cap = initial && summary ? capBlock(risk, strategy.bots, summary.cfg.budget, summary.minBudget) : null;
  const rulesSymbol = summary && summary.cfg.exchangeId === "binance" && summary.cfg.market === "futures" ? summary.cfg.symbol : null;
  return (
    <PageShell
      title={title}
      crumbs={crumbs}
      // "Create and start" is the one main action (owner, 12 Dec 2026): the
      // form opens valid, so a new bot runs with one click.
      secondary={
        initial ? (
          <>
            <Button variant="ghost" size="sm" onClick={() => navigate(listPath)}>
              {t("states.cancel")}
            </Button>
            <Button variant="secondary" size="sm" disabled={busy} aria-busy={formActions?.saving || undefined} onClick={() => formActions?.submit(false)}>
              {t("strategy.form.create")}
            </Button>
          </>
        ) : null
      }
      primary={
        initial ? (
          <Button
            size="sm"
            variant={mode === "live" ? "danger" : "primary"}
            disabled={!formActions || !formActions.canStart}
            aria-describedby={formActions?.startBlocked ? "strategy-start-blocked" : undefined}
            onClick={() => formActions?.submit(true)}
          >
            {t("strategy.form.createAndStart")}
          </Button>
        ) : null
      }
      right={
        initial ? (
          <>
            <StrategyPreviewPanel
              minBudget={summary?.minBudget ?? null}
              preview={summary?.preview ?? null}
              error={summary?.error ?? null}
              cfg={summary?.cfg ?? initial}
              available={summary?.available ?? null}
            />
            <PortfolioWhatIf candidate={summary ? strategyCandidate(summary.cfg, summary.preview) : null} />
            <CrashReplayPanel cfg={summary && !summary.error ? summary.cfg : null} onUseBudget={formActions?.setBudget} />
          </>
        ) : null
      }
    >
      {initial && formActions?.startBlocked ? (
        // The header has no room for a sentence (its buttons fold into a
        // menu when narrow), so the reason sits right under it.
        <p id="strategy-start-blocked" className="ae-startnote">
          {t("strategy.form.startBlocked", { reason: formActions.startBlocked })}
        </p>
      ) : null}
      {cap && summary ? <CapBlockNotice cap={cap} floor={summary.floor} rulesSymbol={rulesSymbol} /> : null}
      {initial ? (
        <Panel title={t("liveMode.label")} tone={mode === "live" ? "live" : "default"} aside={mode === "live" ? <LiveChip /> : <PaperChip />}>
          <ModePicker value={mode} onChange={setMode} blockers={blockers} liveNote={t("liveMode.strategy.createNote")} />
          {mode === "live" && summary ? (
            <ul className="ae-livemode__req" aria-label={t("liveMode.req.title")} data-testid="live-requirements">
              <li className="ae-livemode__reqhead">{t("liveMode.req.title")}</li>
              {liveRequirements(t, summary.cfg, summary.floor, locale, summary.preview?.stopPlan).map((r) => (
                <li key={r.id} data-ok={r.ok === null ? "unknown" : String(r.ok)}>
                  <span aria-hidden="true">{r.ok === null ? "? " : r.ok ? "✓ " : "✗ "}</span>
                  {r.text}
                </li>
              ))}
            </ul>
          ) : null}
        </Panel>
      ) : null}
      <LiveConfirmDialog
        open={pending !== null}
        title={t("liveMode.strategy.createTitle", { name: pending?.cfg.name ?? "" })}
        terms={pending?.terms ?? null}
        note={t("liveMode.strategy.mirrorNote", { symbol: pending?.cfg.symbol ?? "" })}
        confirmLabel={t(pending?.startAfter ? "liveMode.strategy.createStartLive" : "liveMode.strategy.createLive")}
        busy={liveBusy}
        onConfirm={(typed) => void confirmLive(typed)}
        onCancel={() => {
          setPending(null);
          answer.current?.(null);
        }}
      />
      {initial ? (
        <StrategyForm
          key={`${presetId ?? ""}|${from ?? ""}|${symbol ?? ""}`}
          draftKey={`new|${linkKey}`}
          kind={kind}
          initial={initial}
          preset={preset}
          templates={templates}
          onSubmit={onSubmit}
          onCancel={() => navigate(listPath)}
          onPreview={setSummary}
          onActions={setFormActions}
        />
      ) : (
        <p className="ae-subtle">{t("workspace.loading")}</p>
      )}
    </PageShell>
  );
}
