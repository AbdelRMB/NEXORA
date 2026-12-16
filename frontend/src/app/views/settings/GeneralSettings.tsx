import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

import { BackupsSection } from "@/app/views/settings/Backups";
import { EditorSection } from "@/app/views/settings/EditorSettings";
import { SettingsSection } from "@/app/views/settings/SettingsLayout";
import { detectLanguage, type LanguagePreference, useLanguagePreference } from "@/shared/i18n";
import { PSEUDO_LANGUAGE } from "@/shared/i18n/pseudo";
import { ipc } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { Field, Select } from "@/shared/ui";

/** Language names are written in their own language, never translated. */
const LANGUAGE_NAMES: Record<string, string> = { en: "English", fr: "Français" };

export function GeneralSettings() {
  const { t } = useTranslation();
  const preference = useLanguagePreference((state) => state.preference);
  const setPreference = useLanguagePreference((state) => state.setPreference);
  const info = useQuery({ queryKey: queryKeys.app.info(), queryFn: ipc.app.info });
  const systemLanguage = LANGUAGE_NAMES[detectLanguage(navigator.languages)] ?? "";

  const options: { value: LanguagePreference; label: string }[] = [
    { value: "system", label: t("settings:general.languageSystem", { language: systemLanguage }) },
    { value: "en", label: LANGUAGE_NAMES.en ?? "" },
    { value: "fr", label: LANGUAGE_NAMES.fr ?? "" },
  ];
  if (import.meta.env.DEV) {
    options.push({ value: PSEUDO_LANGUAGE, label: t("settings:general.languagePseudo") });
  }

  return (
    <>
      <SettingsSection
        title={t("settings:general.language")}
        description={t("settings:general.languageDescription")}
      >
        <Field label={t("settings:general.languageLabel")}>
          {({ id }) => (
            <Select
              id={id}
              label={t("settings:general.languageLabel")}
              value={preference}
              onValueChange={setPreference}
              options={options}
              className="w-64"
            />
          )}
        </Field>
      </SettingsSection>
      <EditorSection />
      <BackupsSection />
      <SettingsSection title={t("settings:general.about")}>
        {info.isSuccess && (
          <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1 text-sm" data-selectable>
            <dt className="text-faint">{t("settings:general.version")}</dt>
            <dd>{info.data.version}</dd>
            <dt className="text-faint">{t("settings:general.dataFolder")}</dt>
            <dd className="font-mono text-xs leading-5 break-all">{info.data.paths.data}</dd>
            <dt className="text-faint">{t("settings:general.logsFolder")}</dt>
            <dd className="font-mono text-xs leading-5 break-all">{info.data.paths.logs}</dd>
          </dl>
        )}
      </SettingsSection>
    </>
  );
}
