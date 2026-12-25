/**
 * DEV-ONLY screenshot harness. Reached from main.tsx only when
 * `import.meta.env.DEV` is true and the URL carries `?shot=<name>`, through a
 * dynamic import, so the production bundle contains neither this file nor its
 * sample data (verify: `npm run build`, then grep dist for "ae-shot").
 *
 * Each shot renders the REAL app shell on one route, fed by the sample desk
 * context in shot.mock.ts instead of DeskProvider. No login form is shown and
 * no credential is typed: the vault gate is simply not mounted (`sign-in`
 * shows the empty form). Every screen carries a "Sample data" label so a screenshot is never
 * mistaken for a real account or a track record.
 *
 *   ?shot=dashboard | before-you-trade | assistant | bots | bot-new | bot-detail | dca | grid |
 *         dca-new | dca-new-eth | grid-new | dca-preset | dca-budgetcap | dca-detail |
 *         dca-live-detail | grid-detail | dca-settings | presets | preset | backtest |
 *         backtest-report | guide | faq | positions | positions-exchange |
 *         history | accounts (settings, exchange keys tab) | risk | settings | settings-page |
 *         settings-devices | settings-about | account | first-launch | sign-in |
 *         account-signed-out | backtest-signed-out | pine-signed-out | not-found
 *
 * The ribqa.com/edge screenshots (14 pages, light and dark) come from
 * scripts/edge-shots.py, which maps each site slug onto one of these shots.
 *
 * The older names map onto pages: desk → bots, feed → positions,
 * pnl → history, settings → a DCA bot's settings tab.
 */

import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AppShell } from "@/app/AppShell/AppShell";
import { DeskContextProvider, type DeskContextValue } from "@/app/DeskProvider";
import { SignInDialog } from "@/components/Membership/SignInDialog/SignInDialog";
import { openSignIn } from "@/lib/signIn";
import { setBrowserAppInfo } from "@/lib/ipc/app/about";
import { setSampleExchange } from "@/lib/ipc/exchange/exchange.mock";
import { setSampleRobustness } from "@/lib/ipc/strategy/backtest.mock";
import { setSampleLiveStatus } from "@/lib/ipc/strategy/strategy.mock";
import { setSampleTrades } from "@/lib/ipc/trades/trades.mock";
import {
  SAMPLE_APP_INFO,
  SAMPLE_BUDGETCAP_CONTEXT,
  SAMPLE_CRASH_REPLAY,
  SAMPLE_DESK_CONTEXT,
  SAMPLE_EXCHANGE_ACCOUNT,
  SAMPLE_FIRST_LAUNCH_CONTEXT,
  SAMPLE_HISTORY,
  SAMPLE_LIVE_STATUS,
  SAMPLE_MULTI_START,
  SAMPLE_OPEN_ORDERS,
  SAMPLE_SIGNED_OUT_CONTEXT,
} from "./shot.mock";
import "./ShotHarness.css";

const SHOT_ROUTES = {
  dashboard: "/dashboard",
  "before-you-trade": "/before-you-trade",
  assistant: "/assistant",
  bots: "/bots",
  "bot-new": "/bots/new",
  "bot-detail": "/bots/tradingview",
  dca: "/bots/dca",
  grid: "/bots/grid",
  "dca-new": "/bots/dca/new",
  "dca-new-eth": "/bots/dca/new?symbol=ETHUSDT",
  "grid-new": "/bots/grid/new",
  "dca-detail": "/bots/sb_sampledcabot",
  "dca-live-detail": "/bots/sb_samplelivebt",
  "grid-detail": "/bots/sb_samplegridbt",
  "dca-settings": "/bots/sb_sampledcabot?tab=settings",
  "dca-preset": "/bots/dca/new?preset=dca_long_classic",
  // The DCA/Grid budget cap full: 2 running bots hold 2,000 of 2,000 (8 Dec 2026).
  "dca-budgetcap": "/bots/dca/new?preset=dca_long_classic&symbol=BTCUSDT",
  presets: "/presets",
  preset: "/presets/dca_long_classic",
  backtest: "/backtest",
  guide: "/guide?s=dca",
  faq: "/faq?s=dca-bots",
  "backtest-report": "/backtest/sample",
  positions: "/positions",
  "positions-exchange": "/positions?tab=exchange",
  history: "/history",
  accounts: "/settings?tab=keys",
  risk: "/risk",
  settings: "/bots/sb_sampledcabot?tab=settings",
  "settings-page": "/settings",
  "settings-devices": "/settings?tab=devices",
  "settings-about": "/settings?tab=about",
  account: "/account",
  // No ribqa.com account (22 Dec 2026). "sign-in" opens the dialog over the desk.
  "first-launch": "/dashboard",
  "sign-in": "/dashboard",
  "account-signed-out": "/account",
  "backtest-signed-out": "/backtest",
  "pine-signed-out": "/bots/pine",
  "not-found": "/no-such-page",
  // Older shot names, kept so existing screenshot scripts still resolve.
  desk: "/bots",
  feed: "/positions",
  pnl: "/history",
} as const;

export type ShotName = keyof typeof SHOT_ROUTES;
export const SHOTS = Object.keys(SHOT_ROUTES) as ShotName[];

export function isShotName(v: string | null): v is ShotName {
  return v !== null && v in SHOT_ROUTES;
}

/** The sample-data label in the shot's language (FAQ screenshots are per language). */
const SAMPLE_LABEL: Record<string, string> = {
  en: "Sample data · simulated fills · not a trading record",
  tr: "Örnek veri · simülasyon dolumları · işlem kaydı değil",
  de: "Beispieldaten · simulierte Ausführungen · keine echte Handelsbilanz",
};

setBrowserAppInfo(SAMPLE_APP_INFO);
setSampleTrades(SAMPLE_HISTORY);
setSampleExchange(SAMPLE_EXCHANGE_ACCOUNT, SAMPLE_OPEN_ORDERS);
setSampleLiveStatus(SAMPLE_LIVE_STATUS);
setSampleRobustness(SAMPLE_MULTI_START, SAMPLE_CRASH_REPLAY);

/** The desk each shot reads; the full sample desk unless listed. */
const SHOT_CONTEXTS: Partial<Record<ShotName, DeskContextValue>> = {
  "dca-budgetcap": SAMPLE_BUDGETCAP_CONTEXT,
  "first-launch": SAMPLE_FIRST_LAUNCH_CONTEXT,
  "sign-in": SAMPLE_FIRST_LAUNCH_CONTEXT,
  "account-signed-out": SAMPLE_SIGNED_OUT_CONTEXT,
  "backtest-signed-out": SAMPLE_SIGNED_OUT_CONTEXT,
  "pine-signed-out": SAMPLE_FIRST_LAUNCH_CONTEXT,
};

export function ShotHarness({ shot }: { shot: ShotName }) {
  const { i18n } = useTranslation();
  const lang = (i18n.resolvedLanguage ?? "en").split("-")[0];
  // Put the shot's route in the hash once, before the shell reads it.
  useState(() => {
    window.history.replaceState({}, "", `${window.location.pathname}${window.location.search}#${SHOT_ROUTES[shot]}`);
    return null;
  });
  // A new install has no history.
  useState(() => (SHOT_CONTEXTS[shot] === SAMPLE_FIRST_LAUNCH_CONTEXT ? setSampleTrades([]) : null));
  const ctx = SHOT_CONTEXTS[shot] ?? SAMPLE_DESK_CONTEXT;
  useEffect(() => {
    if (shot === "sign-in") openSignIn();
  }, [shot]);
  return (
    <>
      <div className="ae-shot" data-shot={shot}>
        <DeskContextProvider value={ctx}>
          <AppShell />
          <SignInDialog membership={ctx.membership} />
        </DeskContextProvider>
      </div>
      <p className="ae-shot__label">{SAMPLE_LABEL[lang] ?? SAMPLE_LABEL.en}</p>
    </>
  );
}
