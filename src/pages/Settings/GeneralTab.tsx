import { useTranslation } from "react-i18next";
import { DataTable, type DataColumn } from "@/components/ui/DataTable/DataTable";
import { LanguageSelect } from "@/components/ui/LanguageSelect/LanguageSelect";
import { FactList, Panel } from "@/components/ui/Panel/Panel";
import { Section } from "@/components/ui/Section/Section";
import { SegmentedControl } from "@/components/ui/SegmentedControl/SegmentedControl";
import { localeForLanguage } from "@/i18n";
import { formatNumber, formatSignedPercent } from "@/lib/format";
import { useMotion } from "@/lib/motionHooks";
import { MOTION_PREFS } from "@/lib/motionPolicy";
import { currentPlatform, osContext } from "@/lib/platform";
import { shortcutKeys, type ShortcutRow } from "@/lib/shortcuts";
import { useTheme, type ThemeMode } from "@/theme/ThemeProvider";

const THEMES: ThemeMode[] = ["light", "dark", "contrast", "system"];


function timeZone(): string | null {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone ?? null;
  } catch {
    return null;
  }
}

/** Settings, General: language and formats, theme, keyboard, motion. */
export function GeneralTab() {
  const { t, i18n } = useTranslation();
  const locale = localeForLanguage(i18n.resolvedLanguage ?? "en");
  const theme = useTheme();
  const tz = timeZone();
  const motion = useMotion();
  const platform = currentPlatform();
  const os = osContext(platform);

  const shortcutColumns: DataColumn<ShortcutRow>[] = [
    {
      id: "keys",
      header: t("settings.shortcutKeys"),
      width: "1%",
      cell: (s) => (
        <span className="ae-setkeys">
          {s.keys.map((k, i) => (
            <span key={k}>
              {i > 0 ? <span className="ae-setkeys__plus">+</span> : null}
              <kbd className="ae-kbd">{k}</kbd>
            </span>
          ))}
        </span>
      ),
    },
    { id: "action", header: t("settings.shortcutAction"), cell: (s) => t(`settings.shortcut.${s.action}`) },
  ];

  return (
    <>
      <div className="ae-setgrid">
        <Panel title={t("settings.language")}>
          <div>
            <LanguageSelect />
          </div>
          <FactList
            rows={[
              { label: t("settings.numberPreview"), value: formatNumber(1234567.89, locale, { minimumFractionDigits: 2 }) },
              { label: t("settings.amountPreview"), value: `${formatNumber(1250.5, locale, { minimumFractionDigits: 2 })} USDT` },
              { label: t("settings.percentPreview"), value: formatSignedPercent(-1.25, locale) },
              { label: t("settings.datePreview"), value: new Date().toLocaleString(locale) },
              ...(tz ? [{ label: t("settings.timeZone"), value: tz }] : []),
            ]}
          />
          <p className="ae-subtle">{t("settings.languageHint")}</p>
        </Panel>

        <Panel title={t("settings.theme")}>
          <div className="ae-themecards" role="group" aria-label={t("settings.theme")}>
            {THEMES.map((m) => (
              <button
                key={m}
                type="button"
                aria-pressed={theme.mode === m}
                className="ae-themecard"
                onClick={() => theme.setMode(m)}
              >
                <span className="ae-themecard__preview" data-preview={m} aria-hidden="true">
                  <span className="ae-themecard__bar" />
                  <span className="ae-themecard__line" />
                  <span className="ae-themecard__line ae-themecard__line--short" />
                  <span className="ae-themecard__accent" />
                </span>
                <span className="ae-themecard__name">{t(`settings.themeOption.${m}`)}</span>
                <span className="ae-themecard__hint">
                  {m === "system"
                    ? t("settings.themeHint.system", { context: os, current: t(`settings.themeOption.${theme.resolved}`) })
                    : t(`settings.themeHint.${m}`)}
                </span>
              </button>
            ))}
          </div>
        </Panel>
      </div>

      <Section title={t("settings.shortcuts")}>
        <DataTable label={t("settings.shortcuts")} columns={shortcutColumns} rows={shortcutKeys(platform)} rowKey={(s) => s.action} compact />
        <p className="ae-subtle">{t("settings.shortcutsHint")}</p>
      </Section>

      <Panel title={t("settings.motion")}>
        <div>
          <SegmentedControl
            label={t("settings.motion")}
            value={motion.pref}
            onChange={motion.setPref}
            options={MOTION_PREFS.map((p) => ({ value: p, label: t(`settings.motionOption.${p}`) }))}
          />
        </div>
        <p className="ae-muted">{t(`settings.motionDesc.${motion.level}`)}</p>
        {motion.osReduces ? (
          <p className="ae-subtle">
            {t("settings.motionOs")} {t("settings.motionHint", { context: os })}
          </p>
        ) : null}
      </Panel>
    </>
  );
}
