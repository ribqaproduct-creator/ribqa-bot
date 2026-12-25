import { useTranslation } from "react-i18next";
import { useDeskContext } from "@/app/DeskProvider";
import { useUpdateState } from "@/app/update";
import { NO_VALUE } from "@/lib/format";
import { osContext } from "@/lib/platform";
import type { AppInfo } from "@/lib/ipc/app/about";
import { buildText, updateStatusText } from "@/pages/Settings/SettingsSummary";
import { useAppInfo } from "@/pages/Settings/settingsData";

const OS_NAME: Record<string, string> = { windows: "Windows", macos: "macOS", linux: "Linux" };
const ARCH_NAME: Record<string, string> = { x86_64: "x64", aarch64: "ARM64", x86: "x86" };

export function systemText(info: AppInfo): string {
  const os = OS_NAME[info.os] ?? info.os;
  const arch = ARCH_NAME[info.arch] ?? info.arch;
  return arch ? `${os} ${arch}` : os;
}

/** Support text: no paths (they carry the system user name) and no desk id. */
export function useDiagnostics(): string {
  const { t, i18n } = useTranslation();
  const { endpoints } = useDeskContext();
  const update = useUpdateState();
  const info = useAppInfo();
  const system = info ? (info.os === "browser" ? t("settings.about.browserPreview") : systemText(info)) : NO_VALUE;
  const orders = endpoints
    ? `${endpoints.binanceFuturesBase} (${t(endpoints.binanceIsProduction ? "accounts.production" : "app.testnetBadge")})`
    : NO_VALUE;
  return [
    `ribqa bot ${info?.version ?? NO_VALUE}`,
    `${t("settings.summary.build")}: ${buildText(t, info)}`,
    `${t("settings.about.system")}: ${system}`,
    `${t("settings.about.webview", { context: osContext() })}: ${info?.webview ?? NO_VALUE}`,
    `${t("settings.about.tauri")}: ${info?.tauri || NO_VALUE}`,
    `${t("settings.keys.sentinelApi")}: ${endpoints?.apiBase ?? NO_VALUE}`,
    `${t("settings.relay")}: ${endpoints?.relayUrl ?? NO_VALUE}`,
    `${t("accounts.binanceOrders")}: ${orders}`,
    `${t("settings.summary.updates")}: ${updateStatusText(t, update)}`,
    `${t("settings.language")}: ${i18n.resolvedLanguage ?? NO_VALUE}`,
  ].join("\n");
}
