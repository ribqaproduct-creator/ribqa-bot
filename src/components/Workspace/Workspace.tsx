import { useTranslation } from "react-i18next";
import { AppShell } from "@/app/AppShell/AppShell";
import { DeskProvider } from "@/app/DeskProvider";
import { SignInDialog } from "@/components/Membership/SignInDialog/SignInDialog";
import type { MembershipController } from "@/components/Membership/useMembership";
import { UnlockScreen } from "@/components/Vault/VaultLock/UnlockScreen";
import { VaultLock } from "@/components/Vault/VaultLock/VaultLock";
import type { VaultController } from "@/components/Vault/useVault";
import { LensMark } from "@/components/Shell/LensMark/LensMark";
import "./Workspace.css";

interface WorkspaceProps {
  membership: MembershipController;
  vault: VaultController;
}

/**
 * The desk (router, pages, bots) opens once the vault is unlocked. No account
 * is asked for: paper needs none, and real money is checked in Rust
 * (bot/account_gate.rs). The saved session is read first, so a signed-in user
 * never sees the desk signed out for a moment. The gates never read the URL
 * hash; a deep link is replayed by the router once the desk mounts.
 */
export function isDeskOpen(membership: MembershipController, vault: VaultController): boolean {
  return !membership.initializing && !vault.initializing && vault.status.state === "unlocked";
}

/** Gates in fixed order: loading → vault create/unlock → desk. */
export function Workspace({ membership, vault }: WorkspaceProps) {
  const { t } = useTranslation();

  if (membership.initializing || vault.initializing) {
    return <p className="ae-workspace__loading"><LensMark size={32} animate="signature" /> {t("workspace.loading")}</p>;
  }

  if (vault.status.state === "absent") {
    return (
      <VaultLock mode="create" busy={vault.busy} error={vault.error} onSubmit={vault.create} />
    );
  }

  if (vault.status.state === "locked") {
    return (
      <UnlockScreen
        status={vault.status}
        busy={vault.busy}
        error={vault.error}
        onUnlock={vault.unlock}
        onReset={vault.reset}
        onSetIdle={vault.setIdleMinutes}
      />
    );
  }

  // Past every gate: the desk state lives above the router, so moving between
  // pages never restarts polling.
  return (
    <DeskProvider membership={membership} vault={vault}>
      <AppShell />
      <SignInDialog membership={membership} />
    </DeskProvider>
  );
}
