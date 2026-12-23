import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { Link } from "@/app/router/router";
import { Button, type ButtonSize, type ButtonVariant } from "@/components/ui/Button/Button";
import { openSignIn } from "@/lib/signIn";
import "./SignInLine.css";

/** What a missing account needs: Sign in, or the Account page when the account itself is inactive. */
export function AccountAction({ size = "xs", variant = "secondary" }: { size?: ButtonSize; variant?: ButtonVariant }) {
  const { t } = useTranslation();
  const { membership } = useDeskContext();
  if (membership.view.authenticated) {
    return (
      <Link to="/account" className="ae-link">
        {t("botControl.fix.account")}
      </Link>
    );
  }
  return (
    <Button size={size} variant={variant} onClick={openSignIn}>
      {t("membership.signIn")}
    </Button>
  );
}

/** A feature that needs the ribqa.com session: one plain line and the way to sign in, in place. */
export function SignInLine({ children, id }: { children: ReactNode; id?: string }) {
  return (
    <p className="ae-signinline" data-testid="sign-in-line">
      <span id={id}>{children}</span>
      <AccountAction />
    </p>
  );
}

/** Funding %/interval at or under which the level refuses an entry without data (Rust `strict_data`). */
const STRICT_FUNDING_PCT = 0.05;

/**
 * Pine and New trade entries read funding and order book depth from
 * ribqa.com. At the two strict risk levels no data means no entry, so
 * signed out nothing would open: said before the user waits for a trade.
 */
export function MarketDataSignIn() {
  const { t } = useTranslation();
  const { membership, risk } = useDeskContext();
  const limits = risk.state?.limits;
  if (membership.view.authenticated || !limits || limits.frThresholdPct > STRICT_FUNDING_PCT) return null;
  return <SignInLine>{t("membership.needs.marketData", { level: t(`risk.levels.${limits.level}`) })}</SignInLine>;
}
