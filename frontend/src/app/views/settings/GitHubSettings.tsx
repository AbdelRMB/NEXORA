import { useTranslation } from "react-i18next";

import { str, useSettingValues } from "@/app/views/settings/setting-values";
import { SettingsSection } from "@/app/views/settings/SettingsLayout";
import { GitHubAccountPanel } from "@/features/github";
import { Field, Select } from "@/shared/ui";

const INTERVALS = ["off", "15", "60", "360"] as const;

/** Settings › GitHub: account, permissions, quota and periodic refresh. */
export function GitHubSettings() {
  const { t } = useTranslation();
  const { values, set } = useSettingValues();
  return (
    <div className="flex flex-col gap-8">
      <SettingsSection
        title={t("settings:github.account")}
        description={t("settings:github.accountDescription")}
      >
        <GitHubAccountPanel />
      </SettingsSection>
      <SettingsSection
        title={t("settings:github.sync")}
        description={t("settings:github.syncDescription")}
      >
        <Field label={t("settings:github.interval")}>
          {({ id }) => (
            <Select
              id={id}
              label={t("settings:github.interval")}
              value={str(values["github.syncInterval"]) || "60"}
              onValueChange={(v) => {
                set("github.syncInterval", v);
              }}
              options={INTERVALS.map((v) => ({
                value: v,
                label: t(`settings:github.intervals.${v}`),
              }))}
              className="w-56"
            />
          )}
        </Field>
      </SettingsSection>
    </div>
  );
}
