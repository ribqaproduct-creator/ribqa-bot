import { useTranslation } from "react-i18next";
import { MarketTrendChip } from "@/components/Desk/MarketTrend";
import { useDeskContext } from "@/app/DeskProvider";
import { Link } from "@/app/router/router";
import { Button } from "@/components/ui/Button/Button";
import { openSignIn } from "@/lib/signIn";
import { Tooltip } from "@/components/ui/Tooltip/Tooltip";
import { Cockpit, type CockpitReadings } from "@/components/Shell/Cockpit/Cockpit";
import { serverLabelKey, serverLatencyMs, serverTone } from "@/lib/ipc/health/serverStatus";
import { LiveRunning } from "@/components/LiveMode/LiveRunning";
import { Icon } from "./icons";

interface HeaderProps {
  /** Drawer mode: show the hamburger that opens the sidebar. */
  showMenu: boolean;
  menuOpen: boolean;
  onMenu: () => void;
  headingRef: (el: HTMLDivElement | null) => void;
  actionsRef: (el: HTMLDivElement | null) => void;
  unread: number;
  alertsOpen: boolean;
  onAlerts: () => void;
}

/**
 * The global header: the page heading and actions (filled by the page through
 * portals), then global state. The live indicator counts the Live bots
 * running and holds the one global "Stop all live"; real money is chosen per
 * bot, by typing LIVE, never here.
 *
 * PageHeader contract (see PageShell): crumb + title left; page actions
 * right as [secondary…][one primary][panel toggle]; then the global zone
 * [live running][testnet][demo venues][kill switch][alerts][Exchange pill][ribqa.com pill]
 * [account, or Sign in]. The live indicator lives HERE ONLY: pages do not repeat a
 * page-level "Paper" / "Simulated fills" chip.
 */
export function Header({ showMenu, menuOpen, onMenu, headingRef, actionsRef, unread, alertsOpen, onAlerts }: HeaderProps) {
  const { t } = useTranslation();
  const { desk, endpoints, membership, vault, accountExchange, health } = useDeskContext();
  const s = desk.status;
  const email = membership.view.email ?? membership.view.displayName ?? "";
  const tone = serverTone(health);
  const exHealth = accountExchange ? health?.exchanges.find((e) => e.id === accountExchange) : undefined;
  const readings: CockpitReadings = {
    server: {
      state: tone === "success" ? "ok" : tone === "danger" ? "down" : "idle",
      label: t(serverLabelKey(health)),
      latencyMs: serverLatencyMs(health),
    },
    exchange: exHealth ? { level: exHealth.level, latencyMs: exHealth.latencyMs } : null,
  };

  return (
    <header className="ae-header">
      {showMenu ? (
        <button
          type="button"
          className="ae-header__icon"
          aria-label={t("nav.openMenu")}
          aria-expanded={menuOpen}
          onClick={onMenu}
        >
          <Icon name="menu" />
        </button>
      ) : null}
      <div className="ae-header__heading" ref={headingRef} />
      <div className="ae-header__actions" ref={actionsRef} />

      <div className="ae-header__global">
        <LiveRunning />
        {endpoints && !endpoints.binanceIsProduction ? (
          <span className="ae-header__testnet" title={t("app.testnetTooltip", { host: endpoints.binanceFuturesBase })}>
            {t("app.testnetBadge")}
          </span>
        ) : null}
        {desk.loaded && s.venueSandbox ? (
          <span className="ae-header__testnet" title={t("app.sandboxTooltip")}>
            {t("app.sandboxBadge")}
          </span>
        ) : null}
        <MarketTrendChip />
        {desk.loaded && s.killSwitchTripped ? (
          <Link to="/risk" className="ae-header__kill">
            {t("nav.killSwitchTripped")}
          </Link>
        ) : null}
        <Tooltip content={t("alerts.open", { count: unread })} placement="bottom">
          <button
            type="button"
            className="ae-header__icon ae-header__bell"
            aria-label={t("alerts.open", { count: unread })}
            aria-expanded={alertsOpen}
            onClick={onAlerts}
          >
            <Icon name="bell" />
            {unread > 0 ? <span className="ae-header__unread tabular">{unread}</span> : null}
          </button>
        </Tooltip>
        <Cockpit exchangeId={accountExchange} locked={vault.status.state === "locked"} readings={readings} />
        {membership.view.authenticated ? (
          <Link to="/account" className="ae-header__account" aria-label={`${t("nav.account")} · ${email}`} title={email}>
            <span className="ae-header__avatar" aria-hidden="true">
              {(email || "?").slice(0, 1).toUpperCase()}
            </span>
            <span className="ae-header__email">{email}</span>
          </Link>
        ) : (
          <Button size="sm" variant="ghost" className="ae-header__signin" onClick={openSignIn}>
            {t("membership.signIn")}
          </Button>
        )}
      </div>
    </header>
  );
}
